#![cfg_attr(
    all(not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]

mod cache;
mod chrome;
mod eval;
mod hub;
mod ocean;
mod overview;
mod plots;
mod prefs;
mod runs;
mod sweeps;
mod tables;
mod theme;
mod viewspec;
mod wall;

use hub::*;
use rune::{Align, Cycle, DotCycle, DotCycleDot, text_input};
use rune::{
    App, AppHandle, AppSpec, Color, Cx, El, ScrollSpec, SecretInput, Shape, TextEdit, canvas, col,
    el, secret_input, text, tok::TextStyle,
};
use serde_json::Value;
use std::collections::BTreeSet;
use theme::*;

const BG: u32 = 0x0b0e14;
const PANEL: u32 = 0x0f131b;
const RAISED: u32 = 0x151b26;
const EDGE: u32 = 0x1e222c;
const WHITE: u32 = 0xeef2f8;
const MUTED: u32 = 0x909cb0;
const MINT: u32 = 0x6ee7b7;
const GOLD: u32 = 0xe5c07b;
const ICE: u32 = 0x7dd3fc;
const PALETTE: [u32; 8] = [
    ICE, MINT, GOLD, 0xa5b4fc, 0x8999ae, 0xd99aab, 0xa6c8a1, 0xceb2df,
];
const TABS: [&str; 5] = [
    "Overview",
    "Inspect",
    "Constellation",
    "Live Eval",
    "Checkpoints & Config",
];
const FILTERS: [&str; 4] = ["env", "box", "status", "sweep"];
fn c(v: u32) -> Color {
    Color::srgb(v)
}
fn rect(w: f32, h: f32, bg: u32, r: f32) -> El {
    el().size(w, h).fill(c(bg)).radius(r)
}
fn rule(w: f32, h: f32) -> El {
    el().size(w, h).fill(c(0xffffff).alpha(0.06))
}
fn right(t: impl ToString, n: f32, color: u32, w: f32) -> El {
    mono(t, n, color).w(w).align(Align::End).truncate_fade()
}
fn label(t: impl ToString, n: f32, color: u32) -> El {
    text(t.to_string())
        .font(TextStyle::new(n, 500.))
        .color(c(color))
        .single_line()
}
fn mono(t: impl ToString, n: f32, color: u32) -> El {
    label(t, n, color).font(TextStyle::new(n, 500.).mono())
}
fn title(t: &str) -> El {
    label(t, 22., WHITE).font(TextStyle::new(22., 600.))
}
fn short(t: &str, n: usize) -> String {
    if t.chars().count() > n {
        format!("{}…", t.chars().take(n - 1).collect::<String>())
    } else {
        t.into()
    }
}
fn scroll(key: &str, w: f32, h: f32) -> El {
    col().key(key.to_string()).size(w, h).scroll(ScrollSpec {
        stick_bottom: false,
    })
}
fn num(v: f32) -> String {
    let a = v.abs();
    if a >= 1e9 {
        format!("{:.1}B", v / 1e9)
    } else if a >= 1e6 {
        format!("{:.1}M", v / 1e6)
    } else if a >= 10000. {
        format!("{:.1}k", v / 1000.)
    } else if a >= 1000. && a.round() < 10000. {
        let digits = a.round() as u32;
        format!(
            "{}{},{:03}",
            if v < 0. { "-" } else { "" },
            digits / 1000,
            digits % 1000
        )
    } else if a >= 100. || v.fract() == 0. {
        format!("{v:.0}")
    } else if a < 0.001 {
        format!("{v:.1e}")
    } else if a < 0.1 {
        format!("{v:.3}")
    } else {
        format!("{v:.2}")
    }
}
fn group(r: &Value) -> String {
    sweeps::group_key(r)
}
fn attr(r: &Value, k: &str) -> String {
    if k == "sweep" {
        group(r)
    } else {
        field(r, k).to_owned()
    }
}
#[derive(Clone, Default)]
struct Selection {
    search: String,
    filters: [String; 4],
    excluded: BTreeSet<String>,
    hidden: BTreeSet<String>,
    hide_smoke: bool,
}
impl Selection {
    fn visible(&self, r: &Value) -> bool {
        let smoke = self.hide_smoke
            && r["status"] != "running"
            && r["latest_steps"].as_u64().unwrap_or(0) < 1_000_000;
        !smoke
            && !self.hidden.contains(id(r))
            && FILTERS
                .iter()
                .zip(&self.filters)
                .all(|(k, v)| v.is_empty() || attr(r, k) == *v)
            && (self.search.is_empty()
                || ["run_id", "run_hash", "env", "host", "box", "sweep"]
                    .iter()
                    .any(|k| attr(r, k).to_lowercase().contains(&self.search)))
    }
}

#[derive(Clone, Debug)]
enum ContextTarget {
    Run(String),
    Sweep(String),
    Metric(String),
}
#[derive(Clone, Debug)]
struct ContextMenu {
    x: f32,
    y: f32,
    target: ContextTarget,
}

const LIVE_DOTS: &[DotCycleDot] = &[
    DotCycleDot {
        x: 4.5,
        y: 0.5,
        size: 3.0,
        radius: 1.5,
        still: 0.95,
        cycle: Some(Cycle {
            period: 1.1,
            phase: 0.0,
            stops: &[(0.0, 1.0), (0.5, 0.2), (1.0, 1.0)],
            still: 0.95,
            fps: 20.0,
        }),
    },
    DotCycleDot {
        x: 8.5,
        y: 4.5,
        size: 3.0,
        radius: 1.5,
        still: 0.7,
        cycle: Some(Cycle {
            period: 1.1,
            phase: 0.25,
            stops: &[(0.0, 1.0), (0.5, 0.2), (1.0, 1.0)],
            still: 0.7,
            fps: 20.0,
        }),
    },
    DotCycleDot {
        x: 4.5,
        y: 8.5,
        size: 3.0,
        radius: 1.5,
        still: 0.45,
        cycle: Some(Cycle {
            period: 1.1,
            phase: 0.5,
            stops: &[(0.0, 1.0), (0.5, 0.2), (1.0, 1.0)],
            still: 0.45,
            fps: 20.0,
        }),
    },
    DotCycleDot {
        x: 0.5,
        y: 4.5,
        size: 3.0,
        radius: 1.5,
        still: 0.3,
        cycle: Some(Cycle {
            period: 1.1,
            phase: 0.75,
            stops: &[(0.0, 1.0), (0.5, 0.2), (1.0, 1.0)],
            still: 0.3,
            fps: 20.0,
        }),
    },
];

fn live_spinner(size: f32) -> El {
    el().size(size, size).dot_cycle(DotCycle {
        view: 12.0,
        color: c(MINT),
        fps: 20.0,
        dots: LIVE_DOTS,
        essential: true,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct NavSpot {
    tab: usize,
    focus: String,
    focused_sweep: Option<String>,
}

struct State {
    handle: AppHandle<State>,
    host: String,
    token: SecretInput,
    auth: bool,
    live: bool,
    busy: bool,
    pending_refresh: bool,
    error: String,
    data: Data,
    seen_progress: std::collections::BTreeMap<String, (u64, u64, f64)>,
    loaded_walls: BTreeSet<(String, String)>,
    wall_loading: Option<String>,
    view_cache: std::collections::BTreeMap<(String, String, String), Value>,
    expanded_sweeps: BTreeSet<String>,
    focused_sweep: Option<String>,
    sweep_sort: usize,
    baseline: Option<String>,
    curves_grid: bool,
    sync_hover_x: Option<f32>,
    dag_env: String,
    dag_zoom: f32,
    dag_pan: [f32; 2],
    dag_drag_start: Option<[f32; 2]>,
    cfg_search: TextEdit,
    cfg_diffs_only: bool,
    history: Vec<NavSpot>,
    hist_idx: usize,
    colors: std::collections::BTreeMap<String, u32>,
    tab: usize,
    search: TextEdit,
    selection: Selection,
    index: cache::RunIndex,
    sidebar_scroll: f32,
    menu: Option<Menu>,
    ctx_menu: Option<ContextMenu>,
    boxes_open: bool,
    box_name: TextEdit,
    box_host: TextEdit,
    box_port: TextEdit,
    box_dir: TextEdit,
    box_key: TextEdit,
    box_msg: String,
    wall: wall::Wall,
    eval: eval::Launch,
    bands: bool,
    metric: String,
    x: String,
    axes: [String; 4],
    ema: f32,
    grouped: bool,
    same_env: bool,
    pareto: bool,
    lineage: bool,
    curve_zoom: plots::Zoom,
    star_zoom: plots::Zoom,
    curve_pan: Option<(f32, f32)>,
    star_pan: Option<(f32, f32, f32, f32)>,
    hover: Option<[f32; 2]>,
    page: usize,
    notice: String,
}
impl State {
    fn new(handle: AppHandle<State>) -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        let (host, tab) = (
            std::env::var("PUF_HUB")
                .unwrap_or("127.0.0.1:8420".into())
                .trim_start_matches("http://")
                .to_string(),
            std::env::var("PUF_TAB")
                .ok()
                .and_then(|v| v.parse::<usize>().ok())
                .unwrap_or(0)
                .min(4),
        );
        #[cfg(target_arch = "wasm32")]
        let (host, tab) = (
            web_sys::window()
                .unwrap()
                .location()
                .host()
                .unwrap_or_default(),
            0,
        );
        let saved = prefs::load();
        #[allow(unused_mut)]
        let mut s = Self {
            handle,
            host,
            tab,
            token: SecretInput::empty().single_line(),
            auth: false,
            live: true,
            busy: false,
            pending_refresh: false,
            error: String::new(),
            data: Data::default(),
            seen_progress: Default::default(),
            loaded_walls: Default::default(),
            wall_loading: None,
            view_cache: Default::default(),
            expanded_sweeps: Default::default(),
            focused_sweep: None,
            sweep_sort: 0,
            baseline: saved.baseline,
            curves_grid: saved.curves_grid.unwrap_or(false),
            sync_hover_x: None,
            dag_env: String::new(),
            dag_zoom: 1.0,
            dag_pan: [0., 0.],
            dag_drag_start: None,
            cfg_search: TextEdit::new(""),
            cfg_diffs_only: true,
            history: vec![NavSpot {
                tab,
                focus: String::new(),
                focused_sweep: None,
            }],
            hist_idx: 0,
            colors: Default::default(),
            search: TextEdit::new(""),
            selection: Selection {
                hidden: saved.hidden_runs,
                hide_smoke: saved.hide_smoke.unwrap_or(false),
                ..Default::default()
            },
            index: Default::default(),
            sidebar_scroll: 0.,
            menu: None,
            ctx_menu: None,
            boxes_open: false,
            box_name: TextEdit::new(""),
            box_host: TextEdit::new(""),
            box_port: TextEdit::new("22"),
            box_dir: TextEdit::new("/workspace/logs/puf"),
            box_key: TextEdit::new("~/.ssh/vast_ed25519"),
            box_msg: String::new(),
            wall: wall::Wall::from_prefs(saved.env_walls, saved.pinned_metrics, saved.hidden_metrics, saved.metric_order),
            eval: Default::default(),
            bands: saved.bands.unwrap_or(true),
            metric: saved.metric.unwrap_or_else(|| "env/score".into()),
            x: saved.x.unwrap_or_else(|| "steps".into()),
            axes: ["uptime", "env/score", "env", "cfg.policy.hidden_size"].map(String::from),
            ema: saved.ema.unwrap_or(0.65),
            grouped: saved.grouped.unwrap_or(false),
            same_env: saved.same_env.unwrap_or(true),
            pareto: true,
            lineage: true,
            curve_zoom: Default::default(),
            star_zoom: Default::default(),
            curve_pan: None,
            star_pan: None,
            hover: None,
            page: 0,
            notice: String::new(),
        };
        #[cfg(not(target_arch = "wasm32"))]
        if std::env::args().any(|v| matches!(v.as_str(), "--snap" | "--tree" | "--script")) {
            let data = blocking(s.query(false));
            s.accept(data);
        }
        s
    }
    fn hub(&self) -> Hub {
        Hub {
            #[cfg(not(target_arch = "wasm32"))]
            host: self.host.clone(),
            token: self.token.expose_secret(|v| v.trim().into()),
        }
    }
    fn grid_metrics(&self) -> Vec<String> {
        let env_k = focused_env(self);
        let mut out: Vec<String> = Vec::new();
        let avail: BTreeSet<&str> = self
            .data
            .runs
            .iter()
            .find(|r| id(r) == self.data.focus)
            .map(|r| metrics(r).collect())
            .unwrap_or_default();
        if let Some(ew) = self.wall.by_env.get(env_k) {
            for k in &ew.pins {
                if (avail.is_empty() || avail.contains(k.as_str())) && !out.contains(k) {
                    out.push(k.clone());
                }
            }
        }
        let defaults: &[&str] = match env_k {
            "craftax" => &[
                "env/score",
                "env/episode_return",
                "env/achievement_rate",
                "env/floor_5_troll_mines",
                "loss/entropy",
                "SPS",
            ],
            "nethack" => &[
                "env/score",
                "env/max_depth",
                "env/episode_length",
                "loss/policy",
                "loss/entropy",
                "SPS",
            ],
            _ => &[
                "env/score",
                "env/episode_return",
                "env/episode_length",
                "loss/policy",
                "loss/entropy",
                "SPS",
            ],
        };
        for &d in defaults {
            if out.len() >= 6 {
                break;
            }
            if (avail.is_empty() || avail.contains(d)) && !out.iter().any(|k| k == d) {
                out.push(d.to_owned());
            }
        }
        for k in &self.index.metrics {
            if out.len() >= 6 {
                break;
            }
            if !out.contains(k) {
                out.push(k.clone());
            }
        }
        out
    }
    fn query(&self, poll: bool) -> impl Future<Output = Result<Option<Data>>> + use<> {
        let (hub, tab, x, m, a, f) = (
            self.hub(),
            self.tab,
            self.x.clone(),
            self.metric.clone(),
            self.axes.clone(),
            self.data.focus.clone(),
        );
        let grid = if self.tab == 1 && self.curves_grid {
            self.grid_metrics()
        } else {
            Vec::new()
        };
        let selection = self.selection.clone();
        let previous =
            (poll && tab < 3 && self.error.is_empty()).then(|| self.data.snapshot.clone());
        async move { hub.load(tab, x, m, a, f, grid, selection, previous).await }
    }
    fn accept(&mut self, result: Result<Option<Data>>) -> bool {
        self.busy = false;
        match result {
            Ok(None) => {
                hub::clear_hub_starting();
                let changed = self.auth || !self.error.is_empty();
                self.auth = false;
                self.error.clear();
                return changed;
            }
            Ok(Some(mut d)) => {
                hub::clear_hub_starting();
                self.auth = false;
                self.error.clear();
                self.metric = d.metric.clone();
                // Track live step/point deltas so runs whose uptime paused for evals
                // stay "running" as long as new ticks arrive, and killed runs flip to
                // "stopped" after 90s with no new ticks.
                let now = {
                    #[cfg(not(target_arch = "wasm32"))]
                    {
                        std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .map(|t| t.as_secs_f64())
                            .unwrap_or(0.0)
                    }
                    #[cfg(target_arch = "wasm32")]
                    {
                        js_sys::Date::now() / 1000.0
                    }
                };
                for run in &mut d.runs {
                    let h = id(run).to_owned();
                    let steps = run["latest_steps"].as_u64().unwrap_or(0);
                    let pts = run["total_points"].as_u64().unwrap_or(0);
                    let ended = !matches!(run["status"].as_str(), Some("running" | "stopped") | None);
                    if !ended {
                        if let Some(&(prev_steps, prev_pts, last_t)) = self.seen_progress.get(&h) {
                            if steps > prev_steps || pts > prev_pts {
                                self.seen_progress.insert(h, (steps, pts, now));
                                run["status"] = serde_json::json!("running");
                            } else if now - last_t > 90.0 {
                                run["status"] = serde_json::json!("stopped");
                            }
                        } else {
                            self.seen_progress.insert(h, (steps, pts, now));
                        }
                    }
                }
                d.runs.sort_by(|a, b| {
                    let a_active = a["status"] == "running";
                    let b_active = b["status"] == "running";
                    b_active
                        .cmp(&a_active)
                        .then_with(|| {
                            b["start_unix_ns"]
                                .as_u64()
                                .unwrap_or(0)
                                .cmp(&a["start_unix_ns"].as_u64().unwrap_or(0))
                        })
                        .then_with(|| {
                            b["latest_steps"]
                                .as_u64()
                                .unwrap_or(0)
                                .cmp(&a["latest_steps"].as_u64().unwrap_or(0))
                        })
                        .then_with(|| id(a).cmp(id(b)))
                });
                if self.data.runs.is_empty() && !d.runs.is_empty() {
                    for (i, fallback) in [(0, "uptime"), (3, "fixed")] {
                        if !d
                            .runs
                            .iter()
                            .any(|r| self.value(r, &self.axes[i]).is_some())
                        {
                            self.axes[i] = fallback.into();
                        }
                    }
                    if !d.runs.iter().flat_map(metrics).any(|k| k == "env/score") {
                        self.axes[1] = "score".into();
                    }
                }
                for run in &d.runs {
                    let gk = group(run);
                    let g_idx = self.colors.len() % PALETTE.len();
                    self.colors.entry(gk).or_insert(PALETTE[g_idx]);
                    let r_idx = self.colors.len() % PALETTE.len();
                    self.colors
                        .entry(id(run).into())
                        .or_insert(PALETTE[r_idx]);
                }
                if self.data.focus != d.focus {
                    self.eval.reset();
                }
                if let Some(vs) = d.view_spec.clone() {
                    if let Some(fr) = d.runs.iter().find(|r| id(r) == d.focus) {
                        self.view_cache.insert(
                            (field(fr, "env").into(), field(fr, "run_id").into(), d.focus.clone()),
                            vs,
                        );
                    }
                }
                // Merge fresh series into cached series so clicking between recently-viewed
                // or active runs renders immediately with zero "No samples" flash.
                let mut merged = std::mem::take(&mut self.data.series);
                let mut merged_scores = std::mem::take(&mut self.data.scores);
                merged_scores.extend(d.scores);
                d.scores = merged_scores;
                let mut non_hero_loaded = 0usize;
                for (k, lines) in d.series {
                    if k != d.metric && lines.contains_key(&d.focus) {
                        non_hero_loaded += 1;
                    }
                    let entry = merged.entry(k).or_default();
                    for (hash, samples) in lines {
                        entry.insert(hash, samples);
                    }
                }
                if non_hero_loaded > 0 && !d.focus.is_empty() {
                    self.loaded_walls.insert((self.x.clone(), d.focus.clone()));
                    if self.wall_loading.as_deref() == Some(d.focus.as_str()) {
                        self.wall_loading = None;
                    }
                }
                d.series = merged;
                self.data = d;
                self.index = cache::RunIndex::build(self);
            }
            Err(e) => {
                self.auth = e == "HTTP 401";
                self.error = e;
            }
        }
        true
    }
    fn refresh(&mut self) {
        self.fetch(false)
    }
    fn fetch(&mut self, poll: bool) {
        // Collapse bursts of search edits into one follow-up rather than
        // letting several parallel batches compete for the same hub.
        if self.busy {
            self.pending_refresh = true;
            return;
        }
        self.busy = true;
        let (h, query) = (self.handle.clone(), self.query(poll));
        spawn(async move {
            let data = query.await;
            h.update_if(move |s, tx| {
                if std::mem::take(&mut s.pending_refresh) {
                    s.busy = false;
                    s.refresh();
                    return false;
                }
                if s.accept(data) {
                    tx.instant();
                    true
                } else {
                    false
                }
            });
        });
    }
    fn fetch_run_wall(&mut self, hash: &str) {
        let Some(r) = self.data.runs.iter().find(|r| id(r) == hash) else {
            return;
        };
        let env_name = field(r, "env").to_owned();
        let run_id = field(r, "run_id").to_owned();
        let vkey = (env_name.clone(), run_id.clone(), hash.to_owned());
        if let Some(vs) = self.view_cache.get(&vkey).cloned() {
            self.data.view_spec = Some(vs);
        }
        let need_view = !self.view_cache.contains_key(&vkey);
        let wall_key = (self.x.clone(), hash.to_owned());
        if self.loaded_walls.contains(&wall_key) && !need_view {
            self.wall_loading = None;
            return;
        }
        let hub = self.hub();
        let handle = self.handle.clone();
        let h_owned = hash.to_owned();
        let x_owned = self.x.clone();
        self.wall_loading = Some(h_owned.clone());
        spawn(async move {
            let res = hub
                .load_run_wall(h_owned.clone(), x_owned, env_name.clone(), run_id.clone(), need_view)
                .await;
            handle.update_if(move |s, tx| {
                if s.wall_loading.as_deref() == Some(h_owned.as_str()) {
                    s.wall_loading = None;
                }
                match res {
                    Ok((rh, rx, cols, vs)) => {
                        if let Some(v) = vs {
                            s.view_cache.insert((env_name, run_id, rh.clone()), v.clone());
                            if s.data.focus == rh {
                                s.data.view_spec = Some(v);
                            }
                        }
                        if rx == s.x {
                            for (k, samples) in cols {
                                let is_hero = s.tab == 0 && k == s.metric;
                                let entry = s.data.series.entry(k).or_default();
                                if !is_hero || !entry.contains_key(&rh) {
                                    entry.insert(rh.clone(), samples);
                                }
                            }
                            s.loaded_walls.insert((rx, rh));
                            s.index.plots.borrow_mut().tiles.clear();
                        }
                        tx.instant();
                        true
                    }
                    Err(e) => {
                        s.error = e;
                        tx.instant();
                        true
                    }
                }
            });
        });
    }
    fn push_history(&mut self) {
        let spot = NavSpot {
            tab: self.tab,
            focus: self.data.focus.clone(),
            focused_sweep: self.focused_sweep.clone(),
        };
        if self.history.get(self.hist_idx) == Some(&spot) {
            return;
        }
        self.history.truncate(self.hist_idx + 1);
        self.history.push(spot);
        if self.history.len() > 64 {
            self.history.remove(0);
        }
        self.hist_idx = self.history.len() - 1;
    }
    fn apply_nav_spot(&mut self, spot: NavSpot) {
        self.tab = spot.tab;
        self.focused_sweep = spot.focused_sweep;
        self.hover = None;
        self.sync_hover_x = None;
        self.menu = None;
        self.ctx_menu = None;
        if !spot.focus.is_empty() && self.data.focus != spot.focus {
            self.data.focus = spot.focus.clone();
            if self.tab == 1 {
                self.fetch_run_wall(&spot.focus);
            }
        }
        self.refresh();
    }
    fn go_back(&mut self) -> bool {
        if self.hist_idx == 0 {
            return false;
        }
        self.hist_idx -= 1;
        let spot = self.history[self.hist_idx].clone();
        self.apply_nav_spot(spot);
        true
    }
    fn go_forward(&mut self) -> bool {
        if self.hist_idx + 1 >= self.history.len() {
            return false;
        }
        self.hist_idx += 1;
        let spot = self.history[self.hist_idx].clone();
        self.apply_nav_spot(spot);
        true
    }
    fn navigate(&mut self, tab: usize, focus: Option<String>, sweep: Option<String>) {
        self.tab = tab;
        self.hover = None;
        self.sync_hover_x = None;
        self.menu = None;
        self.ctx_menu = None;
        if let Some(f) = focus {
            self.data.focus = f;
        }
        if tab != 1 {
            self.focused_sweep = None;
        } else if sweep.is_some() {
            self.focused_sweep = sweep;
        }
        self.push_history();
        self.refresh();
    }
    fn focus(&mut self, hash: &str) {
        self.focused_sweep = None;
        self.data.focus = hash.into();
        self.notice.clear();
        self.eval.reset();
        self.data.frame.clear();
        self.data.checkpoints.clear();
        self.push_history();
        if self.tab == 1 {
            self.fetch_run_wall(hash);
        } else if self.tab >= 3 {
            self.refresh();
        }
    }
    /// Standard OS single-click: select ONLY this run (clean chart) and inspect it.
    fn select_single_run(&mut self, hash: &str, go_inspect: bool) {
        self.focused_sweep = None;
        self.data.focus = hash.to_owned();
        self.selection.excluded.clear();
        for r in &self.data.runs {
            let h = id(r);
            if h != hash && self.baseline.as_deref() != Some(h) {
                self.selection.excluded.insert(h.to_owned());
            }
        }
        self.notice.clear();
        self.eval.reset();
        self.data.frame.clear();
        self.data.checkpoints.clear();
        if go_inspect && self.tab == 0 {
            self.tab = 1;
        }
        self.index = cache::RunIndex::build(self);
        self.push_history();
        if self.tab == 1 {
            self.fetch_run_wall(hash);
            self.refresh();
        } else if self.tab >= 2 {
            self.refresh();
        }
    }
    /// Ctrl+Click: toggle a run in/out of the active multi-run comparison set.
    fn toggle_compare_run(&mut self, hash: &str) {
        if !self.selection.excluded.remove(hash) {
            // Keep at least one run selected
            if self.index.selected.len() > 1 {
                self.selection.excluded.insert(hash.to_owned());
            }
        } else {
            self.data.focus = hash.to_owned();
            if self.tab == 1 {
                self.fetch_run_wall(hash);
            }
        }
        self.selection_changed();
    }
    /// Single-click a sweep: auto-expand its trials, select its trials, and open Sweep Inspector.
    fn open_sweep(&mut self, sweep_key: &str) {
        self.expanded_sweeps.insert(sweep_key.to_owned());
        self.focused_sweep = Some(sweep_key.to_owned());
        self.hover = None;
        self.sync_hover_x = None;
        self.curve_zoom = Default::default();
        if self.tab == 0 {
            self.tab = 1;
        }
        if let Some(sw) = self.index.sweep_map.get(sweep_key) {
            let trial_hashes: BTreeSet<String> = sw
                .runs
                .iter()
                .map(|&i| id(&self.data.runs[i]).to_owned())
                .collect();
            self.selection.excluded.clear();
            for r in &self.data.runs {
                let h = id(r);
                if !trial_hashes.contains(h) && self.baseline.as_deref() != Some(h) {
                    self.selection.excluded.insert(h.to_owned());
                }
            }
            if let Some(&best_i) = sw.runs.first() {
                self.data.focus = id(&self.data.runs[best_i]).to_owned();
            }
        }
        self.index = cache::RunIndex::build(self);
        self.push_history();
        self.refresh();
    }
    fn focus_sweep(&mut self, sweep_key: &str) {
        self.open_sweep(sweep_key);
    }
    fn toggle_baseline(&mut self, hash: &str) {
        if self.baseline.as_deref() == Some(hash) {
            self.baseline = None;
        } else {
            self.baseline = Some(hash.to_owned());
            self.selection.excluded.remove(hash);
        }
        self.save_prefs();
        self.selection_changed();
    }
    fn hide_sweep(&mut self, sweep_key: &str) {
        let hashes: Vec<String> = self
            .data
            .runs
            .iter()
            .filter(|r| sweeps::sweep_id(r).as_deref() == Some(sweep_key))
            .map(|r| id(r).to_owned())
            .collect();
        for h in &hashes {
            self.selection.hidden.insert(h.clone());
            self.selection.excluded.remove(h);
        }
        if self.focused_sweep.as_deref() == Some(sweep_key) {
            self.focused_sweep = None;
        }
        if hashes.iter().any(|h| *h == self.data.focus) {
            self.data.focus = self
                .data
                .runs
                .iter()
                .find(|r| self.selection.visible(r))
                .map(|r| id(r).to_owned())
                .unwrap_or_default();
        }
        prefs::save(self);
        self.selection_changed();
    }
    fn selection_changed(&mut self) {
        self.page = 0;
        self.index = cache::RunIndex::build(self);
        if self.tab <= 2 {
            self.refresh()
        }
    }
    fn value(&self, r: &Value, k: &str) -> Option<f32> {
        if let Some(key) = k.strip_prefix("cfg.") {
            let v = &r["cfg"][key];
            return v
                .as_f64()
                .map(|v| v as f32)
                .or_else(|| v.as_str()?.parse::<f32>().ok().filter(|n| n.is_finite()));
        }
        let number = |key: &str| r[key].as_f64().map(|v| v as f32);
        match k {
            "steps" => return number("latest_steps"),
            "uptime" => return number("latest_uptime"),
            "epoch" => return number("latest_epoch"),
            _ => {}
        }
        let latest = |name: &str| self.data.series.get(name)?.get(id(r))?.last().map(|p| p[3]);
        if matches!(k, "score" | "env/score") {
            return latest("env/score")
                .or_else(|| latest("score"))
                .or_else(|| self.data.scores.get(id(r)).copied())
                .or_else(|| final_score(r));
        }
        latest(k)
    }
    fn score(&self, r: &Value) -> String {
        self.value(r, "score").map(num).unwrap_or("—".into())
    }
    fn color(&self, r: &Value) -> u32 {
        if self.grouped {
            self.colors.get(&group(r)).copied().unwrap_or(ICE)
        } else {
            self.colors.get(id(r)).copied().unwrap_or(ICE)
        }
    }
    fn hide_run(&mut self, hash: &str) {
        self.selection.hidden.insert(hash.to_owned());
        self.selection.excluded.remove(hash);
        if self.data.focus == hash {
            if let Some(next) = self
                .data
                .runs
                .iter()
                .find(|r| self.selection.visible(r))
                .map(|r| id(r).to_string())
            {
                self.focus(&next);
            } else {
                self.data.focus.clear();
                self.data.series.clear();
            }
        }
        prefs::save(self);
        self.selection_changed();
    }
    fn restore_hidden_runs(&mut self) {
        self.selection.hidden.clear();
        prefs::save(self);
        self.selection_changed();
    }
    fn save_prefs(&self) {
        prefs::save(self);
    }
    fn choose(&mut self, slot: Menu, v: String) {
        self.menu = None;
        self.ctx_menu = None;
        self.page = 0;
        self.hover = None;
        match slot {
            Menu::Filter(i) => {
                self.selection.filters[i] = v;
                self.selection_changed();
                return;
            }
            Menu::Metric => {
                self.metric = v;
                self.curve_zoom = Default::default();
                self.save_prefs();
            }
            Menu::Checkpoint => {
                self.eval.select(&v);
                return;
            }
            Menu::XAxis => {
                self.x = v;
                self.curve_zoom = Default::default();
                self.data.series.clear();
                self.loaded_walls.clear();
                self.save_prefs();
            }
            Menu::Scatter(i) => {
                if i < 2 {
                    self.star_zoom = Default::default();
                }
                self.axes[i] = v;
            }
        }
        self.refresh()
    }
}
#[cfg(not(target_arch = "wasm32"))]
fn spawn(job: impl Future<Output = ()> + Send + 'static) {
    std::thread::spawn(move || blocking(job));
}
#[cfg(target_arch = "wasm32")]
fn spawn(job: impl Future<Output = ()> + 'static) {
    wasm_bindgen_futures::spawn_local(job)
}
fn tick(h: &AppHandle<State>) {
    h.update_if(|s, _| {
        if s.live && !s.busy && !s.auth {
            s.fetch(true)
        }
        false
    });
}
fn timer(h: AppHandle<State>) {
    #[cfg(not(target_arch = "wasm32"))]
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(std::time::Duration::from_secs(2));
            tick(&h)
        }
    });
    #[cfg(target_arch = "wasm32")]
    {
        use wasm_bindgen::{JsCast, closure::Closure};
        let cb = Closure::once_into_js(move || {
            tick(&h);
            timer(h)
        });
        let _ = web_sys::window()
            .unwrap()
            .set_timeout_with_callback_and_timeout_and_arguments_0(cb.unchecked_ref(), 2000);
    }
}
fn view(s: &State, cx: &mut Cx<State>) -> El {
    let (w, h) = cx.window_size();
    let scale = (w / 1280.).min(h / 800.).max(0.01);
    let width = w / scale;
    let height = h / scale;
    let mut layer = vec![];
    let mut root = rect(width, height, BG, 0.).child(chrome::header(s, width, cx).absolute(0., 0.));
    if s.auth {
        root = root.child(
            col()
                .w_full()
                .h_full()
                .center()
                .gap(16.)
                .fill(c(BG))
                .child(title("Connect to PufferTel"))
                .child(label(&s.host, 14., MUTED))
                .child(
                    secret_input(&s.token, TextStyle::new(14., 400.))
                        .key("token")
                        .size(320., 42.)
                        .padding(10.)
                        .radius(8.)
                        .fill(c(PANEL))
                        .color(c(WHITE))
                        .placeholder("Access token", c(MUTED))
                        .on_secret_edit(|s: &mut State| &mut s.token)
                        .on_submit(|s: &mut State, _| s.refresh()),
                )
                .child(action("Connect", 120., true).on_press(State::refresh))
                .child(label(
                    if s.token.is_empty() { "" } else { &s.error },
                    13.,
                    GOLD,
                ))
                .absolute(0., 64.)
                .h(720.),
        );
    } else {
        let selected = &s.index.selected;
        let all = &s.data.runs;
        let (mw, mh) = (width - 220., height - 44.);
        root = root.child(runs::sidebar(&mut layer, s, mh).absolute(0., 44.));
        let main = match s.tab {
            0 => overview::home(s, mw, mh),
            1 if s.focused_sweep.is_some() => sweeps::leaderboard(
                s,
                s.focused_sweep.as_deref().unwrap_or_default(),
                &mut layer,
                mw,
                mh,
            ),
            1 => viewspec::render_inspect(s, selected, &mut layer, mw, mh),
            2 => plots::chart(s, selected, &mut layer, mw, mh),
            3 => eval::evaluation(s, &mut layer, mw, mh),
            _ => tables::checkpoints(
                s,
                &selected.iter().map(|&i| &all[i]).collect::<Vec<_>>(),
                mw,
                mh,
            ),
        };
        root = root.child(main.absolute(220., 44.));
    }
    let mut frame = el()
        .w_full()
        .h_full()
        .fill(c(BG))
        .center()
        .on_button(|s: &mut State, btn, tx| match btn {
            rune::PointerButton::Back => {
                if s.go_back() {
                    tx.instant();
                    true
                } else {
                    false
                }
            }
            rune::PointerButton::Forward => {
                if s.go_forward() {
                    tx.instant();
                    true
                } else {
                    false
                }
            }
            _ => false,
        })
        .child(root.scale(scale));
    #[cfg(not(target_arch = "wasm32"))]
    if !cx.is_maximized() {
        frame = chrome::edges(frame, w, h);
    }
    for overlay in layer {
        frame = frame.child(overlay);
    }
    if let Some(cm) = &s.ctx_menu {
        frame = frame.child(context_menu_overlay(s, cm, w, h));
    }
    if s.boxes_open {
        frame = frame.child(boxes_overlay(s, w, h));
    }
    frame
}

fn boxes_overlay(s: &State, w: f32, h: f32) -> El {
    let pw = 560.;
    let list_h = (s.data.box_list.len().max(1) as f32 * 38.).min(220.);
    let ph = 248. + list_h;
    let px = ((w - pw) * 0.5).max(16.);
    let py = ((h - ph) * 0.35).max(56.);
    let mut panel = el()
        .size(pw, ph)
        .fill(c(PANEL))
        .border(1., c(EDGE))
        .radius(6.)
        .on_press(|_: &mut State| {})
        .child(label("Remote SSH Boxes & Hub", 15., WHITE).absolute(18., 14.))
        .child({
            #[cfg(target_os = "windows")]
            {
                let online = s.error.is_empty();
                action(if online { "Stop hub" } else { "Start hub" }, 78., false)
                    .on_press(move |s: &mut State| {
                        if online {
                            s.box_msg = "Stopping WSL hub…".into();
                            hub::run_wsl_puffertel("~/.local/bin/puffertel stop");
                        } else {
                            s.box_msg = "Starting WSL hub…".into();
                            hub::run_wsl_puffertel("~/.local/bin/puffertel start");
                        }
                    })
                    .absolute(pw - 152., 8.)
            }
            #[cfg(not(target_os = "windows"))]
            {
                el()
            }
        })
        .child(
            action("Close", 56., false)
                .on_press(|s: &mut State| s.boxes_open = false)
                .absolute(pw - 68., 8.),
        )
        .child(rule(pw, 1.).absolute(0., 44.));
    if s.data.box_list.is_empty() {
        panel = panel.child(
            label("No remote boxes configured yet.", 13., MUTED).absolute(18., 58.),
        );
    } else {
        let mut rows = scroll("boxes-list", pw - 2., list_h);
        for b in &s.data.box_list {
            let name = field(b, "name").to_owned();
            let uri = field(b, "uri").to_owned();
            let rm_name = name.clone();
            let row = el()
                .size(pw - 2., 38.)
                .child(mono(&name, 12.5, WHITE).w(150.).truncate_fade().absolute(18., 10.))
                .child(mono(&uri, 11.5, MUTED).w(pw - 256.).truncate_fade().absolute(174., 11.))
                .child(
                    action("Remove", 66., false)
                        .on_press(move |s: &mut State| {
                            let hub = s.hub();
                            let h = s.handle.clone();
                            let n = rm_name.clone();
                            s.box_msg = format!("Removing {n}…");
                            spawn(async move {
                                let res = hub.remove_box(n.clone()).await;
                                h.update_if(move |s, tx| {
                                    s.box_msg = match res {
                                        Ok(()) => format!("Removed {n}"),
                                        Err(e) => format!("Remove failed: {e}"),
                                    };
                                    s.refresh();
                                    tx.instant();
                                    true
                                });
                            });
                        })
                        .absolute(pw - 78., 4.),
                )
                .child(rule(pw - 36., 1.).absolute(18., 37.));
            rows = rows.child(row);
        }
        panel = panel.child(rows.absolute(1., 46.));
    }
    let fy = 54. + list_h;
    panel = panel
        .child(rule(pw, 1.).absolute(0., fy - 4.))
        .child(label("Add SSH Box", 13.5, WHITE).absolute(18., fy + 8.));
    let input_box = |te: &TextEdit, key: &str, ph_txt: &str, iw: f32, edit: fn(&mut State) -> &mut TextEdit| {
        text_input(te, TextStyle::new(12.5, 400.))
            .key(key)
            .size(iw, 30.)
            .padding(6.)
            .radius(4.)
            .fill(c(BG))
            .border(1., c(EDGE))
            .color(c(WHITE))
            .placeholder(ph_txt, c(MUTED))
            .on_edit(edit)
    };
    panel = panel
        .child(input_box(&s.box_name, "box-name", "name (e.g. craftax_4090)", 180., |s| &mut s.box_name).absolute(18., fy + 36.))
        .child(input_box(&s.box_host, "box-host", "user@host", 220., |s| &mut s.box_host).absolute(206., fy + 36.))
        .child(input_box(&s.box_port, "box-port", "port", 108., |s| &mut s.box_port).absolute(434., fy + 36.))
        .child(input_box(&s.box_dir, "box-dir", "/remote/path/to/puf", 310., |s| &mut s.box_dir).absolute(18., fy + 76.))
        .child(input_box(&s.box_key, "box-key", "SSH key path (optional)", 206., |s| &mut s.box_key).absolute(336., fy + 76.))
        .child(
            action("Add & Start Puller", 148., true)
                .on_press(|s: &mut State| {
                    let name = s.box_name.text.trim().to_owned();
                    let host = s.box_host.text.trim().to_owned();
                    let port = s.box_port.text.trim().to_owned();
                    let dir = s.box_dir.text.trim().to_owned();
                    let key = s.box_key.text.trim().to_owned();
                    if name.is_empty() || host.is_empty() || port.is_empty() || dir.is_empty() {
                        s.box_msg = "Fill name, user@host, port, and remote PUF dir".into();
                        return;
                    }
                    let hub = s.hub();
                    let h = s.handle.clone();
                    s.box_msg = format!("Adding {name}…");
                    spawn(async move {
                        let res = hub.add_box(name.clone(), host, port, dir, key).await;
                        h.update_if(move |s, tx| {
                            match res {
                                Ok(()) => {
                                    s.box_msg = format!("Added {name} (puller started)");
                                    s.box_name = TextEdit::new("");
                                    s.box_host = TextEdit::new("");
                                    s.refresh();
                                }
                                Err(e) => s.box_msg = format!("Add failed: {e}"),
                            }
                            tx.instant();
                            true
                        });
                    });
                })
                .absolute(18., fy + 118.),
        )
        .child(label(&s.box_msg, 12., GOLD).absolute(178., fy + 125.));
    el().size(w, h)
        .fill(c(0x000000).alpha(0.45))
        .on_press(|s: &mut State| s.boxes_open = false)
        .child(panel.absolute(px, py))
        .absolute(0., 0.)
}

fn context_menu_overlay(s: &State, cm: &ContextMenu, w: f32, h: f32) -> El {
    let mut items: Vec<(String, Box<dyn Fn(&mut State) + 'static>)> = vec![];
    match &cm.target {
        ContextTarget::Run(hash) => {
            let h1 = hash.clone();
            items.push((
                "Focus run".into(),
                Box::new(move |s: &mut State| {
                    s.ctx_menu = None;
                    s.focus(&h1);
                }),
            ));
            let h2 = hash.clone();
            let on = !s.selection.excluded.contains(hash);
            items.push((
                if on {
                    "Exclude from chart".into()
                } else {
                    "Include on chart".into()
                },
                Box::new(move |s: &mut State| {
                    s.ctx_menu = None;
                    if !s.selection.excluded.remove(&h2) {
                        s.selection.excluded.insert(h2.clone());
                    }
                    s.selection_changed();
                }),
            ));
            let h3 = hash.clone();
            items.push((
                "Hide run".into(),
                Box::new(move |s: &mut State| {
                    s.ctx_menu = None;
                    s.hide_run(&h3);
                }),
            ));
        }
        ContextTarget::Sweep(sw_key) => {
            let k1 = sw_key.clone();
            items.push((
                "Open leaderboard".into(),
                Box::new(move |s: &mut State| {
                    s.ctx_menu = None;
                    s.focus_sweep(&k1);
                }),
            ));
            let k2 = sw_key.clone();
            let expanded = s.expanded_sweeps.contains(sw_key);
            items.push((
                if expanded {
                    "Collapse trials".into()
                } else {
                    "Expand trials".into()
                },
                Box::new(move |s: &mut State| {
                    s.ctx_menu = None;
                    if !s.expanded_sweeps.remove(&k2) {
                        s.expanded_sweeps.insert(k2.clone());
                    }
                    s.index = cache::RunIndex::build(s);
                }),
            ));
            let k3 = sw_key.clone();
            let all_on = s
                .index
                .sweep_map
                .get(sw_key)
                .is_some_and(|sw| sw.runs.iter().all(|&i| !s.selection.excluded.contains(id(&s.data.runs[i]))));
            items.push((
                if all_on {
                    "Exclude sweep".into()
                } else {
                    "Include sweep".into()
                },
                Box::new(move |s: &mut State| {
                    s.ctx_menu = None;
                    if let Some(sw) = s.index.sweep_map.get(&k3) {
                        let hs: Vec<String> = sw.runs.iter().map(|&i| id(&s.data.runs[i]).to_owned()).collect();
                        for h in hs {
                            if all_on {
                                s.selection.excluded.insert(h);
                            } else {
                                s.selection.excluded.remove(&h);
                            }
                        }
                        s.selection_changed();
                    }
                }),
            ));
            let k4 = sw_key.clone();
            items.push((
                "Hide sweep".into(),
                Box::new(move |s: &mut State| {
                    s.ctx_menu = None;
                    s.hide_sweep(&k4);
                }),
            ));
        }
        ContextTarget::Metric(key) => {
            let env_k = focused_env(s).to_owned();
            let k1 = key.clone();
            items.push((
                "Plot in hero chart".into(),
                Box::new(move |s: &mut State| {
                    s.ctx_menu = None;
                    s.metric = k1.clone();
                    s.curve_zoom = Default::default();
                    s.hover = None;
                    s.save_prefs();
                    s.refresh();
                }),
            ));
            let k2 = key.clone();
            let e2 = env_k.clone();
            let pinned = s.wall.is_pinned(&env_k, key);
            items.push((
                if pinned {
                    "Unpin metric".into()
                } else {
                    "Pin metric".into()
                },
                Box::new(move |s: &mut State| {
                    s.ctx_menu = None;
                    s.wall.toggle_pin(&e2, &k2);
                    s.save_prefs();
                }),
            ));
            let k3 = key.clone();
            let e3 = env_k;
            items.push((
                "Hide metric".into(),
                Box::new(move |s: &mut State| {
                    s.ctx_menu = None;
                    s.wall.hide_metric(&e3, &k3);
                    s.save_prefs();
                }),
            ));
        }
    }
    let mw = 178.;
    let row_h = 30.;
    let mh = 8. + items.len() as f32 * row_h;
    let mx = cm.x.min((w - mw - 8.).max(8.)).max(8.);
    let my = cm.y.min((h - mh - 8.).max(8.)).max(8.);
    let mut box_el = el()
        .size(mw, mh)
        .fill(c(RAISED))
        .border(1., c(EDGE))
        .radius(4.)
        .on_press(|_: &mut State| {});
    for (i, (text, cb)) in items.into_iter().enumerate() {
        box_el = box_el.child(
            el().size(mw - 2., row_h)
                .hover_fill(c(EDGE))
                .child(label(text, 12.5, WHITE).absolute(12., 7.))
                .on_press(move |s: &mut State| cb(s))
                .absolute(1., 4. + i as f32 * row_h),
        );
    }
    el().size(w, h)
        .on_press(|s: &mut State| s.ctx_menu = None)
        .on_secondary_press(|s: &mut State, _, _| s.ctx_menu = None)
        .child(box_el.absolute(mx, my))
        .absolute(0., 0.)
}
fn main() {
    let app = App::new(AppSpec::new(
        "Observatory",
        (1280., 800.),
        || unreachable!(),
        view,
    ));
    #[cfg(not(target_arch = "wasm32"))]
    let app = app.window_options(
        rune::WindowOptions::default()
            .borderless(true)
            .resizable(true),
    );
    let handle = app.handle();
    let init = handle.clone();
    app.init(move || State::new(init))
        .on_ready(move |_| {
            handle.update_if(|s, _| {
                if s.data.snapshot.is_empty() {
                    s.refresh();
                }
                false
            });
            timer(handle.clone())
        })
        .run()
}

fn focused(s: &State) -> &str {
    s.data
        .runs
        .iter()
        .find(|r| id(r) == s.data.focus)
        .map(|r| field(r, "run_id"))
        .unwrap_or("")
}
fn focused_env(s: &State) -> &str {
    s.data
        .runs
        .iter()
        .find(|r| id(r) == s.data.focus)
        .map(|r| field(r, "env"))
        .unwrap_or("")
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[test]
#[ignore = "requires a seeded PUF_HUB with 500 runs"]
fn stress_500() {
    use std::time::Instant;
    fn count(e: &El) -> usize {
        1 + e.children.iter().map(count).sum::<usize>()
    }
    fn bench(s: &State, cx: &mut Cx<State>) -> El {
        let mut model = State::new(s.handle.clone());
        model.host = std::env::var("PUF_HUB").unwrap();
        for tab in [0, 2] {
            model.tab = tab;
            for poll in [false, true] {
                let mut times = vec![];
                for _ in 0..7 {
                    let start = Instant::now();
                    let data = blocking(model.query(poll)).unwrap();
                    times.push(start.elapsed());
                    assert_eq!(data.is_none(), poll);
                    model.accept(Ok(data));
                    assert_eq!(model.data.runs.len(), 500);
                }
                times.sort();
                eprintln!(
                    "tab {tab} poll={poll} load median {:?}, samples {:?}",
                    times[3], times
                );
            }
            if tab == 0 {
                assert_eq!(model.data.series.len(), 12);
                for (key, lines) in &model.data.series {
                    assert_eq!(lines.len(), if key == &model.metric { 128 } else { 1 });
                    assert!(lines.contains_key(&model.data.focus));
                }
            } else {
                assert!(
                    model
                        .data
                        .runs
                        .iter()
                        .all(|r| model.value(r, "env/score").is_some())
                );
            }
            model.hover = None;
            model.sidebar_scroll = 0.;
            let nodes = count(&view(&model, cx));
            let mut frames = vec![];
            for i in 0..100 {
                model.sidebar_scroll = i as f32 * 125.;
                model.hover = Some([i as f32, 100.]);
                let start = Instant::now();
                std::hint::black_box(view(&model, cx));
                frames.push(start.elapsed());
            }
            frames.sort();
            eprintln!(
                "tab {tab} nodes {nodes}, rebuild median {:?} p95 {:?} max {:?}",
                frames[50], frames[94], frames[99]
            );
        }
        el()
    }
    let app = App::new(AppSpec::new(
        "bench",
        (1280., 800.),
        || unreachable!(),
        view,
    ));
    let mut rt = rune::Runtime::new(
        State::new(app.handle()),
        bench,
        (1280., 800.),
        rune::Env::new(true, 1.),
    );
    rt.frame(0.);
}
