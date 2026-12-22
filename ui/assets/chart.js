import { formatCompact, formatDuration } from "./pfs1.js";

const PAD = { top: 20, right: 20, bottom: 34, left: 64 };

// Vertex shader maps screen-space pixel positions (x, y) + RGBA color into NDC.
const WGSL_SHADER = /* wgsl */ `
struct Uniforms {
  viewport: vec2<f32>,
  _pad: vec2<f32>,
};

@group(0) @binding(0) var<uniform> u: Uniforms;

struct VSOut {
  @builtin(position) pos: vec4<f32>,
  @location(0) color: vec4<f32>,
};

@vertex
fn vs_main(@location(0) xy: vec2<f32>, @location(1) color: vec4<f32>) -> VSOut {
  var out: VSOut;
  let nx = (xy.x / u.viewport.x) * 2.0 - 1.0;
  let ny = 1.0 - (xy.y / u.viewport.y) * 2.0;
  out.pos = vec4<f32>(nx, ny, 0.0, 1.0);
  out.color = color;
  return out;
}

@fragment
fn fs_main(in: VSOut) -> @location(0) vec4<f32> {
  return in.color;
}
`;

function hexToRgba(hex, alpha = 1.0) {
  const clean = hex.replace("#", "");
  const r = parseInt(clean.slice(0, 2), 16) / 255;
  const g = parseInt(clean.slice(2, 4), 16) / 255;
  const b = parseInt(clean.slice(4, 6), 16) / 255;
  return [r, g, b, alpha];
}

function niceTicks(minVal, maxVal, targetCount = 6) {
  if (!Number.isFinite(minVal) || !Number.isFinite(maxVal)) return [];
  if (minVal === maxVal) return [minVal];
  const span = maxVal - minVal;
  const rough = span / Math.max(1, targetCount);
  const mag = Math.pow(10, Math.floor(Math.log10(rough)));
  const norm = rough / mag;
  let step;
  if (norm < 1.5) step = 1 * mag;
  else if (norm < 3) step = 2 * mag;
  else if (norm < 7) step = 5 * mag;
  else step = 10 * mag;

  const start = Math.ceil(minVal / step) * step;
  const ticks = [];
  for (let v = start; v <= maxVal + step * 1e-6; v += step) {
    ticks.push(Math.abs(v) < step * 1e-9 ? 0 : v);
    if (ticks.length > 32) break;
  }
  return ticks;
}

/**
 * Push a thick polyline (two triangles per segment) in pixel coordinates into float buffer.
 * Vertex layout: [x, y, r, g, b, a] (6 f32s = 24 bytes).
 */
class VertexBuilder {
  constructor(initialFloats = 65536) {
    this.data = new Float32Array(initialFloats);
    this.length = 0;
  }

  reset() {
    this.length = 0;
  }

  ensure(extraFloats) {
    const needed = this.length + extraFloats;
    if (needed <= this.data.length) return;
    let cap = this.data.length;
    while (cap < needed) cap *= 2;
    const next = new Float32Array(cap);
    next.set(this.data.subarray(0, this.length));
    this.data = next;
  }

  pushVertex(x, y, r, g, b, a) {
    const d = this.data;
    let i = this.length;
    d[i++] = x;
    d[i++] = y;
    d[i++] = r;
    d[i++] = g;
    d[i++] = b;
    d[i++] = a;
    this.length = i;
  }

  pushQuad(x0, y0, x1, y1, x2, y2, x3, y3, r, g, b, a) {
    this.ensure(36);
    this.pushVertex(x0, y0, r, g, b, a);
    this.pushVertex(x1, y1, r, g, b, a);
    this.pushVertex(x2, y2, r, g, b, a);
    this.pushVertex(x0, y0, r, g, b, a);
    this.pushVertex(x2, y2, r, g, b, a);
    this.pushVertex(x3, y3, r, g, b, a);
  }

  pushSegment(x0, y0, x1, y1, halfWidth, r, g, b, a) {
    const dx = x1 - x0;
    const dy = y1 - y0;
    const len = Math.hypot(dx, dy);
    if (len < 1e-4) return;
    const nx = (-dy / len) * halfWidth;
    const ny = (dx / len) * halfWidth;
    this.pushQuad(
      x0 + nx, y0 + ny,
      x1 + nx, y1 + ny,
      x1 - nx, y1 - ny,
      x0 - nx, y0 - ny,
      r, g, b, a
    );
  }
}

export class TelemetryChart {
  constructor({ gpuCanvas, overlayCanvas, tooltipEl, emptyEl, onZoom, onResetZoom, onRendererChange }) {
    this.gpuCanvas = gpuCanvas;
    this.overlayCanvas = overlayCanvas;
    this.tooltipEl = tooltipEl;
    this.emptyEl = emptyEl;
    this.onZoom = onZoom || (() => {});
    this.onResetZoom = onResetZoom || (() => {});
    this.onRendererChange = onRendererChange || (() => {});

    this.overlayCtx = overlayCanvas.getContext("2d");
    this.fallbackCtx = null;

    this.mode = "Canvas2D";
    this.gpu = null; // { device, context, format, pipeline, uniformBuf, bindGroup, vbuf, vbufCap }
    this.vb = new VertexBuilder();

    this.width = 600;
    this.height = 360;
    this.dpr = window.devicePixelRatio || 1;

    this.series = []; // [{ runHash, runId, color, x, min, max, mean, smoothed }]
    this.band = null; // output of computeSweepBand
    this.bandMode = "iqr"; // "iqr" | "minmax" | "off"
    this.xMode = "steps"; // "steps" | "uptime" | "epoch"
    this.zoomRange = null; // { xMin, xMax } or null

    this.bounds = { xMin: 0, xMax: 1, yMin: 0, yMax: 1 };
    this.hoverX = null; // pointer pixel X
    this.dragStartPx = null;
    this.dragCurrentPx = null;

    this._bindEvents();
    this._observeResize();
    this._initWebGPU();
  }

  async _initWebGPU() {
    if (!("gpu" in navigator) || !navigator.gpu) {
      this._activateCanvas2D();
      return;
    }
    try {
      const adapter = await navigator.gpu.requestAdapter();
      if (!adapter) {
        this._activateCanvas2D();
        return;
      }
      const device = await adapter.requestDevice();
      const context = this.gpuCanvas.getContext("webgpu");
      if (!context) {
        this._activateCanvas2D();
        return;
      }
      const format = navigator.gpu.getPreferredCanvasFormat();
      context.configure({ device, format, alphaMode: "premultiplied" });

      const module = device.createShaderModule({ code: WGSL_SHADER });
      const pipeline = device.createRenderPipeline({
        layout: "auto",
        vertex: {
          module,
          entryPoint: "vs_main",
          buffers: [
            {
              arrayStride: 24,
              attributes: [
                { shaderLocation: 0, offset: 0, format: "float32x2" },
                { shaderLocation: 1, offset: 8, format: "float32x4" },
              ],
            },
          ],
        },
        fragment: {
          module,
          entryPoint: "fs_main",
          targets: [
            {
              format,
              blend: {
                color: { srcFactor: "src-alpha", dstFactor: "one-minus-src-alpha", operation: "add" },
                alpha: { srcFactor: "one", dstFactor: "one-minus-src-alpha", operation: "add" },
              },
            },
          ],
        },
        primitive: { topology: "triangle-list" },
      });

      const uniformBuf = device.createBuffer({
        size: 16,
        usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST,
      });

      const bindGroup = device.createBindGroup({
        layout: pipeline.getBindGroupLayout(0),
        entries: [{ binding: 0, resource: { buffer: uniformBuf } }],
      });

      this.gpu = { device, context, format, pipeline, uniformBuf, bindGroup, vbuf: null, vbufCap: 0 };
      this.mode = "WebGPU";
      this.onRendererChange("WebGPU");

      device.lost.then(() => {
        this.gpu = null;
        this._activateCanvas2D();
        this.render();
      });

      this.render();
    } catch {
      this._activateCanvas2D();
    }
  }

  _activateCanvas2D() {
    this.gpu = null;
    this.mode = "Canvas2D";
    if (!this.fallbackCtx) {
      this.fallbackCtx = this.gpuCanvas.getContext("2d");
    }
    this.onRendererChange("Canvas2D");
  }

  _observeResize() {
    const parent = this.overlayCanvas.parentElement;
    if (!parent) return;
    const ro = new ResizeObserver(() => {
      this.resize();
      this.render();
    });
    ro.observe(parent);
    this.ro = ro;
    this.resize();
  }

  resize() {
    const parent = this.overlayCanvas.parentElement;
    if (!parent) return;
    const rect = parent.getBoundingClientRect();
    const w = Math.max(100, Math.floor(rect.width));
    const h = Math.max(100, Math.floor(rect.height));
    const dpr = window.devicePixelRatio || 1;
    this.width = w;
    this.height = h;
    this.dpr = dpr;

    const pw = Math.floor(w * dpr);
    const ph = Math.floor(h * dpr);
    if (this.gpuCanvas.width !== pw || this.gpuCanvas.height !== ph) {
      this.gpuCanvas.width = pw;
      this.gpuCanvas.height = ph;
    }
    if (this.overlayCanvas.width !== pw || this.overlayCanvas.height !== ph) {
      this.overlayCanvas.width = pw;
      this.overlayCanvas.height = ph;
    }
  }

  _bindEvents() {
    const el = this.overlayCanvas;

    el.addEventListener("pointerdown", (e) => {
      if (e.button !== 0 || this.series.length === 0) return;
      const px = e.offsetX;
      this.dragStartPx = this._clampPlotX(px);
      this.dragCurrentPx = this.dragStartPx;
      el.setPointerCapture(e.pointerId);
      this._renderOverlay();
    });

    el.addEventListener("pointermove", (e) => {
      const px = e.offsetX;
      if (this.dragStartPx !== null) {
        this.dragCurrentPx = this._clampPlotX(px);
        this.hoverX = null;
        this.tooltipEl.classList.add("hidden");
        this._renderOverlay();
        return;
      }
      if (this.series.length === 0) return;
      if (px >= PAD.left && px <= this.width - PAD.right) {
        this.hoverX = px;
      } else {
        this.hoverX = null;
      }
      this._renderOverlay();
    });

    el.addEventListener("pointerup", (e) => {
      if (this.dragStartPx === null) return;
      const a = Math.min(this.dragStartPx, this.dragCurrentPx);
      const b = Math.max(this.dragStartPx, this.dragCurrentPx);
      this.dragStartPx = null;
      this.dragCurrentPx = null;
      try {
        el.releasePointerCapture(e.pointerId);
      } catch {
        // Ignore if not captured
      }
      if (b - a >= 8) {
        const xMin = this._pxToX(a);
        const xMax = this._pxToX(b);
        if (Number.isFinite(xMin) && Number.isFinite(xMax) && xMax > xMin) {
          this.onZoom(xMin, xMax);
        }
      }
      this._renderOverlay();
    });

    el.addEventListener("pointerleave", () => {
      if (this.dragStartPx !== null) return;
      this.hoverX = null;
      this.tooltipEl.classList.add("hidden");
      this._renderOverlay();
    });

    el.addEventListener("dblclick", () => {
      this.onResetZoom();
    });
  }

  setData({ series, band, bandMode, xMode, zoomRange }) {
    this.series = series || [];
    this.band = band || null;
    if (bandMode) this.bandMode = bandMode;
    if (xMode) this.xMode = xMode;
    this.zoomRange = zoomRange || null;

    this._computeBounds();
    this.emptyEl.classList.toggle("hidden", this.series.length > 0);
    this.render();
  }

  _computeBounds() {
    let xMin = Infinity;
    let xMax = -Infinity;
    let yMin = Infinity;
    let yMax = -Infinity;

    for (const s of this.series) {
      const xs = s.x;
      const ys = s.smoothed;
      for (let i = 0; i < xs.length; i++) {
        const xv = xs[i];
        const yv = ys[i];
        if (Number.isFinite(xv)) {
          if (xv < xMin) xMin = xv;
          if (xv > xMax) xMax = xv;
        }
        if (Number.isFinite(yv)) {
          if (yv < yMin) yMin = yv;
          if (yv > yMax) yMax = yv;
        }
      }
    }

    if (this.band && this.bandMode !== "off") {
      const loArr = this.bandMode === "iqr" ? this.band.q25 : this.band.min;
      const hiArr = this.bandMode === "iqr" ? this.band.q75 : this.band.max;
      for (let i = 0; i < this.band.bins; i++) {
        if (Number.isFinite(loArr[i]) && loArr[i] < yMin) yMin = loArr[i];
        if (Number.isFinite(hiArr[i]) && hiArr[i] > yMax) yMax = hiArr[i];
      }
    }

    if (this.zoomRange) {
      xMin = this.zoomRange.xMin;
      xMax = this.zoomRange.xMax;
    }

    if (!Number.isFinite(xMin) || !Number.isFinite(xMax)) {
      xMin = 0;
      xMax = 1;
    } else if (xMax === xMin) {
      xMin -= 1;
      xMax += 1;
    }

    if (!Number.isFinite(yMin) || !Number.isFinite(yMax)) {
      yMin = 0;
      yMax = 1;
    } else if (yMax === yMin) {
      const pad = Math.abs(yMin) * 0.1 || 1;
      yMin -= pad;
      yMax += pad;
    } else {
      const pad = (yMax - yMin) * 0.08;
      yMin -= pad;
      yMax += pad;
    }

    this.bounds = { xMin, xMax, yMin, yMax };
  }

  _plotRect() {
    return {
      left: PAD.left,
      top: PAD.top,
      width: Math.max(10, this.width - PAD.left - PAD.right),
      height: Math.max(10, this.height - PAD.top - PAD.bottom),
    };
  }

  _clampPlotX(px) {
    const p = this._plotRect();
    return Math.max(p.left, Math.min(p.left + p.width, px));
  }

  _xToPx(x) {
    const p = this._plotRect();
    const { xMin, xMax } = this.bounds;
    return p.left + ((x - xMin) / (xMax - xMin)) * p.width;
  }

  _yToPx(y) {
    const p = this._plotRect();
    const { yMin, yMax } = this.bounds;
    return p.top + p.height - ((y - yMin) / (yMax - yMin)) * p.height;
  }

  _pxToX(px) {
    const p = this._plotRect();
    const { xMin, xMax } = this.bounds;
    return xMin + ((px - p.left) / p.width) * (xMax - xMin);
  }

  _formatX(x) {
    if (this.xMode === "uptime") return formatDuration(x);
    if (this.xMode === "epoch") return String(Math.round(x));
    return formatCompact(x);
  }

  render() {
    if (this.gpu) {
      this._renderWebGPU();
    } else {
      this._renderCanvas2D();
    }
    this._renderOverlay();
  }

  _buildGeometry() {
    const vb = this.vb;
    vb.reset();

    const p = this._plotRect();
    const pLeft = p.left;
    const pRight = p.left + p.width;
    const pTop = p.top;
    const pBottom = p.top + p.height;

    const clampY = (y) => Math.max(pTop, Math.min(pBottom, y));

    const showBand = this.band && this.bandMode !== "off" && this.series.length >= 2;

    // Subtle background horizontal gridlines drawn on GPU for zero-lag panning.
    const yTicks = niceTicks(this.bounds.yMin, this.bounds.yMax, 6);
    for (const tv of yTicks) {
      const py = this._yToPx(tv);
      if (py >= pTop && py <= pBottom) {
        vb.pushSegment(pLeft, py, pRight, py, 0.5, 0.14, 0.18, 0.26, 0.7);
      }
    }

    // Individual series lines.
    const lineAlpha = showBand ? (this.series.length > 20 ? 0.16 : 0.28) : 0.92;
    const lineHalfW = showBand ? 0.6 : (this.series.length > 10 ? 0.85 : 1.05);

    for (const s of this.series) {
      const [r, g, b] = hexToRgba(s.color, lineAlpha);
      const xs = s.x;
      const ys = s.smoothed;
      let prevValid = false;
      let px0 = 0;
      let py0 = 0;
      for (let i = 0; i < xs.length; i++) {
        const xv = xs[i];
        const yv = ys[i];
        if (!Number.isFinite(xv) || !Number.isFinite(yv)) {
          prevValid = false;
          continue;
        }
        const px1 = this._xToPx(xv);
        const py1 = clampY(this._yToPx(yv));
        if (prevValid && px1 >= pLeft - 4 && px0 <= pRight + 4) {
          vb.pushSegment(px0, py0, px1, py1, lineHalfW, r, g, b, lineAlpha);
        }
        px0 = px1;
        py0 = py1;
        prevValid = true;
      }
    }

    // Sweep shaded band (IQR or min/max) + central summary curve.
    if (showBand) {
      const band = this.band;
      const loArr = this.bandMode === "iqr" ? band.q25 : band.min;
      const hiArr = this.bandMode === "iqr" ? band.q75 : band.max;
      const midArr = this.bandMode === "iqr" ? band.median : band.mean;
      const [br, bg, bb] = hexToRgba("#38bdf8", 0.22);

      for (let i = 0; i < band.bins - 1; i++) {
        if (
          !Number.isFinite(loArr[i]) || !Number.isFinite(hiArr[i]) ||
          !Number.isFinite(loArr[i + 1]) || !Number.isFinite(hiArr[i + 1])
        ) {
          continue;
        }
        const x0 = this._xToPx(band.x[i]);
        const x1 = this._xToPx(band.x[i + 1]);
        const y0Lo = clampY(this._yToPx(loArr[i]));
        const y0Hi = clampY(this._yToPx(hiArr[i]));
        const y1Lo = clampY(this._yToPx(loArr[i + 1]));
        const y1Hi = clampY(this._yToPx(hiArr[i + 1]));
        vb.pushQuad(x0, y0Hi, x1, y1Hi, x1, y1Lo, x0, y0Lo, br, bg, bb, 0.22);
      }

      let prevValid = false;
      let px0 = 0;
      let py0 = 0;
      for (let i = 0; i < band.bins; i++) {
        const mv = midArr[i];
        if (!Number.isFinite(mv)) {
          prevValid = false;
          continue;
        }
        const px1 = this._xToPx(band.x[i]);
        const py1 = clampY(this._yToPx(mv));
        if (prevValid) {
          vb.pushSegment(px0, py0, px1, py1, 1.35, 0.22, 0.74, 0.97, 1.0);
        }
        px0 = px1;
        py0 = py1;
        prevValid = true;
      }
    }
  }

  _renderWebGPU() {
    const g = this.gpu;
    if (!g) return;
    this._buildGeometry();

    const { device, context, pipeline, uniformBuf, bindGroup } = g;
    device.queue.writeBuffer(uniformBuf, 0, new Float32Array([this.width, this.height, 0, 0]));

    const vertFloats = this.vb.length;
    const vertBytes = vertFloats * 4;
    const vertCount = (vertFloats / 6) | 0;

    if (vertBytes > 0) {
      if (!g.vbuf || g.vbufCap < vertBytes) {
        if (g.vbuf) g.vbuf.destroy();
        const nextCap = Math.max(65536, Math.ceil(vertBytes * 1.5));
        g.vbuf = device.createBuffer({
          size: nextCap,
          usage: GPUBufferUsage.VERTEX | GPUBufferUsage.COPY_DST,
        });
        g.vbufCap = nextCap;
      }
      device.queue.writeBuffer(g.vbuf, 0, this.vb.data.subarray(0, vertFloats));
    }

    const encoder = device.createCommandEncoder();
    const view = context.getCurrentTexture().createView();
    const pass = encoder.beginRenderPass({
      colorAttachments: [
        {
          view,
          clearValue: { r: 0.035, g: 0.047, b: 0.071, a: 1.0 },
          loadOp: "clear",
          storeOp: "store",
        },
      ],
    });

    if (vertCount > 0 && g.vbuf) {
      pass.setPipeline(pipeline);
      pass.setBindGroup(0, bindGroup);
      pass.setVertexBuffer(0, g.vbuf);
      pass.draw(vertCount);
    }
    pass.end();
    device.queue.submit([encoder.finish()]);
  }

  _renderCanvas2D() {
    const ctx = this.fallbackCtx;
    if (!ctx) return;

    ctx.save();
    ctx.setTransform(this.dpr, 0, 0, this.dpr, 0, 0);
    ctx.fillStyle = "#090c12";
    ctx.fillRect(0, 0, this.width, this.height);

    const p = this._plotRect();
    ctx.save();
    ctx.beginPath();
    ctx.rect(p.left, p.top, p.width, p.height);
    ctx.clip();

    // Horizontal gridlines
    ctx.strokeStyle = "rgba(35, 46, 66, 0.7)";
    ctx.lineWidth = 1;
    const yTicks = niceTicks(this.bounds.yMin, this.bounds.yMax, 6);
    for (const tv of yTicks) {
      const py = Math.round(this._yToPx(tv)) + 0.5;
      ctx.beginPath();
      ctx.moveTo(p.left, py);
      ctx.lineTo(p.left + p.width, py);
      ctx.stroke();
    }

    const showBand = this.band && this.bandMode !== "off" && this.series.length >= 2;

    // Individual series
    ctx.globalAlpha = showBand ? (this.series.length > 20 ? 0.16 : 0.28) : 0.92;
    ctx.lineWidth = showBand ? 1.1 : (this.series.length > 10 ? 1.4 : 1.8);
    for (const s of this.series) {
      ctx.strokeStyle = s.color;
      ctx.beginPath();
      let started = false;
      for (let i = 0; i < s.x.length; i++) {
        const xv = s.x[i];
        const yv = s.smoothed[i];
        if (!Number.isFinite(xv) || !Number.isFinite(yv)) {
          started = false;
          continue;
        }
        const px = this._xToPx(xv);
        const py = this._yToPx(yv);
        if (!started) {
          ctx.moveTo(px, py);
          started = true;
        } else {
          ctx.lineTo(px, py);
        }
      }
      ctx.stroke();
    }
    ctx.globalAlpha = 1;

    // Sweep band
    if (showBand) {
      const band = this.band;
      const loArr = this.bandMode === "iqr" ? band.q25 : band.min;
      const hiArr = this.bandMode === "iqr" ? band.q75 : band.max;
      const midArr = this.bandMode === "iqr" ? band.median : band.mean;

      ctx.fillStyle = "rgba(56, 189, 248, 0.2)";
      let segStart = -1;
      for (let i = 0; i <= band.bins; i++) {
        const ok = i < band.bins && Number.isFinite(loArr[i]) && Number.isFinite(hiArr[i]);
        if (ok && segStart < 0) segStart = i;
        if (!ok && segStart >= 0) {
          ctx.beginPath();
          for (let j = segStart; j < i; j++) {
            const px = this._xToPx(band.x[j]);
            const py = this._yToPx(hiArr[j]);
            if (j === segStart) ctx.moveTo(px, py);
            else ctx.lineTo(px, py);
          }
          for (let j = i - 1; j >= segStart; j--) {
            ctx.lineTo(this._xToPx(band.x[j]), this._yToPx(loArr[j]));
          }
          ctx.closePath();
          ctx.fill();
          segStart = -1;
        }
      }

      ctx.strokeStyle = "#38bdf8";
      ctx.lineWidth = 2.4;
      ctx.beginPath();
      let started = false;
      for (let i = 0; i < band.bins; i++) {
        const mv = midArr[i];
        if (!Number.isFinite(mv)) {
          started = false;
          continue;
        }
        const px = this._xToPx(band.x[i]);
        const py = this._yToPx(mv);
        if (!started) {
          ctx.moveTo(px, py);
          started = true;
        } else {
          ctx.lineTo(px, py);
        }
      }
      ctx.stroke();
    }

    ctx.restore();
    ctx.restore();
  }

  _renderOverlay() {
    const ctx = this.overlayCtx;
    if (!ctx) return;

    ctx.save();
    ctx.setTransform(this.dpr, 0, 0, this.dpr, 0, 0);
    ctx.clearRect(0, 0, this.width, this.height);

    const p = this._plotRect();

    // Axes border
    ctx.strokeStyle = "#232e42";
    ctx.lineWidth = 1;
    ctx.strokeRect(p.left + 0.5, p.top + 0.5, p.width, p.height);

    if (this.series.length > 0) {
      ctx.font = '10.5px ui-monospace, "JetBrains Mono", Menlo, Consolas, monospace';
      ctx.fillStyle = "#8a98b0";

      // Y ticks
      ctx.textAlign = "right";
      ctx.textBaseline = "middle";
      const yTicks = niceTicks(this.bounds.yMin, this.bounds.yMax, 6);
      for (const tv of yTicks) {
        const py = this._yToPx(tv);
        if (py < p.top + 4 || py > p.top + p.height - 4) continue;
        ctx.fillText(formatCompact(tv), p.left - 8, py);
      }

      // X ticks
      ctx.textAlign = "center";
      ctx.textBaseline = "top";
      const xTicks = niceTicks(this.bounds.xMin, this.bounds.xMax, Math.max(4, Math.floor(p.width / 120)));
      for (const tv of xTicks) {
        const px = this._xToPx(tv);
        if (px < p.left + 16 || px > p.left + p.width - 16) continue;
        ctx.beginPath();
        ctx.strokeStyle = "#32415c";
        ctx.moveTo(px + 0.5, p.top + p.height);
        ctx.lineTo(px + 0.5, p.top + p.height + 4);
        ctx.stroke();
        ctx.fillText(this._formatX(tv), px, p.top + p.height + 7);
      }
    }

    // Drag zoom selection
    if (this.dragStartPx !== null && this.dragCurrentPx !== null) {
      const a = Math.min(this.dragStartPx, this.dragCurrentPx);
      const b = Math.max(this.dragStartPx, this.dragCurrentPx);
      ctx.fillStyle = "rgba(56, 189, 248, 0.14)";
      ctx.fillRect(a, p.top, b - a, p.height);
      ctx.strokeStyle = "rgba(56, 189, 248, 0.7)";
      ctx.lineWidth = 1;
      ctx.beginPath();
      ctx.moveTo(a + 0.5, p.top);
      ctx.lineTo(a + 0.5, p.top + p.height);
      ctx.moveTo(b + 0.5, p.top);
      ctx.lineTo(b + 0.5, p.top + p.height);
      ctx.stroke();
    }

    // Hover crosshair & tooltip
    if (this.hoverX !== null && this.series.length > 0 && this.dragStartPx === null) {
      const targetX = this._pxToX(this.hoverX);
      const hx = Math.round(this.hoverX) + 0.5;
      ctx.strokeStyle = "rgba(138, 152, 176, 0.55)";
      ctx.setLineDash([3, 3]);
      ctx.lineWidth = 1;
      ctx.beginPath();
      ctx.moveTo(hx, p.top);
      ctx.lineTo(hx, p.top + p.height);
      ctx.stroke();
      ctx.setLineDash([]);

      this._updateTooltip(targetX, this.hoverX, ctx, p);
    } else {
      this.tooltipEl.classList.add("hidden");
    }

    ctx.restore();
  }

  _nearestIdx(xs, targetX) {
    const n = xs.length;
    if (n === 0) return -1;
    let lo = 0;
    let hi = n - 1;
    while (lo < hi) {
      const mid = (lo + hi) >> 1;
      if (xs[mid] < targetX) lo = mid + 1;
      else hi = mid;
    }
    if (lo > 0 && Math.abs(xs[lo - 1] - targetX) < Math.abs(xs[lo] - targetX)) {
      return lo - 1;
    }
    return lo;
  }

  _updateTooltip(targetX, pxX, ctx, p) {
    const rows = [];
    const maxRows = 10;

    // Show band summary row first if active.
    if (this.band && this.bandMode !== "off" && this.series.length >= 2) {
      const bi = this._nearestIdx(this.band.x, targetX);
      if (bi >= 0) {
        const bx = this.band.x[bi];
        const bpx = this._xToPx(bx);
        const mid = this.bandMode === "iqr" ? this.band.median[bi] : this.band.mean[bi];
        const lo = this.bandMode === "iqr" ? this.band.q25[bi] : this.band.min[bi];
        const hi = this.bandMode === "iqr" ? this.band.q75[bi] : this.band.max[bi];
        if (Number.isFinite(mid)) {
          ctx.fillStyle = "#38bdf8";
          ctx.beginPath();
          ctx.arc(bpx, this._yToPx(mid), 3.5, 0, Math.PI * 2);
          ctx.fill();
          rows.push({
            color: "#38bdf8",
            label: `${this.bandMode === "iqr" ? "med" : "mean"} (n=${this.band.count[bi]})`,
            val: `${formatCompact(mid)} [${formatCompact(lo)}, ${formatCompact(hi)}]`,
          });
        }
      }
    }

    const candidates = [];
    for (const s of this.series) {
      const idx = this._nearestIdx(s.x, targetX);
      if (idx < 0) continue;
      const mv = s.mean[idx];
      const sm = s.smoothed[idx];
      if (!Number.isFinite(mv) && !Number.isFinite(sm)) continue;
      candidates.push({
        runId: s.runId,
        color: s.color,
        x: s.x[idx],
        mean: mv,
        min: s.min[idx],
        max: s.max[idx],
        smoothed: sm,
      });
    }

    candidates.sort((a, b) => (b.smoothed ?? b.mean) - (a.smoothed ?? a.mean));
    const shown = candidates.slice(0, maxRows);

    for (const c of shown) {
      if (this.series.length <= 16) {
        const cx = this._xToPx(c.x);
        const cy = this._yToPx(Number.isFinite(c.smoothed) ? c.smoothed : c.mean);
        if (cy >= p.top && cy <= p.top + p.height) {
          ctx.fillStyle = c.color;
          ctx.beginPath();
          ctx.arc(cx, cy, 3, 0, Math.PI * 2);
          ctx.fill();
        }
      }
      const valStr =
        this.series.length === 1
          ? `${formatCompact(c.mean)} (${formatCompact(c.min)}..${formatCompact(c.max)})`
          : formatCompact(Number.isFinite(c.smoothed) ? c.smoothed : c.mean);
      rows.push({ color: c.color, label: c.runId, val: valStr });
    }

    if (rows.length === 0) {
      this.tooltipEl.classList.add("hidden");
      return;
    }

    let html = `<div class="tt-header">${this.xMode}: ${escapeHtml(this._formatX(targetX))}</div>`;
    for (const r of rows) {
      html += `<div class="tt-row"><span class="tt-run"><span class="tt-dot" style="background:${r.color}"></span>${escapeHtml(r.label)}</span><span class="tt-vals">${escapeHtml(r.val)}</span></div>`;
    }
    if (candidates.length > maxRows) {
      html += `<div class="tt-row muted"><span>+${candidates.length - maxRows} more runs</span></div>`;
    }

    this.tooltipEl.innerHTML = html;
    this.tooltipEl.classList.remove("hidden");

    const ttW = this.tooltipEl.offsetWidth || 220;
    const ttH = this.tooltipEl.offsetHeight || 100;
    let left = pxX + 14;
    if (left + ttW > this.width - 8) left = pxX - ttW - 14;
    left = Math.max(8, left);
    const top = Math.max(8, Math.min(this.height - ttH - 8, p.top + 8));
    this.tooltipEl.style.left = `${left}px`;
    this.tooltipEl.style.top = `${top}px`;
  }
}

function escapeHtml(s) {
  return String(s).replace(/[&<>"']/g, (c) => {
    switch (c) {
      case "&": return "&amp;";
      case "<": return "&lt;";
      case ">": return "&gt;";
      case '"': return "&quot;";
      case "'": return "&#39;";
      default: return c;
    }
  });
}
