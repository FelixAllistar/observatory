import { decodeEvalFrame, PIXFMT } from "./pfs1.js";

// Classic NetHack 16-color terminal palette (0..15).
const NETHACK_PALETTE = [
  "#1a1d24", // 0: black (dark dungeon visible slightly off pure black)
  "#c9463e", // 1: red
  "#43b568", // 2: green
  "#c28d40", // 3: brown
  "#4b7ee8", // 4: blue
  "#b858d6", // 5: magenta
  "#3cb8c2", // 6: cyan
  "#c8cdd8", // 7: gray / default
  "#667085", // 8: dark gray (no color / bright black)
  "#f4a236", // 9: orange / bright red
  "#6ee78e", // 10: bright green
  "#f5df5a", // 11: yellow
  "#78a9ff", // 12: bright blue
  "#e288ff", // 13: bright magenta
  "#6fe7f2", // 14: bright cyan
  "#f8fafc", // 15: white
];

// Deterministic vibrant palette for Craftax tile IDs (placeholder map).
function craftaxTileColor(id) {
  if (id === 0) return [12, 16, 24];
  const base = [
    [34, 139, 76],   // grass
    [59, 130, 246],  // water
    [120, 113, 108], // stone
    [146, 64, 14],   // tree/wood
    [217, 119, 6],   // sand/path
    [185, 28, 28],   // lava/danger
    [168, 85, 247],  // gem/magic
    [250, 204, 21],  // gold
    [56, 189, 248],  // ice/diamond
    [203, 213, 225], // iron/wall
    [15, 23, 42],    // deep wall
    [244, 63, 94],   // monster
  ];
  if (id < base.length) return base[id];
  const h = (id * 2654435761) >>> 0;
  return [80 + (h & 127), 80 + ((h >> 8) & 127), 80 + ((h >> 16) & 127)];
}

export class EvalPlayer {
  constructor({ canvas, emptyEl, statusPill, hudEls, fetchFn }) {
    this.canvas = canvas;
    this.ctx = canvas.getContext("2d");
    this.emptyEl = emptyEl;
    this.statusPill = statusPill;
    this.hud = hudEls;
    this.fetchFn = fetchFn || ((url, opts) => window.fetch(url, opts));

    this.targetRun = "";
    this.pollMs = 500;
    this.timer = null;
    this.polling = false;
    this.inFlight = false;

    this.lastSeq = -1;
    this.frameTimestamps = [];
    this.imageData = null;
    this.imageW = 0;
    this.imageH = 0;
    this.hasFrame = false;
  }

  setRun(runHash) {
    if (this.targetRun !== runHash) {
      this.targetRun = runHash || "";
      this.lastSeq = -1;
      this.frameTimestamps = [];
      this.hasFrame = false;
      this.emptyEl.classList.remove("hidden");
      this._updateStatus("idle", "badge-muted");
      this._clearHud();
    }
  }

  setPollMs(ms) {
    this.pollMs = ms;
    if (this.polling) {
      this.stop();
      this.start();
    }
  }

  start() {
    if (this.polling) return;
    this.polling = true;
    this._scheduleNext(0);
  }

  stop() {
    this.polling = false;
    if (this.timer) {
      clearTimeout(this.timer);
      this.timer = null;
    }
    if (!this.hasFrame) {
      this._updateStatus("idle", "badge-muted");
    }
  }

  _scheduleNext(delay) {
    if (!this.polling) return;
    this.timer = setTimeout(async () => {
      await this.pullOnce();
      if (this.polling) {
        this._scheduleNext(this.pollMs);
      }
    }, delay);
  }

  async pullOnce() {
    if (!this.targetRun || this.inFlight) return;
    this.inFlight = true;
    try {
      const res = await this.fetchFn(`/api/eval/latest?run=${encodeURIComponent(this.targetRun)}`, {
        credentials: "same-origin",
        cache: "no-store",
      });

      if (res.status === 204) {
        if (!this.hasFrame) {
          this.emptyEl.classList.remove("hidden");
          this._updateStatus("204 waiting", "badge-muted");
        }
        return;
      }

      if (res.status === 401) {
        this._updateStatus("unauth", "badge-muted");
        this.stop();
        return;
      }

      if (!res.ok) {
        this._updateStatus(`err ${res.status}`, "badge-muted");
        return;
      }

      const buf = await res.arrayBuffer();
      const frame = decodeEvalFrame(buf);
      this.renderFrame(frame);
      this._updateStatus("live", "badge-gpu");
    } catch (err) {
      console.warn("eval pull failed:", err);
      this._updateStatus("offline", "badge-muted");
    } finally {
      this.inFlight = false;
    }
  }

  renderFrame(frame) {
    const now = performance.now();
    if (frame.seq !== this.lastSeq) {
      this.lastSeq = frame.seq;
      this.frameTimestamps.push(now);
    }
    // Retain timestamps over last 3 seconds for FPS readout.
    while (this.frameTimestamps.length > 0 && now - this.frameTimestamps[0] > 3000) {
      this.frameTimestamps.shift();
    }
    let fps = 0;
    if (this.frameTimestamps.length >= 2) {
      const span = (this.frameTimestamps[this.frameTimestamps.length - 1] - this.frameTimestamps[0]) / 1000;
      if (span > 0) fps = (this.frameTimestamps.length - 1) / span;
    }

    this.hasFrame = true;
    this.emptyEl.classList.add("hidden");

    switch (frame.pixfmt) {
      case PIXFMT.NETHACK_CELLS:
        this._drawNetHackCells(frame);
        break;
      case PIXFMT.RGB24:
        this._drawRGB24(frame);
        break;
      case PIXFMT.RGBA32:
        this._drawRGBA32(frame);
        break;
      case PIXFMT.CRAFTAX_TILES:
        this._drawCraftaxTiles(frame);
        break;
      case PIXFMT.H264_ANNEXB:
        this._drawH264Notice(frame);
        break;
      default:
        this._drawUnknownFormat(frame);
        break;
    }

    this._updateHud(frame, fps);
  }

  _drawNetHackCells(frame) {
    const cols = frame.width || 80;
    const rows = frame.height || 24;
    const cellW = 10;
    const cellH = 18;
    const w = cols * cellW;
    const h = rows * cellH;

    if (this.canvas.width !== w || this.canvas.height !== h) {
      this.canvas.width = w;
      this.canvas.height = h;
    }

    const ctx = this.ctx;
    ctx.fillStyle = "#080a0f";
    ctx.fillRect(0, 0, w, h);

    ctx.font = 'bold 14px ui-monospace, "JetBrains Mono", "DejaVu Sans Mono", Menlo, Consolas, monospace';
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";

    const data = frame.payload;
    const totalCells = cols * rows;
    const maxCells = Math.min(totalCells, Math.floor(data.byteLength / 4));

    // Pre-batch by color or draw directly (80x24=1920 cells takes <0.5ms in Canvas2D).
    for (let i = 0; i < maxCells; i++) {
      const off = i * 4;
      const chCode = data[off];
      const colorByte = data[off + 1];
      const attrLo = data[off + 2];
      const attrHi = data[off + 3];
      const attr = attrLo | (attrHi << 8);

      const x = (i % cols) * cellW;
      const y = ((i / cols) | 0) * cellH;

      const fgIdx = colorByte & 0x0f;
      const bgIdx = (colorByte >> 4) & 0x0f;
      const isReverse = (attr & 0x01) !== 0;

      if (bgIdx !== 0 || isReverse) {
        ctx.fillStyle = isReverse ? NETHACK_PALETTE[fgIdx] : NETHACK_PALETTE[bgIdx];
        ctx.fillRect(x, y, cellW, cellH);
      }

      if (chCode >= 32 && chCode <= 126) {
        ctx.fillStyle = isReverse ? NETHACK_PALETTE[bgIdx] : NETHACK_PALETTE[fgIdx];
        ctx.fillText(String.fromCharCode(chCode), x + cellW * 0.5, y + cellH * 0.53);
      }
    }
  }

  _ensureImageData(w, h) {
    if (this.canvas.width !== w || this.canvas.height !== h) {
      this.canvas.width = w;
      this.canvas.height = h;
    }
    if (!this.imageData || this.imageW !== w || this.imageH !== h) {
      this.imageData = this.ctx.createImageData(w, h);
      this.imageW = w;
      this.imageH = h;
    }
  }

  _drawRGB24(frame) {
    const w = frame.width;
    const h = frame.height;
    if (!w || !h) return;
    this._ensureImageData(w, h);

    const src = frame.payload;
    const dst = this.imageData.data;
    const pxCount = Math.min(w * h, Math.floor(src.byteLength / 3));

    for (let i = 0, si = 0, di = 0; i < pxCount; i++, si += 3, di += 4) {
      dst[di] = src[si];
      dst[di + 1] = src[si + 1];
      dst[di + 2] = src[si + 2];
      dst[di + 3] = 255;
    }
    this.ctx.putImageData(this.imageData, 0, 0);
  }

  _drawRGBA32(frame) {
    const w = frame.width;
    const h = frame.height;
    if (!w || !h) return;
    this._ensureImageData(w, h);

    const src = frame.payload;
    const dst = this.imageData.data;
    const copyLen = Math.min(dst.byteLength, src.byteLength);
    dst.set(src.subarray(0, copyLen));
    this.ctx.putImageData(this.imageData, 0, 0);
  }

  _drawCraftaxTiles(frame) {
    const cols = frame.width || 16;
    const rows = frame.height || 16;
    const tilePx = 20;
    const w = cols * tilePx;
    const h = rows * tilePx;
    if (this.canvas.width !== w || this.canvas.height !== h) {
      this.canvas.width = w;
      this.canvas.height = h;
    }

    const ctx = this.ctx;
    ctx.fillStyle = "#080a0f";
    ctx.fillRect(0, 0, w, h);

    const src = frame.payload;
    const total = cols * rows;
    const stride = src.byteLength >= total * 2 ? 2 : 1;

    for (let i = 0; i < total; i++) {
      const off = i * stride;
      if (off >= src.byteLength) break;
      const tileId = stride === 2 ? src[off] | (src[off + 1] << 8) : src[off];
      const [r, g, b] = craftaxTileColor(tileId);
      const x = (i % cols) * tilePx;
      const y = ((i / cols) | 0) * tilePx;
      ctx.fillStyle = `rgb(${r},${g},${b})`;
      ctx.fillRect(x, y, tilePx, tilePx);
      ctx.strokeStyle = "rgba(0,0,0,0.2)";
      ctx.strokeRect(x + 0.5, y + 0.5, tilePx - 1, tilePx - 1);
    }
  }

  _drawH264Notice(frame) {
    this.canvas.width = 640;
    this.canvas.height = 240;
    const ctx = this.ctx;
    ctx.fillStyle = "#090c12";
    ctx.fillRect(0, 0, 640, 240);
    ctx.fillStyle = "#8a98b0";
    ctx.font = '14px ui-monospace, "JetBrains Mono", Menlo, monospace';
    ctx.textAlign = "center";
    ctx.fillText(
      `H264_ANNEXB packet received (${frame.payload.byteLength} B)`,
      320,
      110
    );
    ctx.fillStyle = "#5d6b82";
    ctx.font = "12px ui-sans-serif, system-ui, sans-serif";
    ctx.fillText("WebCodecs Annex-B decoder stream not attached for raw snapshot endpoint.", 320, 138);
  }

  _drawUnknownFormat(frame) {
    this.canvas.width = 640;
    this.canvas.height = 240;
    const ctx = this.ctx;
    ctx.fillStyle = "#090c12";
    ctx.fillRect(0, 0, 640, 240);
    ctx.fillStyle = "#f87171";
    ctx.font = '14px ui-monospace, "JetBrains Mono", Menlo, monospace';
    ctx.textAlign = "center";
    ctx.fillText(`Unsupported pixfmt=${frame.pixfmt} (${frame.payload.byteLength} B)`, 320, 120);
  }

  _updateHud(frame, fps) {
    this.hud.pixfmt.textContent = `${frame.pixfmtName} ${frame.width}×${frame.height}`;
    this.hud.ep.textContent = frame.episodeId.toString();
    this.hud.step.textContent = String(frame.step);
    this.hud.reward.textContent = Number.isFinite(frame.reward) ? frame.reward.toFixed(3) : "—";
    this.hud.return.textContent = Number.isFinite(frame.epReturn) ? frame.epReturn.toFixed(2) : "—";
    this.hud.action.textContent = String(frame.action);
    this.hud.seq.textContent = String(frame.seq);
    this.hud.fps.textContent = fps.toFixed(1);
  }

  _clearHud() {
    this.hud.pixfmt.textContent = "—";
    this.hud.ep.textContent = "—";
    this.hud.step.textContent = "—";
    this.hud.reward.textContent = "—";
    this.hud.return.textContent = "—";
    this.hud.action.textContent = "—";
    this.hud.seq.textContent = "—";
    this.hud.fps.textContent = "0.0";
  }

  _updateStatus(text, badgeClass) {
    this.statusPill.textContent = text;
    this.statusPill.className = `badge ${badgeClass}`;
  }
}
