import {
  applyEMA,
  computeSweepBand,
  decodePFS1,
  formatBytes,
  formatCompact,
  formatDuration,
  normalizeRunHash,
} from "./pfs1.js";
import { TelemetryChart } from "./chart.js";
import { EvalPlayer } from "./eval_player.js";

const PALETTE = [
  "#38bdf8", "#34d399", "#fbbf24", "#f472b6", "#a78bfa",
  "#fb923c", "#2dd4bf", "#60a5fa", "#4ade80", "#facc15",
  "#f87171", "#c084fc", "#22d3ee", "#a3e635", "#e879f9",
];

const RUN_ROW_H = 52;
const GROUP_ROW_H = 30;
const OVERSCAN = 6;
const DEFAULT_BUCKETS = 512;

// Deterministic color per run hash so colors stay stable across filters/metrics.
function colorForRun(hash) {
  let h = 2166136261 >>> 0;
  for (let i = 0; i < hash.length; i++) {
    h ^= hash.charCodeAt(i);
    h = Math.imul(h, 16777619) >>> 0;
  }
  return PALETTE[h % PALETTE.length];
}

function escapeHtml(s) {
  return String(s ?? "").replace(/[&<>"']/g, (c) => {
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

function sweepGroupKey(run) {
  const id = run.run_id || "";
  const m = id.match(/^(sweep_[0-9]+|[a-zA-Z0-9-]+?)[_-]\d{3,}$/);
  if (m) return `${run.env || "env"} · ${m[1]}`;
  return run.env || "default";
}

function metricGroupName(key) {
  const idx = key.indexOf("/");
  if (idx < 0) return "scalars";
  const prefix = key.slice(0, idx);
  if (["env", "loss", "perf", "rnd", "pool"].includes(prefix)) return prefix;
  return prefix || "scalars";
}

function formatUtcFromNs(ns) {
  if (!ns || !Number.isFinite(Number(ns))) return "—";
  const ms = Number(ns) / 1e6;
  if (ms < 1e9) return "—";
  const d = new Date(ms);
  if (Number.isNaN(d.getTime())) return "—";
  return d.toISOString().replace("T", " ").slice(0, 19) + "Z";
}

const state = {
  role: null, // "read" | "admin" | null
  livePoll: true,
  pollTimer: null,
  activeTab: "charts",

  runs: [],
  runsByHash: new Map(),
  filteredRuns: [],
  virtualItems: [], // [{ type: 'group'|'run', y, h, key?, label?, count?, run? }]
  totalListHeight: 0,
  collapsedGroups: new Set(),

  selectedHashes: new Set(),
  inspectedHash: "",

  searchQuery: "",
  envFilter: "",
  statusFilter: "all",
  groupBySweep: false,

  metric: "",
  xMode: "steps",
  emaAlpha: 0.6,
  bandMode: "iqr",
  zoomRange: null, // { xMin, xMax } | null

  cachedPFS1: null,
  lastFetchMs: 0,
  seriesReqSeq: 0,

  checkpoints: [],
};

// DOM References
const $ = (id) => document.getElementById(id);

const els = {
  statTotal: $("stat-total-runs"),
  statActive: $("stat-active-runs"),
  statSelected: $("stat-selected-runs"),
  statDrops: $("stat-total-drops"),

  rendererBadge: $("renderer-badge"),
  roleBadge: $("role-badge"),
  btnLivePoll: $("btn-live-poll"),
  livePollLabel: $("live-poll-label"),
  btnRefresh: $("btn-refresh"),
  btnLogout: $("btn-logout"),

  runSearch: $("run-search"),
  envFilter: $("env-filter"),
  btnGroupSweep: $("btn-group-sweep"),
  statusChips: $("status-chips"),
  sidebarCount: $("sidebar-count"),
  btnSelectAll: $("btn-select-all"),
  btnSelectNone: $("btn-select-none"),
  btnSelectRunning: $("btn-select-running"),

  listViewport: $("run-list-viewport"),
  listSpacer: $("run-list-spacer"),
  listItems: $("run-list-items"),
  listEmpty: $("run-list-empty"),

  inspectedLabel: $("inspected-run-label"),
  tabCkptCount: $("tab-ckpt-count"),

  metricInput: $("metric-search-input"),
  metricToggle: $("metric-dropdown-toggle"),
  metricDropdown: $("metric-dropdown"),
  xaxisToggle: $("xaxis-toggle"),
  emaSlider: $("ema-slider"),
  emaVal: $("ema-val"),
  bandToggle: $("band-toggle"),
  chartPerf: $("chart-perf"),
  btnResetZoom: $("btn-reset-zoom"),
  chartLegend: $("chart-legend"),
  chartRangeInfo: $("chart-range-info"),

  evalRunSelect: $("eval-run-select"),
  evalRateToggle: $("eval-rate-toggle"),
  btnEvalPoll: $("btn-eval-poll"),
  evalPollLabel: $("eval-poll-label"),
  btnEvalOnce: $("btn-eval-once"),
  evalStatusPill: $("eval-status-pill"),
  evalAdminPanel: $("eval-admin-panel"),
  evalLaunchForm: $("eval-launch-form"),
  evalBinInput: $("eval-bin-input"),
  evalCkptInput: $("eval-ckpt-input"),
  evalArgsInput: $("eval-args-input"),
  evalLaunchMsg: $("eval-launch-msg"),

  ckptRunSelect: $("ckpt-run-select"),
  btnCkptRefresh: $("btn-ckpt-refresh"),
  ckptSummary: $("ckpt-summary"),
  ckptTbody: $("ckpt-tbody"),
  ckptEmpty: $("ckpt-empty"),

  cfgDiffOnly: $("cfg-diff-only"),
  cfgSearch: $("cfg-search"),
  cfgSummary: $("cfg-summary"),
  cfgThead: $("cfg-thead"),
  cfgTbody: $("cfg-tbody"),
  cfgEmpty: $("cfg-empty"),

  loginModal: $("login-modal"),
  loginForm: $("login-form"),
  loginTokenInput: $("login-token-input"),
  loginError: $("login-error"),
};

// Chart & Eval Player
const chart = new TelemetryChart({
  gpuCanvas: $("chart-gpu-canvas"),
  overlayCanvas: $("chart-overlay-canvas"),
  tooltipEl: $("chart-tooltip"),
  emptyEl: $("chart-empty"),
  onZoom: (xMin, xMax) => {
    state.zoomRange = { xMin, xMax };
    els.btnResetZoom.classList.remove("hidden");
    fetchSeries();
  },
  onResetZoom: () => {
    if (!state.zoomRange) return;
    state.zoomRange = null;
    els.btnResetZoom.classList.add("hidden");
    fetchSeries();
  },
  onRendererChange: (mode) => {
    els.rendererBadge.textContent = mode;
    els.rendererBadge.className = mode === "WebGPU" ? "badge badge-gpu" : "badge badge-muted";
  },
});

const PUF_TOKEN_KEY = "puf_token";

function getStoredToken() {
  try {
    return window.sessionStorage.getItem(PUF_TOKEN_KEY) || "";
  } catch {
    return "";
  }
}

function setStoredToken(tok) {
  try {
    if (tok) window.sessionStorage.setItem(PUF_TOKEN_KEY, tok);
    else window.sessionStorage.removeItem(PUF_TOKEN_KEY);
  } catch {
    // Ignore storage access errors in private browsing contexts
  }
}

function normalizePastedToken(raw) {
  const s = String(raw || "").trim();
  if (!s) return "";
  try {
    if (/^https?:\/\//i.test(s) || s.startsWith("/auth/login")) {
      const u = new URL(s, window.location.origin);
      const t = u.searchParams.get("token");
      if (t) return t.trim();
    }
  } catch {
    // Not a URL; fall through
  }
  const m = s.match(/token=([^\s&]+)/i);
  if (m) return decodeURIComponent(m[1]).trim();
  const labelMatch = s.match(/(?:read_token|admin_token)\s*[:=]\s*(\S+)/i);
  if (labelMatch) return labelMatch[1].trim();
  return s;
}

function apiFetch(url, opts = {}) {
  const tok = getStoredToken();
  const headers = new Headers(opts.headers || {});
  if (tok && !headers.has("Authorization")) {
    headers.set("Authorization", `Bearer ${tok}`);
  }
  return fetch(url, {
    credentials: "same-origin",
    cache: "no-store",
    ...opts,
    headers,
  });
}

const evalPlayer = new EvalPlayer({
  canvas: $("eval-canvas"),
  emptyEl: $("eval-empty"),
  statusPill: els.evalStatusPill,
  fetchFn: apiFetch,
  hudEls: {
    pixfmt: $("hud-pixfmt"),
    ep: $("hud-ep"),
    step: $("hud-step"),
    reward: $("hud-reward"),
    return: $("hud-return"),
    action: $("hud-action"),
    seq: $("hud-seq"),
    fps: $("hud-fps"),
  },
});

// ---- Virtualized Run List (DOM Recycling) ----
const rowPool = new Map(); // slotKey -> DOM node
let scrollRafPending = false;

function scheduleVirtualRender() {
  if (scrollRafPending) return;
  scrollRafPending = true;
  requestAnimationFrame(() => {
    scrollRafPending = false;
    renderVirtualList();
  });
}

function buildVirtualItems() {
  const q = state.searchQuery.trim().toLowerCase();
  const envF = state.envFilter;
  const stF = state.statusFilter;

  const filtered = [];
  for (const run of state.runs) {
    if (envF && run.env !== envF) continue;
    if (stF !== "all" && run.status !== stF) continue;
    if (q) {
      const hay = `${run.run_id} ${run.run_hash} ${run.env} ${run.host}`.toLowerCase();
      if (!hay.includes(q)) continue;
    }
    filtered.push(run);
  }

  state.filteredRuns = filtered;
  const items = [];
  let y = 0;

  if (state.groupBySweep) {
    const groups = new Map();
    for (const run of filtered) {
      const gKey = sweepGroupKey(run);
      if (!groups.has(gKey)) groups.set(gKey, []);
      groups.get(gKey).push(run);
    }
    for (const [gKey, runs] of groups.entries()) {
      items.push({ type: "group", y, h: GROUP_ROW_H, key: gKey, label: gKey, count: runs.length });
      y += GROUP_ROW_H;
      if (!state.collapsedGroups.has(gKey)) {
        for (const run of runs) {
          items.push({ type: "run", y, h: RUN_ROW_H, run });
          y += RUN_ROW_H;
        }
      }
    }
  } else {
    for (const run of filtered) {
      items.push({ type: "run", y, h: RUN_ROW_H, run });
      y += RUN_ROW_H;
    }
  }

  state.virtualItems = items;
  state.totalListHeight = y;
  els.listSpacer.style.height = `${y}px`;
  els.sidebarCount.textContent = `${filtered.length} / ${state.runs.length}`;
  els.listEmpty.classList.toggle("hidden", filtered.length > 0);
  renderVirtualList();
}

function findFirstVisibleIndex(items, scrollTop) {
  let lo = 0;
  let hi = items.length;
  while (lo < hi) {
    const mid = (lo + hi) >> 1;
    if (items[mid].y + items[mid].h <= scrollTop) lo = mid + 1;
    else hi = mid;
  }
  return lo;
}

function createRunRowEl() {
  const row = document.createElement("div");
  row.className = "run-row";
  row.setAttribute("role", "option");

  const cb = document.createElement("input");
  cb.type = "checkbox";
  cb.className = "run-row-check";
  cb.setAttribute("aria-label", "Select run for chart");

  const swatch = document.createElement("span");
  swatch.className = "run-swatch";

  const meta = document.createElement("div");
  meta.className = "run-meta";

  const top = document.createElement("div");
  top.className = "run-top";
  const idEl = document.createElement("span");
  idEl.className = "run-id";
  const statusEl = document.createElement("span");
  statusEl.className = "status-pill";
  top.append(idEl, statusEl);

  const bot = document.createElement("div");
  bot.className = "run-bottom";
  const ehEl = document.createElement("span");
  ehEl.className = "run-env-host";
  const numEl = document.createElement("span");
  numEl.className = "run-nums tabular";
  bot.append(ehEl, numEl);

  meta.append(top, bot);
  row.append(cb, swatch, meta);

  row._refs = { cb, swatch, idEl, statusEl, ehEl, numEl };

  cb.addEventListener("click", (e) => {
    e.stopPropagation();
    const h = row.dataset.hash;
    if (!h) return;
    if (cb.checked) state.selectedHashes.add(h);
    else state.selectedHashes.delete(h);
    onSelectionChanged();
  });

  row.addEventListener("click", () => {
    const h = row.dataset.hash;
    if (!h) return;
    inspectRun(h);
  });

  return row;
}

function createGroupRowEl() {
  const row = document.createElement("div");
  row.className = "run-group-row";
  const left = document.createElement("div");
  left.className = "run-group-left";
  const caret = document.createElement("span");
  caret.className = "caret";
  const name = document.createElement("span");
  name.className = "run-group-name";
  left.append(caret, name);
  const count = document.createElement("span");
  count.className = "tabular";
  row.append(left, count);

  row._refs = { caret, name, count };
  row.addEventListener("click", () => {
    const gKey = row.dataset.groupKey;
    if (!gKey) return;
    if (state.collapsedGroups.has(gKey)) state.collapsedGroups.delete(gKey);
    else state.collapsedGroups.add(gKey);
    buildVirtualItems();
  });
  return row;
}

function renderVirtualList() {
  const items = state.virtualItems;
  const scrollTop = els.listViewport.scrollTop;
  const viewH = els.listViewport.clientHeight || 400;

  const first = Math.max(0, findFirstVisibleIndex(items, scrollTop) - OVERSCAN);
  let last = first;
  const limitY = scrollTop + viewH;
  while (last < items.length && items[last].y < limitY) last++;
  last = Math.min(items.length, last + OVERSCAN);

  const activeKeys = new Set();

  for (let i = first; i < last; i++) {
    const it = items[i];
    const slotKey = it.type === "group" ? `g:${it.key}` : `r:${it.run.run_hash}`;
    activeKeys.add(slotKey);

    let node = rowPool.get(slotKey);
    if (!node) {
      node = it.type === "group" ? createGroupRowEl() : createRunRowEl();
      rowPool.set(slotKey, node);
      els.listItems.appendChild(node);
    }

    node.style.transform = `translateY(${it.y}px)`;

    if (it.type === "group") {
      node.dataset.groupKey = it.key;
      const collapsed = state.collapsedGroups.has(it.key);
      node._refs.caret.textContent = collapsed ? "▸" : "▾";
      node._refs.name.textContent = it.label;
      node._refs.count.textContent = String(it.count);
    } else {
      const r = it.run;
      const h = r.run_hash;
      const selected = state.selectedHashes.has(h);
      const inspected = state.inspectedHash === h;
      node.dataset.hash = h;
      node.classList.toggle("inspected", inspected);
      node.setAttribute("aria-selected", selected ? "true" : "false");
      node._refs.cb.checked = selected;
      node._refs.swatch.style.background = colorForRun(h);
      node._refs.idEl.textContent = r.run_id || h.slice(0, 12);
      node._refs.idEl.title = `${r.run_id || ""} (${h})`;
      node._refs.statusEl.textContent = r.status === "early_stop" ? "stop" : (r.status || "—");
      node._refs.statusEl.className = `status-pill status-${r.status || "done"}`;
      node._refs.ehEl.textContent = `${r.env || "—"} · ${r.host || "—"}`;
      const scoreStr = Number.isFinite(r.final_score) ? formatCompact(r.final_score) : "—";
      const stepStr = Number.isFinite(r.latest_steps) ? formatCompact(r.latest_steps) : "0";
      node._refs.numEl.textContent = `${scoreStr} · ${stepStr}`;
    }
  }

  for (const [k, node] of rowPool.entries()) {
    if (!activeKeys.has(k)) {
      node.remove();
      rowPool.delete(k);
    }
  }
}

// ---- Auth ----
function showLoginModal(errorMsg = "") {
  stopLivePoll();
  evalPlayer.stop();
  els.loginModal.classList.remove("hidden");
  if (errorMsg) {
    els.loginError.textContent = errorMsg;
    els.loginError.classList.remove("hidden");
  } else {
    els.loginError.classList.add("hidden");
  }
  els.loginTokenInput.focus();
}

function hideLoginModal() {
  els.loginModal.classList.add("hidden");
  els.loginError.classList.add("hidden");
}

function setRole(role) {
  state.role = role;
  els.roleBadge.textContent = role || "none";
  els.roleBadge.className = role === "admin" ? "badge badge-admin" : "badge badge-read";
  els.evalAdminPanel.classList.toggle("hidden", role !== "admin");
}

async function handleInitialAuth() {
  const params = new URLSearchParams(window.location.search);
  const urlToken = params.get("token");

  if (urlToken) {
    const cleanTok = normalizePastedToken(urlToken);
    // Scrub token from browser URL immediately after reading it.
    params.delete("token");
    const qs = params.toString();
    const cleanUrl = `${window.location.pathname}${qs ? "?" + qs : ""}${window.location.hash}`;
    window.history.replaceState(null, "", cleanUrl);

    try {
      const loginRes = await fetch("/auth/login", {
        method: "POST",
        credentials: "same-origin",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ token: cleanTok }),
      });
      if (!loginRes.ok) {
        setStoredToken("");
        showLoginModal("Invalid access token in URL. Tokens stay valid until puffer_tel_server restarts.");
        return false;
      }
      setStoredToken(cleanTok);
    } catch {
      showLoginModal("Network error while authenticating URL token.");
      return false;
    }
  }

  return checkMe(Boolean(getStoredToken()));
}

async function checkMe(hadStoredToken = false) {
  try {
    const res = await apiFetch("/api/me");
    if (res.status === 401) {
      setStoredToken("");
      showLoginModal(
        hadStoredToken
          ? "Session expired or server restarted — paste the current token from the puffer_tel_server terminal."
          : ""
      );
      return false;
    }
    if (!res.ok) {
      showLoginModal(`Auth check failed (HTTP ${res.status})`);
      return false;
    }
    const data = await res.json();
    setRole(data.role || "read");
    els.btnLogout.hidden = data.auth_required === false || data.local_no_auth === true;
    hideLoginModal();
    return true;
  } catch {
    showLoginModal("Cannot reach telemetry server.");
    return false;
  }
}

async function submitLogin(rawToken) {
  els.loginError.classList.add("hidden");
  const token = normalizePastedToken(rawToken);
  if (!token) {
    els.loginError.textContent = "Please paste a valid token from the puffer_tel_server terminal.";
    els.loginError.classList.remove("hidden");
    return;
  }
  try {
    const res = await fetch("/auth/login", {
      method: "POST",
      credentials: "same-origin",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ token }),
    });
    if (!res.ok) {
      els.loginError.textContent = res.status === 401
        ? "Invalid access token. Copy read_token or admin_token from the puffer_tel_server terminal — tokens stay valid until you restart the server."
        : `Login failed (HTTP ${res.status}).`;
      els.loginError.classList.remove("hidden");
      return;
    }
    let loginData = {};
    try {
      loginData = await res.json();
    } catch {
      // Fall back to /api/me role
    }
    setStoredToken(token);
    if (loginData.role) setRole(loginData.role);
    const ok = await checkMe(true);
    if (!ok) {
      setStoredToken("");
      if (els.loginError.classList.contains("hidden")) {
        els.loginError.textContent = "Server accepted login but rejected /api/me (401). Try refreshing or restarting puffer_tel_server.";
        els.loginError.classList.remove("hidden");
      }
      return;
    }
    els.loginTokenInput.value = "";
    hideLoginModal();
    await fetchRuns();
    startLivePoll();
  } catch {
    els.loginError.textContent = "Network error during login.";
    els.loginError.classList.remove("hidden");
  }
}

async function logout() {
  try {
    await fetch("/auth/logout", { method: "POST", credentials: "same-origin" });
  } catch {
    // Ignore network error on logout
  }
  setStoredToken("");
  state.role = null;
  state.runs = [];
  state.runsByHash.clear();
  state.selectedHashes.clear();
  state.inspectedHash = "";
  state.cachedPFS1 = null;
  buildVirtualItems();
  showLoginModal();
}

// ---- API: Runs ----
async function fetchRuns() {
  try {
    const res = await apiFetch("/api/runs");
    if (res.status === 401) {
      showLoginModal();
      return;
    }
    if (!res.ok) return;
    const data = await res.json();
    const runs = Array.isArray(data) ? data : (data.runs || []);

    // Sort: running first, then newest start_unix_ns.
    runs.sort((a, b) => {
      const ar = a.status === "running" ? 0 : 1;
      const br = b.status === "running" ? 0 : 1;
      if (ar !== br) return ar - br;
      return Number(b.start_unix_ns || 0) - Number(a.start_unix_ns || 0);
    });

    state.runs = runs;
    state.runsByHash.clear();
    let activeCount = 0;
    let totalDrops = 0;
    const envs = new Set();

    for (const r of runs) {
      state.runsByHash.set(r.run_hash, r);
      if (r.status === "running") activeCount++;
      totalDrops += Number(r.drops || 0);
      if (r.env) envs.add(r.env);
    }

    els.statTotal.textContent = String(runs.length);
    els.statActive.textContent = String(activeCount);
    els.statDrops.textContent = String(totalDrops);
    els.statDrops.className = totalDrops > 0 ? "stat-val tabular warn" : "stat-val tabular";

    // Prune stale selections if runs disappeared.
    for (const h of Array.from(state.selectedHashes)) {
      if (!state.runsByHash.has(h)) state.selectedHashes.delete(h);
    }

    // Auto-select initial runs on first load (up to 16) so something plots immediately.
    if (state.selectedHashes.size === 0 && runs.length > 0 && !state.inspectedHash) {
      const auto = runs.slice(0, Math.min(16, runs.length));
      for (const r of auto) state.selectedHashes.add(r.run_hash);
      state.inspectedHash = runs[0].run_hash;
    }

    updateEnvFilterOptions(envs);
    updateRunDropdowns();
    els.statSelected.textContent = String(state.selectedHashes.size);
    buildVirtualItems();
    refreshMetricOptions();
    renderConfigDiff();
    updateInspectedLabel();

    if (state.inspectedHash && state.runsByHash.has(state.inspectedHash)) {
      const ir = state.runsByHash.get(state.inspectedHash);
      els.tabCkptCount.textContent = String(ir.num_checkpoints || 0);
    }

    if (state.metric && state.selectedHashes.size > 0) {
      await fetchSeries();
    } else {
      redrawFromCache();
    }
  } catch (err) {
    console.warn("fetchRuns failed:", err);
  }
}

function updateEnvFilterOptions(envs) {
  const prev = els.envFilter.value;
  const sorted = Array.from(envs).sort();
  let html = `<option value="">All envs</option>`;
  for (const e of sorted) {
    html += `<option value="${escapeHtml(e)}">${escapeHtml(e)}</option>`;
  }
  els.envFilter.innerHTML = html;
  els.envFilter.value = envs.has(prev) ? prev : "";
}

function updateRunDropdowns() {
  const prevCkpt = els.ckptRunSelect.value || state.inspectedHash;
  const prevEval = els.evalRunSelect.value || state.inspectedHash;

  const opts = state.runs.map((r) => {
    const label = `${r.run_id || r.run_hash.slice(0, 12)} (${r.env || "—"})${r.has_eval ? " [eval]" : ""}`;
    return `<option value="${escapeHtml(r.run_hash)}">${escapeHtml(label)}</option>`;
  }).join("");

  els.ckptRunSelect.innerHTML = opts || `<option value="">No runs</option>`;
  els.evalRunSelect.innerHTML = opts || `<option value="">No runs</option>`;

  if (prevCkpt && state.runsByHash.has(prevCkpt)) {
    els.ckptRunSelect.value = prevCkpt;
  } else if (state.runs.length > 0) {
    els.ckptRunSelect.value = state.runs[0].run_hash;
  }

  if (prevEval && state.runsByHash.has(prevEval)) {
    els.evalRunSelect.value = prevEval;
  } else {
    const evalRun = state.runs.find((r) => r.has_eval) || state.runs[0];
    if (evalRun) els.evalRunSelect.value = evalRun.run_hash;
  }

  evalPlayer.setRun(els.evalRunSelect.value);
}

function updateInspectedLabel() {
  const r = state.runsByHash.get(state.inspectedHash);
  if (!r) {
    els.inspectedLabel.textContent = "No run inspected";
    return;
  }
  els.inspectedLabel.textContent = `${r.run_id} · ${r.env} · ${r.host} · ${formatCompact(r.latest_steps)} steps · ${formatDuration(r.latest_uptime)}`;
}

function inspectRun(hash) {
  state.inspectedHash = hash;
  updateInspectedLabel();
  renderVirtualList();

  els.ckptRunSelect.value = hash;
  els.evalRunSelect.value = hash;
  evalPlayer.setRun(hash);

  const r = state.runsByHash.get(hash);
  els.tabCkptCount.textContent = String(r?.num_checkpoints || 0);

  if (state.activeTab === "checkpoints") fetchCheckpoints(hash);
  if (state.activeTab === "eval") evalPlayer.pullOnce();
  if (state.activeTab === "config") renderConfigDiff();
}

function onSelectionChanged() {
  els.statSelected.textContent = String(state.selectedHashes.size);
  refreshMetricOptions();
  renderConfigDiff();
  renderVirtualList();
  fetchSeries();
}

// ---- Metric Picker ----
function collectAvailableMetrics() {
  const set = new Set();
  const source =
    state.selectedHashes.size > 0
      ? Array.from(state.selectedHashes).map((h) => state.runsByHash.get(h)).filter(Boolean)
      : state.runs;

  for (const r of source) {
    if (Array.isArray(r.metrics)) {
      for (const m of r.metrics) set.add(m);
    }
  }
  return Array.from(set).sort();
}

function refreshMetricOptions() {
  const metrics = collectAvailableMetrics();
  if (!state.metric && metrics.length > 0) {
    state.metric =
      metrics.find((m) => m === "env/score") ||
      metrics.find((m) => m.startsWith("env/")) ||
      metrics[0];
    els.metricInput.value = state.metric;
  }
  renderMetricDropdown(els.metricInput.dataset.filtering === "1" ? els.metricInput.value : "");
}

function renderMetricDropdown(filterText) {
  const metrics = collectAvailableMetrics();
  const q = (filterText || "").trim().toLowerCase();
  const filtered = q ? metrics.filter((m) => m.toLowerCase().includes(q)) : metrics;

  const groups = new Map();
  for (const m of filtered) {
    const g = metricGroupName(m);
    if (!groups.has(g)) groups.set(g, []);
    groups.get(g).push(m);
  }

  const order = ["env", "loss", "perf", "rnd", "pool", "scalars"];
  const keys = Array.from(groups.keys()).sort((a, b) => {
    const ia = order.indexOf(a);
    const ib = order.indexOf(b);
    if (ia >= 0 && ib >= 0) return ia - ib;
    if (ia >= 0) return -1;
    if (ib >= 0) return 1;
    return a.localeCompare(b);
  });

  if (keys.length === 0) {
    els.metricDropdown.innerHTML = `<div class="metric-group-header">No matching metrics</div>`;
    return;
  }

  let html = "";
  for (const g of keys) {
    html += `<div class="metric-group-header">${escapeHtml(g)}</div>`;
    for (const m of groups.get(g)) {
      const cls = m === state.metric ? "metric-option active" : "metric-option";
      html += `<div class="${cls}" role="option" data-metric="${escapeHtml(m)}">${escapeHtml(m)}</div>`;
    }
  }
  els.metricDropdown.innerHTML = html;
}

function selectMetric(key) {
  state.metric = key;
  els.metricInput.value = key;
  els.metricInput.dataset.filtering = "0";
  els.metricDropdown.classList.add("hidden");
  els.metricInput.setAttribute("aria-expanded", "false");
  fetchSeries();
}

// ---- API: Series (PFS1 Binary) ----
async function fetchSeries() {
  const hashes = Array.from(state.selectedHashes);
  if (hashes.length === 0 || !state.metric) {
    state.cachedPFS1 = null;
    redrawFromCache();
    return;
  }

  const reqSeq = ++state.seriesReqSeq;
  const params = new URLSearchParams({
    runs: hashes.join(","),
    metric: state.metric,
    x: state.xMode,
    buckets: String(DEFAULT_BUCKETS),
  });
  if (state.zoomRange) {
    params.set("x_min", String(state.zoomRange.xMin));
    params.set("x_max", String(state.zoomRange.xMax));
  }

  const t0 = performance.now();
  try {
    const res = await apiFetch(`/api/series?${params.toString()}`);
    if (res.status === 401) {
      showLoginModal();
      return;
    }
    if (!res.ok) {
      els.chartPerf.textContent = `HTTP ${res.status}`;
      return;
    }
    const buf = await res.arrayBuffer();
    if (reqSeq !== state.seriesReqSeq) return; // stale response

    const parsed = decodePFS1(buf);
    state.lastFetchMs = performance.now() - t0;
    state.cachedPFS1 = parsed;
    redrawFromCache();
  } catch (err) {
    console.warn("fetchSeries failed:", err);
    if (reqSeq === state.seriesReqSeq) {
      els.chartPerf.textContent = "decode err";
    }
  }
}

function redrawFromCache() {
  const t0 = performance.now();
  const parsed = state.cachedPFS1;

  if (!parsed || parsed.runs.length === 0) {
    chart.setData({ series: [], band: null, bandMode: state.bandMode, xMode: state.xMode, zoomRange: state.zoomRange });
    els.chartLegend.innerHTML = "";
    els.chartPerf.textContent = "—";
    return;
  }

  // Build normalized lookup so hex case/padding matches reliably.
  const normRuns = new Map();
  for (const r of state.runs) {
    normRuns.set(normalizeRunHash(r.run_hash), r);
  }

  const series = [];
  for (const pr of parsed.runs) {
    if (pr.count === 0) continue;
    const meta = normRuns.get(pr.runHash);
    const runHash = meta ? meta.run_hash : pr.runHash;
    const runId = meta ? meta.run_id : pr.runHash.slice(0, 12);
    const smoothed = applyEMA(pr.mean, state.emaAlpha);
    series.push({
      runHash,
      runId,
      color: colorForRun(runHash),
      x: pr.x,
      min: pr.min,
      max: pr.max,
      mean: pr.mean,
      smoothed,
    });
  }

  let band = null;
  if (state.bandMode !== "off" && series.length >= 2) {
    band = computeSweepBand(
      series.map((s) => ({ x: s.x, y: s.smoothed })),
      256
    );
  }

  chart.setData({
    series,
    band,
    bandMode: state.bandMode,
    xMode: state.xMode,
    zoomRange: state.zoomRange,
  });

  const drawMs = performance.now() - t0;
  const totalPts = parsed.runs.reduce((acc, r) => acc + r.count, 0);
  els.chartPerf.textContent = `${series.length}r · ${totalPts}pt · net ${state.lastFetchMs.toFixed(0)}ms · cpu ${drawMs.toFixed(1)}ms`;

  // Compact footer legend
  const maxLegend = 8;
  let legendHtml = "";
  if (band && state.bandMode !== "off" && series.length >= 2) {
    legendHtml += `<span class="legend-item"><span class="legend-line" style="background:#38bdf8"></span>${state.bandMode === "iqr" ? "median ± IQR" : "mean [min,max]"} (${series.length} runs)</span>`;
  }
  for (const s of series.slice(0, maxLegend)) {
    legendHtml += `<span class="legend-item"><span class="legend-line" style="background:${s.color}"></span>${escapeHtml(s.runId)}</span>`;
  }
  if (series.length > maxLegend) {
    legendHtml += `<span class="legend-item muted">+${series.length - maxLegend} more</span>`;
  }
  els.chartLegend.innerHTML = legendHtml;

  els.chartRangeInfo.textContent = state.zoomRange
    ? `Zoom [${formatCompact(state.zoomRange.xMin)}, ${formatCompact(state.zoomRange.xMax)}] · dblclick to reset`
    : "Drag to zoom · Double-click to reset";
}

// ---- API: Checkpoints ----
async function fetchCheckpoints(runHash) {
  if (!runHash) {
    state.checkpoints = [];
    renderCheckpoints();
    return;
  }
  try {
    const res = await apiFetch(`/api/checkpoints?run=${encodeURIComponent(runHash)}`);
    if (res.status === 401) {
      showLoginModal();
      return;
    }
    if (!res.ok) {
      state.checkpoints = [];
      renderCheckpoints();
      return;
    }
    const data = await res.json();
    state.checkpoints = Array.isArray(data) ? data : (data.checkpoints || []);
    els.tabCkptCount.textContent = String(state.checkpoints.length);
    renderCheckpoints();
  } catch (err) {
    console.warn("fetchCheckpoints failed:", err);
  }
}

function renderCheckpoints() {
  const ckpts = state.checkpoints;
  els.ckptSummary.textContent = `${ckpts.length} checkpoint${ckpts.length === 1 ? "" : "s"}`;
  els.ckptEmpty.classList.toggle("hidden", ckpts.length > 0);
  if (ckpts.length === 0) {
    els.ckptTbody.innerHTML = "";
    return;
  }

  let html = "";
  for (const c of ckpts) {
    const tag = String(c.tag || "periodic").toLowerCase();
    const tagCls = ["best", "final", "periodic", "initial"].includes(tag) ? `tag-${tag}` : "";
    const dlUrl = c.download_url || `/api/checkpoints/download?run=${encodeURIComponent(els.ckptRunSelect.value)}&id=${encodeURIComponent(c.id)}`;
    html += `<tr>
      <td class="tabular">${escapeHtml(c.id)}</td>
      <td><span class="tag-badge ${tagCls}">${escapeHtml(tag)}</span></td>
      <td class="num">${escapeHtml(formatCompact(Number(c.agent_steps)))}</td>
      <td class="num">${escapeHtml(c.epoch ?? "—")}</td>
      <td class="num">${escapeHtml(formatBytes(Number(c.file_bytes)))}</td>
      <td>${escapeHtml(formatUtcFromNs(c.mtime_ns))}</td>
      <td class="path-cell" title="${escapeHtml(c.path || "")}">${escapeHtml(c.path || "—")}</td>
      <td class="num"><a class="btn btn-xs btn-ghost ckpt-dl-link" href="${escapeHtml(dlUrl)}" data-dl-url="${escapeHtml(dlUrl)}" data-filename="${escapeHtml((c.path || "checkpoint.bin").split("/").pop())}" download>Download</a></td>
    </tr>`;
  }
  els.ckptTbody.innerHTML = html;
}

// ---- Config Diff / Inspector ----
function renderConfigDiff() {
  let runs = Array.from(state.selectedHashes)
    .map((h) => state.runsByHash.get(h))
    .filter(Boolean);

  if (runs.length === 0 && state.inspectedHash && state.runsByHash.has(state.inspectedHash)) {
    runs = [state.runsByHash.get(state.inspectedHash)];
  }

  // Cap wide diff table to 10 columns for readability.
  const shownRuns = runs.slice(0, 10);
  if (shownRuns.length === 0) {
    els.cfgThead.innerHTML = "";
    els.cfgTbody.innerHTML = "";
    els.cfgSummary.textContent = "0 keys";
    els.cfgEmpty.classList.remove("hidden");
    return;
  }

  const keySet = new Set();
  for (const r of shownRuns) {
    if (r.cfg && typeof r.cfg === "object") {
      for (const k of Object.keys(r.cfg)) keySet.add(k);
    }
  }

  const q = els.cfgSearch.value.trim().toLowerCase();
  const diffOnly = els.cfgDiffOnly.checked;
  const allKeys = Array.from(keySet).sort();

  let theadHtml = `<tr><th>Key</th>`;
  for (const r of shownRuns) {
    theadHtml += `<th title="${escapeHtml(r.run_hash)}">${escapeHtml(r.run_id || r.run_hash.slice(0, 10))}</th>`;
  }
  theadHtml += `</tr>`;
  els.cfgThead.innerHTML = theadHtml;

  let tbodyHtml = "";
  let diffCount = 0;
  let shownCount = 0;

  for (const k of allKeys) {
    if (q && !k.toLowerCase().includes(q)) continue;
    const vals = shownRuns.map((r) =>
      r.cfg && Object.prototype.hasOwnProperty.call(r.cfg, k) ? String(r.cfg[k]) : "—"
    );
    const uniq = new Set(vals);
    const isDiff = shownRuns.length > 1 && uniq.size > 1;
    if (isDiff) diffCount++;
    if (diffOnly && !isDiff) continue;
    shownCount++;

    tbodyHtml += `<tr class="${isDiff ? "cfg-diff-row" : ""}"><td>${escapeHtml(k)}</td>`;
    for (const v of vals) {
      tbodyHtml += `<td>${escapeHtml(v)}</td>`;
    }
    tbodyHtml += `</tr>`;
  }

  els.cfgTbody.innerHTML = tbodyHtml;
  els.cfgEmpty.classList.toggle("hidden", shownCount > 0);
  const extra = runs.length > shownRuns.length ? ` (showing ${shownRuns.length}/${runs.length} runs)` : "";
  els.cfgSummary.textContent = `${shownCount} keys · ${diffCount} diff${extra}`;
}

// ---- Admin Eval Launch ----
async function launchEval(e) {
  e.preventDefault();
  const runHash = els.evalRunSelect.value;
  const bin = els.evalBinInput.value.trim();
  const ckptId = parseInt(els.evalCkptInput.value, 10) || 0;
  const extraRaw = els.evalArgsInput.value.trim();
  const extraArgs = extraRaw ? extraRaw.split(/\s+/) : [];

  els.evalLaunchMsg.textContent = "Launching...";
  els.evalLaunchMsg.className = "form-msg mono";

  try {
    const res = await apiFetch("/api/eval/start", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ run: runHash, bin, ckpt_id: ckptId, extra_args: extraArgs }),
    });
    const text = await res.text();
    if (!res.ok) {
      els.evalLaunchMsg.textContent = `Error ${res.status}: ${text}`;
      els.evalLaunchMsg.className = "form-msg mono err";
      return;
    }
    els.evalLaunchMsg.textContent = `Started: ${text || "OK"}`;
    els.evalLaunchMsg.className = "form-msg mono ok";
    evalPlayer.start();
    syncEvalPollButton();
  } catch {
    els.evalLaunchMsg.textContent = "Network error starting eval.";
    els.evalLaunchMsg.className = "form-msg mono err";
  }
}

function syncEvalPollButton() {
  els.btnEvalPoll.classList.toggle("active", evalPlayer.polling);
  els.evalPollLabel.textContent = evalPlayer.polling ? "Polling" : "Start Polling";
}

// ---- Live Polling ----
function startLivePoll() {
  stopLivePoll();
  if (!state.livePoll || !state.role) return;
  state.pollTimer = setInterval(() => {
    if (document.hidden || !state.role) return;
    fetchRuns();
    if (state.activeTab === "checkpoints" && els.ckptRunSelect.value) {
      fetchCheckpoints(els.ckptRunSelect.value);
    }
  }, 2000);
}

function stopLivePoll() {
  if (state.pollTimer) {
    clearInterval(state.pollTimer);
    state.pollTimer = null;
  }
}

// ---- Tabs ----
function switchTab(tabName) {
  state.activeTab = tabName;
  document.querySelectorAll(".tab").forEach((btn) => {
    const active = btn.dataset.tab === tabName;
    btn.classList.toggle("active", active);
    btn.setAttribute("aria-selected", active ? "true" : "false");
  });
  document.querySelectorAll(".panel").forEach((p) => {
    p.classList.toggle("active", p.id === `panel-${tabName}`);
  });

  if (tabName === "charts") {
    chart.resize();
    chart.render();
  } else if (tabName === "checkpoints") {
    fetchCheckpoints(els.ckptRunSelect.value);
  } else if (tabName === "eval") {
    evalPlayer.setRun(els.evalRunSelect.value);
    evalPlayer.pullOnce();
  } else if (tabName === "config") {
    renderConfigDiff();
  }
}

// ---- Event Wiring ----
function bindUI() {
  els.listViewport.addEventListener("scroll", scheduleVirtualRender, { passive: true });
  window.addEventListener("resize", () => {
    scheduleVirtualRender();
    if (state.activeTab === "charts") {
      chart.resize();
      chart.render();
    }
  });

  els.runSearch.addEventListener("input", () => {
    state.searchQuery = els.runSearch.value;
    buildVirtualItems();
  });

  els.envFilter.addEventListener("change", () => {
    state.envFilter = els.envFilter.value;
    buildVirtualItems();
  });

  els.btnGroupSweep.addEventListener("click", () => {
    state.groupBySweep = !state.groupBySweep;
    els.btnGroupSweep.classList.toggle("active", state.groupBySweep);
    buildVirtualItems();
  });

  els.statusChips.addEventListener("click", (e) => {
    const chip = e.target.closest(".chip");
    if (!chip) return;
    state.statusFilter = chip.dataset.status;
    els.statusChips.querySelectorAll(".chip").forEach((c) => {
      c.classList.toggle("active", c === chip);
    });
    buildVirtualItems();
  });

  els.btnSelectAll.addEventListener("click", () => {
    for (const r of state.filteredRuns) state.selectedHashes.add(r.run_hash);
    onSelectionChanged();
  });

  els.btnSelectNone.addEventListener("click", () => {
    state.selectedHashes.clear();
    onSelectionChanged();
  });

  els.btnSelectRunning.addEventListener("click", () => {
    state.selectedHashes.clear();
    for (const r of state.runs) {
      if (r.status === "running") state.selectedHashes.add(r.run_hash);
    }
    onSelectionChanged();
  });

  // Topbar
  els.btnLivePoll.addEventListener("click", () => {
    state.livePoll = !state.livePoll;
    els.btnLivePoll.classList.toggle("active", state.livePoll);
    els.livePollLabel.textContent = state.livePoll ? "Live 2s" : "Paused";
    if (state.livePoll) startLivePoll();
    else stopLivePoll();
  });

  els.btnRefresh.addEventListener("click", () => {
    fetchRuns();
    if (state.activeTab === "checkpoints") fetchCheckpoints(els.ckptRunSelect.value);
    if (state.activeTab === "eval") evalPlayer.pullOnce();
  });

  els.btnLogout.addEventListener("click", logout);

  // Tabs
  document.querySelector(".tabbar").addEventListener("click", (e) => {
    const btn = e.target.closest(".tab");
    if (!btn) return;
    switchTab(btn.dataset.tab);
  });

  // Metric Picker
  const openMetricDropdown = () => {
    renderMetricDropdown(els.metricInput.dataset.filtering === "1" ? els.metricInput.value : "");
    els.metricDropdown.classList.remove("hidden");
    els.metricInput.setAttribute("aria-expanded", "true");
  };

  els.metricInput.addEventListener("focus", () => {
    els.metricInput.select();
    openMetricDropdown();
  });

  els.metricInput.addEventListener("input", () => {
    els.metricInput.dataset.filtering = "1";
    openMetricDropdown();
  });

  els.metricInput.addEventListener("keydown", (e) => {
    if (e.key === "Escape") {
      els.metricDropdown.classList.add("hidden");
      els.metricInput.value = state.metric;
      els.metricInput.dataset.filtering = "0";
      els.metricInput.blur();
    } else if (e.key === "Enter") {
      const first = els.metricDropdown.querySelector(".metric-option");
      if (first) selectMetric(first.dataset.metric);
    }
  });

  els.metricToggle.addEventListener("click", () => {
    if (els.metricDropdown.classList.contains("hidden")) {
      els.metricInput.dataset.filtering = "0";
      openMetricDropdown();
      els.metricInput.focus();
    } else {
      els.metricDropdown.classList.add("hidden");
    }
  });

  els.metricDropdown.addEventListener("click", (e) => {
    const opt = e.target.closest(".metric-option");
    if (!opt) return;
    selectMetric(opt.dataset.metric);
  });

  document.addEventListener("click", (e) => {
    if (!e.target.closest("#metric-picker")) {
      els.metricDropdown.classList.add("hidden");
      els.metricInput.setAttribute("aria-expanded", "false");
      if (els.metricInput.dataset.filtering === "1") {
        els.metricInput.value = state.metric;
        els.metricInput.dataset.filtering = "0";
      }
    }
  });

  // Chart controls
  els.xaxisToggle.addEventListener("click", (e) => {
    const btn = e.target.closest(".seg");
    if (!btn) return;
    state.xMode = btn.dataset.x;
    state.zoomRange = null;
    els.btnResetZoom.classList.add("hidden");
    els.xaxisToggle.querySelectorAll(".seg").forEach((b) => b.classList.toggle("active", b === btn));
    fetchSeries();
  });

  els.emaSlider.addEventListener("input", () => {
    state.emaAlpha = parseFloat(els.emaSlider.value) || 0;
    els.emaVal.textContent = state.emaAlpha.toFixed(2);
    redrawFromCache();
  });

  els.bandToggle.addEventListener("click", (e) => {
    const btn = e.target.closest(".seg");
    if (!btn) return;
    state.bandMode = btn.dataset.band;
    els.bandToggle.querySelectorAll(".seg").forEach((b) => b.classList.toggle("active", b === btn));
    redrawFromCache();
  });

  els.btnResetZoom.addEventListener("click", () => {
    state.zoomRange = null;
    els.btnResetZoom.classList.add("hidden");
    fetchSeries();
  });

  // Eval controls
  els.evalRunSelect.addEventListener("change", () => {
    evalPlayer.setRun(els.evalRunSelect.value);
    evalPlayer.pullOnce();
  });

  els.evalRateToggle.addEventListener("click", (e) => {
    const btn = e.target.closest(".seg");
    if (!btn) return;
    els.evalRateToggle.querySelectorAll(".seg").forEach((b) => b.classList.toggle("active", b === btn));
    evalPlayer.setPollMs(parseInt(btn.dataset.ms, 10) || 500);
  });

  els.btnEvalPoll.addEventListener("click", () => {
    if (evalPlayer.polling) evalPlayer.stop();
    else evalPlayer.start();
    syncEvalPollButton();
  });

  els.btnEvalOnce.addEventListener("click", () => {
    evalPlayer.pullOnce();
  });

  els.evalLaunchForm.addEventListener("submit", launchEval);

  // Checkpoints controls
  els.ckptRunSelect.addEventListener("change", () => {
    fetchCheckpoints(els.ckptRunSelect.value);
  });

  els.btnCkptRefresh.addEventListener("click", () => {
    fetchCheckpoints(els.ckptRunSelect.value);
  });

  els.ckptTbody.addEventListener("click", async (e) => {
    const link = e.target.closest(".ckpt-dl-link");
    if (!link) return;
    if (!getStoredToken()) return; // Let native cookie link handle it
    e.preventDefault();
    const url = link.dataset.dlUrl;
    const filename = link.dataset.filename || "checkpoint.bin";
    try {
      const res = await apiFetch(url);
      if (res.status === 401) {
        showLoginModal("Session expired — please sign in again.");
        return;
      }
      if (!res.ok) {
        els.ckptSummary.textContent = `Download failed (HTTP ${res.status})`;
        return;
      }
      const blob = await res.blob();
      const objUrl = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = objUrl;
      a.download = filename;
      document.body.appendChild(a);
      a.click();
      a.remove();
      setTimeout(() => URL.revokeObjectURL(objUrl), 1000);
    } catch {
      els.ckptSummary.textContent = "Network error downloading checkpoint.";
    }
  });

  // Config Diff controls
  els.cfgDiffOnly.addEventListener("change", renderConfigDiff);
  els.cfgSearch.addEventListener("input", renderConfigDiff);

  // Login form
  els.loginForm.addEventListener("submit", (e) => {
    e.preventDefault();
    const tok = els.loginTokenInput.value.trim();
    if (tok) submitLogin(tok);
  });
}

// ---- Boot ----
async function boot() {
  bindUI();
  const authed = await handleInitialAuth();
  if (authed) {
    await fetchRuns();
    startLivePoll();
  }
}

boot();
