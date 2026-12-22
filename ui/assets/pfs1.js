// Binary decoders for PFS1 series slabs and PUF1 EVAL_FRAME packets,
// plus fast Float32Array EMA smoothing and sweep band aggregation.

export const PFS1_MAGIC = 0x31534650; // "PFS1" little-endian
export const PUF1_MAGIC = 0x31465550; // "PUF1" little-endian
export const PUF1_TYPE_EVAL_FRAME = 5;

export const PIXFMT = Object.freeze({
  RGB24: 1,
  RGBA32: 2,
  NETHACK_CELLS: 3,
  CRAFTAX_TILES: 4,
  H264_ANNEXB: 5,
});

export const PIXFMT_NAME = Object.freeze({
  [PIXFMT.RGB24]: "RGB24",
  [PIXFMT.RGBA32]: "RGBA32",
  [PIXFMT.NETHACK_CELLS]: "NETHACK_CELLS",
  [PIXFMT.CRAFTAX_TILES]: "CRAFTAX_TILES",
  [PIXFMT.H264_ANNEXB]: "H264_ANNEXB",
});

// Detect host endianness once so aligned LE buffers can take zero-copy path.
const IS_LITTLE_ENDIAN = (() => {
  const b = new ArrayBuffer(4);
  new DataView(b).setUint32(0, 0x01020304, true);
  return new Uint32Array(b)[0] === 0x01020304;
})();

/**
 * Normalize a hex run_hash string (strip 0x, lowercase, trim leading zeros optional).
 */
export function normalizeRunHash(val) {
  if (typeof val === "bigint") {
    return val.toString(16).padStart(16, "0");
  }
  const s = String(val ?? "").trim().toLowerCase().replace(/^0x/, "");
  if (!s) return "";
  return /^[0-9a-f]+$/.test(s) ? s.padStart(16, "0") : s;
}

/**
 * Wrap ArrayBuffer or TypedArray/DataView into { buffer, byteOffset, byteLength }.
 */
function asByteSlice(input) {
  if (input instanceof ArrayBuffer) {
    return { buffer: input, byteOffset: 0, byteLength: input.byteLength };
  }
  if (ArrayBuffer.isView(input)) {
    return {
      buffer: input.buffer,
      byteOffset: input.byteOffset,
      byteLength: input.byteLength,
    };
  }
  throw new TypeError("Expected ArrayBuffer or ArrayBufferView");
}

/**
 * Read `count` little-endian f32 values safely, zero-copy when 4-byte aligned on LE host.
 */
function readF32Array(dv, buf, baseOffset, relOffset, count) {
  if (count === 0) return new Float32Array(0);
  const absOff = baseOffset + relOffset;
  if (IS_LITTLE_ENDIAN && (absOff & 3) === 0) {
    return new Float32Array(buf, absOff, count);
  }
  const out = new Float32Array(count);
  for (let i = 0; i < count; i++) {
    out[i] = dv.getFloat32(relOffset + (i << 2), true);
  }
  return out;
}

/**
 * Decode a raw little-endian PFS1 binary series response.
 * Header (16B): u32 magic, u32 num_runs, u32 buckets_req, u32 flags
 * Per run: u64 run_hash, u32 count, u32 total_points,
 *          f32 x[count], f32 min[count], f32 max[count], f32 mean[count]
 */
export function decodePFS1(input) {
  const { buffer, byteOffset, byteLength } = asByteSlice(input);
  if (byteLength < 16) {
    throw new Error(`PFS1 buffer too small (${byteLength}B < 16B header)`);
  }

  const dv = new DataView(buffer, byteOffset, byteLength);
  const magic = dv.getUint32(0, true);
  if (magic !== PFS1_MAGIC) {
    throw new Error(
      `Invalid PFS1 magic: 0x${magic.toString(16).padStart(8, "0")} (expected 0x${PFS1_MAGIC.toString(16)})`
    );
  }

  const numRuns = dv.getUint32(4, true);
  const bucketsReq = dv.getUint32(8, true);
  const flags = dv.getUint32(12, true);

  const runs = new Array(numRuns);
  let off = 16;

  for (let r = 0; r < numRuns; r++) {
    if (off + 16 > byteLength) {
      throw new Error(`PFS1 truncated at run ${r} header (offset ${off}, length ${byteLength})`);
    }
    const runHashBigInt = dv.getBigUint64(off, true);
    const runHash = runHashBigInt.toString(16).padStart(16, "0");
    const count = dv.getUint32(off + 8, true);
    const totalPoints = dv.getUint32(off + 12, true);
    off += 16;

    const arrBytes = count * 4;
    const needed = arrBytes * 4;
    if (off + needed > byteLength) {
      throw new Error(
        `PFS1 truncated at run ${r} arrays (need ${needed}B at offset ${off}, length ${byteLength})`
      );
    }

    const x = readF32Array(dv, buffer, byteOffset, off, count);
    off += arrBytes;
    const min = readF32Array(dv, buffer, byteOffset, off, count);
    off += arrBytes;
    const max = readF32Array(dv, buffer, byteOffset, off, count);
    off += arrBytes;
    const mean = readF32Array(dv, buffer, byteOffset, off, count);
    off += arrBytes;

    runs[r] = { runHash, runHashBigInt, count, totalPoints, x, min, max, mean };
  }

  return { magic, numRuns, bucketsReq, flags, runs };
}

/**
 * Decode a raw little-endian PUF1 EVAL_FRAME packet.
 * 16B common header + 32B eval metadata (off 16..48) + payload bytes.
 */
export function decodeEvalFrame(input) {
  const { buffer, byteOffset, byteLength } = asByteSlice(input);
  if (byteLength < 48) {
    throw new Error(`EVAL_FRAME buffer too small (${byteLength}B < 48B)`);
  }

  const dv = new DataView(buffer, byteOffset, byteLength);
  const magic = dv.getUint32(0, true);
  if (magic !== PUF1_MAGIC) {
    throw new Error(`Invalid PUF1 magic: 0x${magic.toString(16).padStart(8, "0")}`);
  }

  const type = dv.getUint8(4);
  if (type !== PUF1_TYPE_EVAL_FRAME) {
    throw new Error(`Unexpected PUF1 frame type ${type} (expected ${PUF1_TYPE_EVAL_FRAME})`);
  }

  const headerFlags = dv.getUint8(5);
  const aux = dv.getUint16(6, true);
  const payloadBytes = dv.getUint32(8, true);
  const seq = dv.getUint32(12, true);

  // 32B eval metadata starts at offset 16 (u64+u32+u16+u16+u8+u8+u16+f32+f32+u32 = 32B).
  const episodeId = dv.getBigUint64(16, true);
  const step = dv.getUint32(24, true);
  const width = dv.getUint16(28, true);
  const height = dv.getUint16(30, true);
  const pixfmt = dv.getUint8(32);
  const evalFlags = dv.getUint8(33);
  const reserved = dv.getUint16(34, true);
  const reward = dv.getFloat32(36, true);
  const epReturn = dv.getFloat32(40, true);
  const action = dv.getUint32(44, true);

  const metaEnd = 48;
  const avail = Math.max(0, byteLength - metaEnd);
  const declaredDataLen = payloadBytes >= 32 ? payloadBytes - 32 : avail;
  const dataLen = Math.min(avail, declaredDataLen);
  const payload = new Uint8Array(buffer, byteOffset + metaEnd, dataLen);

  return {
    magic,
    type,
    headerFlags,
    aux,
    payloadBytes,
    seq,
    episodeId,
    step,
    width,
    height,
    pixfmt,
    pixfmtName: PIXFMT_NAME[pixfmt] || `FMT_${pixfmt}`,
    evalFlags,
    reserved,
    reward,
    epReturn,
    action,
    payload,
  };
}

/**
 * Exponential moving average over a Float32Array.
 * Handles NaN / non-finite gaps cleanly without poisoning subsequent samples.
 */
export function applyEMA(src, alpha, out) {
  const n = src.length;
  const dst = out && out.length >= n ? out : new Float32Array(n);
  if (n === 0) return dst;

  if (alpha <= 0) {
    dst.set(src);
    return dst;
  }

  const a = alpha > 0.999 ? 0.999 : alpha;
  const oneMinusA = 1.0 - a;
  let hasPrev = false;
  let prev = 0.0;

  for (let i = 0; i < n; i++) {
    const v = src[i];
    if (v - v === 0) {
      prev = hasPrev ? a * prev + oneMinusA * v : v;
      hasPrev = true;
      dst[i] = prev;
    } else {
      dst[i] = NaN;
    }
  }
  return dst;
}

/**
 * Linear interpolation helper using a monotonically advancing cursor.
 */
function interpAt(xs, ys, xTarget, cursorState) {
  const n = xs.length;
  if (n === 0) return NaN;
  if (xTarget < xs[0] || xTarget > xs[n - 1]) return NaN;
  if (n === 1) return ys[0] - ys[0] === 0 ? ys[0] : NaN;

  let j = cursorState.j;
  if (j >= n - 1) j = n - 2;
  while (j < n - 2 && xs[j + 1] < xTarget) {
    j++;
  }
  cursorState.j = j;

  const x0 = xs[j];
  const x1 = xs[j + 1];
  const y0 = ys[j];
  const y1 = ys[j + 1];

  const f0 = y0 - y0 === 0;
  const f1 = y1 - y1 === 0;
  if (!f0 && !f1) return NaN;
  if (f0 && !f1) return y0;
  if (!f0 && f1) return y1;

  const span = x1 - x0;
  if (span <= 0) return 0.5 * (y0 + y1);
  const t = (xTarget - x0) / span;
  return y0 + t * (y1 - y0);
}

/**
 * Compute percentile via linear interpolation on a sorted Float32Array slice [0..len).
 */
function sortedQuantile(sorted, len, q) {
  if (len === 0) return NaN;
  if (len === 1) return sorted[0];
  const pos = q * (len - 1);
  const lo = Math.floor(pos);
  const hi = Math.min(len - 1, lo + 1);
  const frac = pos - lo;
  return sorted[lo] + frac * (sorted[hi] - sorted[lo]);
}

/**
 * Compute sweep summary band (median, q25, q75, mean, min, max, count) across series.
 * Each item in `seriesList` must have `{ x: Float32Array, y: Float32Array }`.
 */
export function computeSweepBand(seriesList, numBins = 256) {
  const rCount = seriesList.length;
  if (rCount === 0 || numBins <= 0) {
    return null;
  }

  let xMin = Infinity;
  let xMax = -Infinity;
  let validSeries = 0;

  for (let r = 0; r < rCount; r++) {
    const s = seriesList[r];
    const n = s.x.length;
    if (n === 0) continue;
    validSeries++;
    const sMin = s.x[0];
    const sMax = s.x[n - 1];
    if (Number.isFinite(sMin) && sMin < xMin) xMin = sMin;
    if (Number.isFinite(sMax) && sMax > xMax) xMax = sMax;
  }

  if (validSeries === 0 || !Number.isFinite(xMin) || !Number.isFinite(xMax)) {
    return null;
  }

  const bins = xMax === xMin ? 1 : Math.max(2, numBins | 0);
  const x = new Float32Array(bins);
  const median = new Float32Array(bins);
  const q25 = new Float32Array(bins);
  const q75 = new Float32Array(bins);
  const mean = new Float32Array(bins);
  const min = new Float32Array(bins);
  const max = new Float32Array(bins);
  const count = new Uint32Array(bins);

  const cursors = new Array(rCount);
  for (let r = 0; r < rCount; r++) cursors[r] = { j: 0 };
  const scratch = new Float32Array(rCount);

  const step = bins > 1 ? (xMax - xMin) / (bins - 1) : 0;

  for (let b = 0; b < bins; b++) {
    const xt = b === bins - 1 ? xMax : xMin + b * step;
    x[b] = xt;

    let k = 0;
    let sum = 0;
    let lo = Infinity;
    let hi = -Infinity;

    for (let r = 0; r < rCount; r++) {
      const s = seriesList[r];
      const val = interpAt(s.x, s.y, xt, cursors[r]);
      if (Number.isFinite(val)) {
        scratch[k++] = val;
        sum += val;
        if (val < lo) lo = val;
        if (val > hi) hi = val;
      }
    }

    count[b] = k;
    if (k === 0) {
      median[b] = NaN;
      q25[b] = NaN;
      q75[b] = NaN;
      mean[b] = NaN;
      min[b] = NaN;
      max[b] = NaN;
      continue;
    }

    // Insertion sort is faster than TypedArray.sort for small k; subarray.sort for larger k.
    if (k <= 32) {
      for (let i = 1; i < k; i++) {
        const key = scratch[i];
        let p = i - 1;
        while (p >= 0 && scratch[p] > key) {
          scratch[p + 1] = scratch[p];
          p--;
        }
        scratch[p + 1] = key;
      }
    } else {
      scratch.subarray(0, k).sort();
    }

    median[b] = sortedQuantile(scratch, k, 0.5);
    q25[b] = sortedQuantile(scratch, k, 0.25);
    q75[b] = sortedQuantile(scratch, k, 0.75);
    mean[b] = sum / k;
    min[b] = lo;
    max[b] = hi;
  }

  return { bins, x, median, q25, q75, mean, min, max, count };
}

/**
 * Format compact numeric values for chart axes and tooltips.
 */
export function formatCompact(v) {
  if (!Number.isFinite(v)) return "—";
  const abs = Math.abs(v);
  if (abs === 0) return "0";
  if (abs >= 1e9) return (v / 1e9).toFixed(2) + "B";
  if (abs >= 1e6) return (v / 1e6).toFixed(2) + "M";
  if (abs >= 1e3) return (v / 1e3).toFixed(abs >= 1e4 ? 1 : 2) + "K";
  if (abs >= 100) return v.toFixed(1);
  if (abs >= 1) return v.toFixed(2);
  if (abs >= 0.01) return v.toFixed(4);
  return v.toExponential(2);
}

/**
 * Format uptime seconds into compact HH:MM:SS or XmYs.
 */
export function formatDuration(sec) {
  if (!Number.isFinite(sec) || sec < 0) return "—";
  const s = Math.floor(sec);
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const r = s % 60;
  if (h > 0) return `${h}h${String(m).padStart(2, "0")}m`;
  if (m > 0) return `${m}m${String(r).padStart(2, "0")}s`;
  return `${sec.toFixed(sec >= 10 ? 0 : 1)}s`;
}

/**
 * Format bytes to human-readable string.
 */
export function formatBytes(bytes) {
  if (!Number.isFinite(bytes) || bytes < 0) return "—";
  if (bytes < 1024) return `${bytes} B`;
  const units = ["KB", "MB", "GB", "TB"];
  let val = bytes / 1024;
  let u = 0;
  while (val >= 1024 && u < units.length - 1) {
    val /= 1024;
    u++;
  }
  return `${val.toFixed(val >= 100 ? 0 : val >= 10 ? 1 : 2)} ${units[u]}`;
}
