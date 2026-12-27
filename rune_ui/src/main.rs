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
use rune::{Align, Cycle, DotCycle, DotCycleDot, Family, text_input};
use rune::{
    App, AppHandle, AppSpec, Color, Cx, El, ScrollSpec, SecretInput, Shape, TextEdit, canvas, col,
    el, secret_input, text, tok::TextStyle,
};
use serde_json::Value;
use std::collections::BTreeSet;
use theme::*;

const FONT_SANS: &[u8] = include_bytes!("../assets/fonts/InstrumentSans.ttf");
const FONT_MONO: &[u8] = include_bytes!("../assets/fonts/SourceCodePro.ttf");
const FONT_DISPLAY: &[u8] = include_bytes!("../assets/fonts/WixMadeforDisplay.ttf");

// Observatory Precision dark palette
const SURFACE_LOWEST: u32 = 0x070B0F;
const BG: u32 = 0x090F14;
const PANEL: u32 = 0x0D141B;
const RAISED: u32 = 0x121A23;
const ELEVATED: u32 = 0x17202A;
const HIGHEST: u32 = 0x1C2732;
const EDGE: u32 = 0x2C3642;
const WHITE: u32 = 0xDBE7F5;
const MUTED: u32 = 0xA1ACBA;
const PRIMARY: u32 = 0xABCAEA;
const SECONDARY: u32 = 0xA8CDCE;
const MINT: u32 = 0x6FA88B;
const GOLD: u32 = 0xD1A86A;
const ICE: u32 = 0xABCAEA;
const ROSE: u32 = 0xE68180;
const PALETTE: [u32; 8] = [
    PRIMARY, SECONDARY, GOLD, 0x9AA5D6, MINT, 0xD4929A, 0xB8A6D9, 0x8DA1B5,
];
const TABS: [&str; 6] = [
    "Overview",
    "Inspect",
    "Curves",
    "Constellation",
    "Live Eval",
    "Checkpoints",
];
const FILTERS: [&str; 4] = ["env", "box", "status", "sweep"];
fn c(v: u32) -> Color {
    Color::srgb(v)
}
fn rect(w: f32, h: f32, bg: u32, r: f32) -> El {
    el().size(w, h).fill(c(bg)).radius(r)
}
fn rule(w: f32, h: f32) -> El {
    el().size(w, h).fill(c(EDGE))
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
fn display(t: impl ToString, n: f32, color: u32) -> El {
    text(t.to_string())
        .font(
            TextStyle::new(n, 600.)
                .family(Family::Named("Wix Madefor Display"))
                .tracking(-0.25),
        )
        .color(c(color))
        .single_line()
}
fn mono(t: impl ToString, n: f32, color: u32) -> El {
    text(t.to_string())
        .font(TextStyle::new(n, 500.).mono().features("'tnum' 1"))
        .color(c(color))
        .single_line()
}
fn prose(t: impl ToString, n: f32, color: u32, w: f32) -> El {
    text(t.to_string())
        .font(TextStyle::new(n, 400.).lh((n * 1.44).round()))
        .color(c(color))
        .w(w)
        .wrap()
}
fn mono_wrap(t: impl ToString, n: f32, color: u32, w: f32) -> El {
    text(t.to_string())
        .font(
            TextStyle::new(n, 500.)
                .mono()
                .features("'tnum' 1")
                .lh((n * 1.46).round()),
        )
        .color(c(color))
        .w(w)
        .wrap()
}
fn wrap_lines(s: &str, max_chars: usize) -> usize {
    let cap = max_chars.max(12);
    let mut total = 0usize;
    for raw in s.split('\n') {
        if raw.trim().is_empty() {
            total += 1;
            continue;
        }
        let mut lines = 1usize;
        let mut cur = 0usize;
        for word in raw.split_whitespace() {
            let wlen = word.chars().count();
            if cur == 0 {
                if wlen > cap {
                    lines += (wlen - 1) / cap;
                    cur = ((wlen - 1) % cap) + 1;
                } else {
                    cur = wlen;
                }
            } else if cur + 1 + wlen <= cap {
                cur += 1 + wlen;
            } else {
                lines += 1;
                if wlen > cap {
                    lines += (wlen - 1) / cap;
                    cur = ((wlen - 1) % cap) + 1;
                } else {
                    cur = wlen;
                }
            }
        }
        total += lines;
    }
    total.max(1)
}
fn title(t: &str) -> El {
    display(t, 20., WHITE)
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
    active_sweeps: BTreeSet<String>,
}
fn compute_active_sweeps(runs: &[Value], hidden: &BTreeSet<String>) -> BTreeSet<String> {
    runs.iter()
        .filter(|r| !hidden.contains(id(r)) && r["status"] == "running")
        .filter_map(sweeps::sweep_id)
        .collect()
}
impl Selection {
    fn is_running_or_active_sweep(&self, r: &Value) -> bool {
        r["status"] == "running"
            || sweeps::sweep_id(r).is_some_and(|sw| self.active_sweeps.contains(&sw))
    }
    fn visible(&self, r: &Value) -> bool {
        self.visible_in(r, None)
    }
    fn visible_in(&self, r: &Value, active_env: Option<&str>) -> bool {
        if let Some(ae) = active_env {
            if field(r, "env") != ae {
                return false;
            }
        }
        let smoke = self.hide_smoke
            && !self.is_running_or_active_sweep(r)
            && r["latest_steps"].as_u64().unwrap_or(0) < 1_000_000;
        !smoke
            && !self.hidden.contains(id(r))
            && FILTERS
                .iter()
                .zip(&self.filters)
                .enumerate()
                .all(|(i, (k, v))| {
                    (i == 0 && active_env.is_some())
                        || v.is_empty()
                        || (i == 2 && v == "running" && self.is_running_or_active_sweep(r))
                        || attr(r, k) == *v
                })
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
            period: 1.2,
            phase: 0.0,
            stops: &[(0.0, 1.0), (0.5, 0.2), (1.0, 1.0)],
            still: 0.95,
            fps: 8.0,
        }),
    },
    DotCycleDot {
        x: 8.5,
        y: 4.5,
        size: 3.0,
        radius: 1.5,
        still: 0.7,
        cycle: Some(Cycle {
            period: 1.2,
            phase: 0.25,
            stops: &[(0.0, 1.0), (0.5, 0.2), (1.0, 1.0)],
            still: 0.7,
            fps: 8.0,
        }),
    },
    DotCycleDot {
        x: 4.5,
        y: 8.5,
        size: 3.0,
        radius: 1.5,
        still: 0.45,
        cycle: Some(Cycle {
            period: 1.2,
            phase: 0.5,
            stops: &[(0.0, 1.0), (0.5, 0.2), (1.0, 1.0)],
            still: 0.45,
            fps: 8.0,
        }),
    },
    DotCycleDot {
        x: 0.5,
        y: 4.5,
        size: 3.0,
        radius: 1.5,
        still: 0.3,
        cycle: Some(Cycle {
            period: 1.2,
            phase: 0.75,
            stops: &[(0.0, 1.0), (0.5, 0.2), (1.0, 1.0)],
            still: 0.3,
            fps: 8.0,
        }),
    },
];

fn live_spinner(size: f32) -> El {
    el().size(size, size).dot_cycle(DotCycle {
        view: 12.0,
        color: c(PRIMARY),
        fps: 8.0,
        dots: LIVE_DOTS,
        essential: false,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct NavSpot {
    active_env: Option<String>,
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
    sweep_sort_col: String,
    sweep_sort_asc: bool,
    baseline: Option<String>,
    selection_initialized: bool,
    cumulative_lineage: bool,
    constellation_all_env: bool,
    grid_hover: Option<(usize, f32, f32)>,
    active_env: Option<String>,
    env_tabs: std::collections::BTreeMap<String, usize>,
    last_clicked_run: Option<String>,
    dag_env: String,
    dag_all_lineage: bool,
    dag_selected: Option<String>,
    dag_drawer_hover: bool,
    dag_drawer_pinned: bool,
    dag_editing: bool,
    dag_edit_id: String,
    dag_edit_status: String,
    dag_edit_hyp: TextEdit,
    dag_edit_res: TextEdit,
    dag_edit_note: TextEdit,
    dag_edit_msg: String,
    dag_zoom: f32,
    dag_pan: [f32; 2],
    dag_drag_start: Option<[f32; 2]>,
    invert_zoom: bool,
    invert_pan: bool,
    ui_scale: f32,
    cfg_search: TextEdit,
    cfg_diffs_only: bool,
    history: Vec<NavSpot>,
    hist_idx: usize,
    colors: std::collections::BTreeMap<String, u32>,
    tab: usize,
    search: TextEdit,
    selection: Selection,
    index: cache::RunIndex,
    plots: std::cell::RefCell<cache::PlotCache>,
    runs_gen: u64,
    series_gen: std::collections::BTreeMap<String, u64>,
    sidebar_scroll: f32,
    menu: Option<Menu>,
    menu_search: TextEdit,
    ctx_menu: Option<ContextMenu>,
    boxes_open: bool,
    alerts_open: bool,
    dismissed_alerts: BTreeSet<String>,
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
    preferred_metric: String,
    run_metrics: std::collections::BTreeMap<String, String>,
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
        let (host, tab, active_env) = (
            std::env::var("PUF_HUB")
                .unwrap_or("127.0.0.1:8420".into())
                .trim_start_matches("http://")
                .to_string(),
            std::env::var("PUF_TAB")
                .ok()
                .and_then(|v| v.parse::<usize>().ok())
                .unwrap_or(0)
                .min(5),
            std::env::var("PUF_ENV")
                .ok()
                .map(|v| v.trim().to_owned())
                .filter(|v| !v.is_empty()),
        );
        #[cfg(target_arch = "wasm32")]
        let (host, tab, active_env) = (
            web_sys::window()
                .unwrap()
                .location()
                .host()
                .unwrap_or_default(),
            0,
            None,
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
            sweep_sort_col: "trial".into(),
            sweep_sort_asc: true,
            baseline: saved.baseline,
            selection_initialized: false,
            cumulative_lineage: saved.cumulative_lineage.unwrap_or(true),
            constellation_all_env: true,
            grid_hover: None,
            active_env: active_env.clone(),
            env_tabs: Default::default(),
            last_clicked_run: None,
            dag_env: String::new(),
            dag_all_lineage: false,
            dag_selected: None,
            dag_drawer_hover: false,
            dag_drawer_pinned: false,
            dag_editing: false,
            dag_edit_id: String::new(),
            dag_edit_status: String::new(),
            dag_edit_hyp: TextEdit::new(""),
            dag_edit_res: TextEdit::new(""),
            dag_edit_note: TextEdit::new(""),
            dag_edit_msg: String::new(),
            dag_zoom: 1.0,
            dag_pan: [0., 0.],
            dag_drag_start: None,
            invert_zoom: saved.invert_zoom.unwrap_or(false),
            invert_pan: saved.invert_pan.unwrap_or(false),
            ui_scale: saved.ui_scale.unwrap_or(2.0),
            cfg_search: TextEdit::new(""),
            cfg_diffs_only: true,
            history: vec![NavSpot {
                active_env,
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
            plots: Default::default(),
            runs_gen: 0,
            series_gen: Default::default(),
            sidebar_scroll: 0.,
            menu: None,
            menu_search: TextEdit::new(""),
            ctx_menu: None,
            boxes_open: false,
            alerts_open: false,
            dismissed_alerts: saved.dismissed_alerts,
            box_name: TextEdit::new(""),
            box_host: TextEdit::new(""),
            box_port: TextEdit::new("22"),
            box_dir: TextEdit::new("/workspace/logs/puf"),
            box_key: TextEdit::new("~/.ssh/vast_ed25519"),
            box_msg: String::new(),
            wall: wall::Wall::from_prefs(saved.env_walls, saved.pinned_metrics, saved.hidden_metrics, saved.metric_order),
            eval: Default::default(),
            bands: saved.bands.unwrap_or(true),
            metric: saved.metric.clone().unwrap_or_else(|| "env/score".into()),
            preferred_metric: saved.metric.unwrap_or_else(|| "env/score".into()),
            run_metrics: Default::default(),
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
    fn metric_gen(&self, key: &str) -> u64 {
        self.series_gen.get(key).copied().unwrap_or(0)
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
        if let Some(arr) = self
            .data
            .view_spec
            .as_ref()
            .and_then(|v| v["grid_metrics"].as_array())
        {
            for item in arr {
                if let Some(k) = item.as_str() {
                    if (avail.is_empty() || avail.contains(k)) && !out.iter().any(|x| x == k) {
                        out.push(k.to_owned());
                    }
                }
            }
        }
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
        let (hub, tab, active_env, x, m, a, f) = (
            self.hub(),
            self.tab,
            self.active_env.clone(),
            self.x.clone(),
            self.metric.clone(),
            self.axes.clone(),
            self.data.focus.clone(),
        );
        let grid = if self.tab == 2 && self.active_env.is_some() {
            self.grid_metrics()
        } else {
            Vec::new()
        };
        let selection = self.selection.clone();
        let baseline = self.baseline.clone();
        let prev_view = self
            .data
            .runs
            .iter()
            .find(|r| id(r) == f)
            .map(|r| {
                (
                    field(r, "env").to_owned(),
                    field(r, "run_id").to_owned(),
                    self.data.view_spec.clone(),
                )
            });
        let previous =
            (poll && tab < 4 && self.error.is_empty()).then(|| self.data.snapshot.clone());
        async move {
            hub.load(
                tab,
                active_env,
                x,
                m,
                a,
                f,
                grid,
                baseline,
                prev_view,
                selection,
                previous,
            )
            .await
        }
    }
    fn accept(&mut self, result: Result<Option<Data>>) -> bool {
        self.busy = false;
        match result {
            Ok(None) => {
                hub::clear_hub_starting();
                let mut changed = self.auth || !self.error.is_empty();
                self.auth = false;
                self.error.clear();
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
                let mut demoted = false;
                for run in &mut self.data.runs {
                    if run["status"] == "running" {
                        let h = id(run);
                        if let Some(&(_, _, last_t)) = self.seen_progress.get(h) {
                            if now - last_t > 180.0 {
                                run["status"] = serde_json::json!("stopped");
                                demoted = true;
                            }
                        }
                    }
                }
                if demoted {
                    self.runs_gen = self.runs_gen.wrapping_add(1);
                    self.selection.active_sweeps =
                        compute_active_sweeps(&self.data.runs, &self.selection.hidden);
                    self.index = cache::RunIndex::build(self);
                    changed = true;
                }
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
                            } else if now - last_t > 180.0 {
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
                let old_spec_base = self
                    .data
                    .view_spec
                    .as_ref()
                    .and_then(|v| v["baseline"].as_str())
                    .map(str::to_owned);
                let new_spec_base = d
                    .view_spec
                    .as_ref()
                    .and_then(|v| v["baseline"].as_str())
                    .map(str::to_owned);
                if new_spec_base.is_some() && new_spec_base != old_spec_base {
                    // Agent hot-reloaded ViewSpec `"baseline"` -> adopt it live!
                    self.baseline = None;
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
                    let mut changed = false;
                    let entry = merged.entry(k.clone()).or_default();
                    for (hash, samples) in lines {
                        let same = entry
                            .get(&hash)
                            .is_some_and(|old| old.as_slice() == samples.as_slice());
                        if !same {
                            changed = true;
                            entry.insert(hash, samples);
                        }
                    }
                    if changed {
                        *self.series_gen.entry(k).or_insert(0) += 1;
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
                self.selection.active_sweeps =
                    compute_active_sweeps(&self.data.runs, &self.selection.hidden);
                // On initial load with many runs, select only live runs (up to 6) + focused run
                // (+ pinned baseline) so Inspect & Curves stay crisp instead of 170-line spaghetti.
                // Constellation independently defaults to `All env` so all runs still appear there.
                if !self.selection_initialized {
                    self.selection_initialized = true;
                    let scope = self.active_env.as_deref();
                    let scoped_count = self
                        .data
                        .runs
                        .iter()
                        .filter(|r| self.selection.visible_in(r, scope))
                        .count();
                    if self.selection.excluded.is_empty() && scoped_count > 6 {
                        self.select_smart_env_defaults();
                    }
                }
                self.runs_gen = self.runs_gen.wrapping_add(1);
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
                let updated = s.accept(data);
                if std::mem::take(&mut s.pending_refresh) {
                    s.refresh();
                }
                if updated {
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
        let is_running = r["status"] == "running";
        let vkey = (env_name.clone(), run_id.clone(), hash.to_owned());
        if let Some(vs) = self.view_cache.get(&vkey).cloned() {
            self.data.view_spec = Some(vs);
        }
        let need_view = true;
        let wall_key = (self.x.clone(), hash.to_owned());
        // Always refresh running runs (and check live ViewSpec hot-reload!)
        if !is_running && self.loaded_walls.contains(&wall_key) && !need_view {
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
                    Ok((rh, rx, cols, vs, cks)) => {
                        if let Some(v) = vs {
                            let old_sb = s
                                .data
                                .view_spec
                                .as_ref()
                                .and_then(|ov| ov["baseline"].as_str())
                                .map(str::to_owned);
                            let new_sb = v["baseline"].as_str().map(str::to_owned);
                            s.view_cache.insert((env_name, run_id, rh.clone()), v.clone());
                            if s.data.focus == rh {
                                s.data.view_spec = Some(v);
                                if new_sb.is_some() && new_sb != old_sb {
                                    s.baseline = None;
                                    s.refresh();
                                }
                            }
                        }
                        if let Some(ck_list) = cks {
                            if s.data.focus == rh {
                                s.data.checkpoints = ck_list;
                            }
                        }
                        if rx == s.x {
                            for (k, samples) in cols {
                                let is_hero = s.tab == 1 && k == s.metric;
                                let entry = s.data.series.entry(k.clone()).or_default();
                                if !is_hero || !entry.contains_key(&rh) {
                                    let same = entry
                                        .get(&rh)
                                        .is_some_and(|old| old.as_slice() == samples.as_slice());
                                    if !same {
                                        entry.insert(rh.clone(), samples);
                                        *s.series_gen.entry(k).or_insert(0) += 1;
                                    }
                                }
                            }
                            s.loaded_walls.insert((rx, rh));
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
            active_env: self.active_env.clone(),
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
        self.active_env = spot.active_env;
        self.tab = spot.tab;
        if let Some(ref e) = self.active_env {
            self.env_tabs.insert(e.clone(), self.tab);
        }
        self.focused_sweep = spot.focused_sweep;
        self.hover = None;
        self.grid_hover = None;
        self.menu = None;
        self.ctx_menu = None;
        if !spot.focus.is_empty() && self.data.focus != spot.focus {
            self.data.focus = spot.focus.clone();
            self.resolve_metric_for_run(&spot.focus);
            if self.tab == 1 || self.tab == 2 {
                self.fetch_run_wall(&spot.focus);
            }
        }
        self.index = cache::RunIndex::build(self);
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
    fn select_smart_env_defaults(&mut self) {
        let scope = self.active_env.as_deref();
        let mut keep: BTreeSet<String> = BTreeSet::new();
        if !self.data.focus.is_empty() {
            keep.insert(self.data.focus.clone());
        }
        if let Some(b) = &self.baseline {
            keep.insert(b.clone());
        }
        // Include up to 6 active runs with steps > 0 (or any active runs) in current scope
        let mut live: Vec<&Value> = self
            .data
            .runs
            .iter()
            .filter(|r| self.selection.visible_in(r, scope) && r["status"] == "running")
            .collect();
        live.sort_by(|a, b| {
            b["latest_steps"]
                .as_u64()
                .unwrap_or(0)
                .cmp(&a["latest_steps"].as_u64().unwrap_or(0))
        });
        for r in live.into_iter().take(6) {
            keep.insert(id(r).to_owned());
        }
        // If no live runs in this env, keep up to 4 most-recent runs (or all if <= 6)
        if keep.len() <= 1 {
            let scoped: Vec<&Value> = self
                .data
                .runs
                .iter()
                .filter(|r| self.selection.visible_in(r, scope))
                .collect();
            if scoped.len() <= 6 {
                for r in scoped {
                    keep.insert(id(r).to_owned());
                }
            } else {
                for r in scoped.into_iter().take(3) {
                    keep.insert(id(r).to_owned());
                }
            }
        }
        self.selection.excluded.clear();
        for r in &self.data.runs {
            let h = id(r);
            if !keep.contains(h) {
                self.selection.excluded.insert(h.to_owned());
            }
        }
    }
    fn enter_home(&mut self) {
        if let Some(ref cur) = self.active_env {
            self.env_tabs.insert(cur.clone(), self.tab);
        }
        self.active_env = None;
        self.tab = 0;
        self.focused_sweep = None;
        self.hover = None;
        self.grid_hover = None;
        self.menu = None;
        self.ctx_menu = None;
        self.page = 0;
        self.index = cache::RunIndex::build(self);
        self.push_history();
        self.refresh();
    }
    fn enter_env(&mut self, env_name: &str, target_tab: Option<usize>) {
        if let Some(ref cur) = self.active_env {
            self.env_tabs.insert(cur.clone(), self.tab);
        }
        let changing = self.active_env.as_deref() != Some(env_name);
        self.active_env = Some(env_name.to_owned());
        self.dag_env = env_name.to_owned();
        if let Some(t) = target_tab {
            self.tab = t;
        } else if changing {
            self.tab = self.env_tabs.get(env_name).copied().unwrap_or(1);
        }
        self.env_tabs.insert(env_name.to_owned(), self.tab);
        self.focused_sweep = None;
        self.hover = None;
        self.grid_hover = None;
        self.menu = None;
        self.ctx_menu = None;
        self.curve_zoom = Default::default();
        self.star_zoom = Default::default();
        self.page = 0;
        if changing {
            // Clear stale cross-env filters so dropdowns never show old env options
            self.selection.filters = Default::default();
            // Pick best/active run (preferring steps > 0) in the target environment as initial focus
            let next_focus = self
                .data
                .runs
                .iter()
                .filter(|r| {
                    field(r, "env") == env_name
                        && self.selection.visible_in(r, Some(env_name))
                        && r["status"] == "running"
                        && r["latest_steps"].as_u64().unwrap_or(0) > 0
                })
                .max_by_key(|r| r["latest_steps"].as_u64().unwrap_or(0))
                .or_else(|| {
                    self.data.runs.iter().find(|r| {
                        field(r, "env") == env_name
                            && self.selection.visible_in(r, Some(env_name))
                            && r["status"] == "running"
                    })
                })
                .or_else(|| {
                    self.data.runs.iter().find(|r| {
                        field(r, "env") == env_name
                            && self.selection.visible_in(r, Some(env_name))
                            && r["latest_steps"].as_u64().unwrap_or(0) > 0
                    })
                })
                .or_else(|| {
                    self.data
                        .runs
                        .iter()
                        .find(|r| field(r, "env") == env_name && self.selection.visible_in(r, Some(env_name)))
                })
                .map(|r| id(r).to_owned());
            if let Some(nf) = next_focus {
                self.data.focus = nf.clone();
                self.resolve_metric_for_run(&nf);
            }
            self.select_smart_env_defaults();
        }
        self.index = cache::RunIndex::build(self);
        self.push_history();
        if self.tab == 1 || self.tab == 2 {
            let f = self.data.focus.clone();
            if !f.is_empty() {
                self.fetch_run_wall(&f);
            }
        }
        self.refresh();
    }
    fn navigate(&mut self, tab: usize, focus: Option<String>, sweep: Option<String>) {
        self.tab = tab;
        self.hover = None;
        self.grid_hover = None;
        self.menu = None;
        self.ctx_menu = None;
        if let Some(f) = focus {
            if let Some(r) = self.data.runs.iter().find(|r| id(r) == f) {
                let e = field(r, "env");
                if !e.is_empty() {
                    self.active_env = Some(e.to_owned());
                    self.dag_env = e.to_owned();
                }
            }
            self.data.focus = f.clone();
            self.resolve_metric_for_run(&f);
        }
        if let Some(ref e) = self.active_env {
            self.env_tabs.insert(e.clone(), self.tab);
        }
        if tab != 1 {
            self.focused_sweep = None;
        } else if sweep.is_some() {
            self.focused_sweep = sweep;
        }
        self.index = cache::RunIndex::build(self);
        self.push_history();
        self.refresh();
    }
    fn pick_metric(&mut self, m: String) {
        self.metric = m.clone();
        self.preferred_metric = m.clone();
        if !self.data.focus.is_empty() {
            self.run_metrics.insert(self.data.focus.clone(), m);
        }
        self.curve_zoom = Default::default();
        self.hover = None;
        self.save_prefs();
    }
    /// Restore a run's remembered metric (or the user's preferred metric). If that run
    /// lacks the metric (e.g. a minimal run with only `SPS`), fall back temporarily
    /// without overwriting `preferred_metric` or other runs' remembered choices.
    fn resolve_metric_for_run(&mut self, hash: &str) {
        let Some(r) = self.data.runs.iter().find(|r| id(r) == hash) else {
            return;
        };
        let desired = self
            .run_metrics
            .get(hash)
            .cloned()
            .unwrap_or_else(|| self.preferred_metric.clone());
        if metrics(r).any(|k| k == desired) {
            self.metric = desired;
        } else if let Some(m) = metrics(r)
            .find(|k| *k == "env/score")
            .or_else(|| metrics(r).find(|k| *k == "score"))
            .or_else(|| metrics(r).next())
        {
            self.metric = m.to_owned();
        }
    }
    fn focus(&mut self, hash: &str) {
        self.focused_sweep = None;
        self.data.focus = hash.into();
        self.last_clicked_run = Some(hash.into());
        if let Some(r) = self.data.runs.iter().find(|r| id(r) == hash) {
            let e = field(r, "env");
            if !e.is_empty() && self.active_env.as_deref() != Some(e) {
                self.active_env = Some(e.to_owned());
                self.dag_env = e.to_owned();
            }
        }
        self.resolve_metric_for_run(hash);
        self.notice.clear();
        self.eval.reset();
        self.data.frame.clear();
        self.data.checkpoints.clear();
        self.index = cache::RunIndex::build(self);
        self.push_history();
        if self.tab == 1 || self.tab == 2 {
            self.fetch_run_wall(hash);
        } else if self.tab >= 4 {
            self.refresh();
        }
    }
    /// Standard OS single-click: enter the run's environment, select ONLY this run, and inspect it.
    fn select_single_run(&mut self, hash: &str, go_inspect: bool) {
        self.focused_sweep = None;
        self.data.focus = hash.to_owned();
        self.last_clicked_run = Some(hash.to_owned());
        if let Some(r) = self.data.runs.iter().find(|r| id(r) == hash) {
            let e = field(r, "env");
            if !e.is_empty() {
                if self.active_env.as_deref() != Some(e) {
                    self.selection.filters = Default::default();
                    self.curve_zoom = Default::default();
                    self.star_zoom = Default::default();
                }
                self.active_env = Some(e.to_owned());
                self.dag_env = e.to_owned();
            }
        }
        self.resolve_metric_for_run(hash);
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
        if let Some(ref e) = self.active_env {
            self.env_tabs.insert(e.clone(), self.tab);
        }
        self.index = cache::RunIndex::build(self);
        self.push_history();
        if self.tab == 1 || self.tab == 2 {
            self.fetch_run_wall(hash);
            self.refresh();
        } else if self.tab >= 3 {
            self.refresh();
        }
    }
    /// Shift+Click: contiguous range multi-select in sidebar from `last_clicked_run` to `hash`.
    fn select_range_to(&mut self, hash: &str) {
        let anchor = self
            .last_clicked_run
            .clone()
            .unwrap_or_else(|| self.data.focus.clone());
        let ordered: Vec<String> = self
            .index
            .sidebar_items
            .iter()
            .filter_map(|it| match it {
                cache::SidebarItem::Run(ri) | cache::SidebarItem::Trial(ri) => {
                    Some(id(&self.data.runs[*ri]).to_owned())
                }
                cache::SidebarItem::Sweep(_) => None,
            })
            .collect();
        if let (Some(a), Some(b)) = (
            ordered.iter().position(|h| h == &anchor),
            ordered.iter().position(|h| h == hash),
        ) {
            let (lo, hi) = (a.min(b), a.max(b));
            for h in &ordered[lo..=hi] {
                self.selection.excluded.remove(h);
            }
            self.data.focus = hash.to_owned();
            self.resolve_metric_for_run(hash);
            if self.tab == 1 || self.tab == 2 {
                self.fetch_run_wall(hash);
            }
            self.selection_changed();
        } else {
            self.toggle_compare_run(hash);
        }
    }
    /// Ctrl+Click: toggle a run in/out of the active multi-run comparison set.
    fn toggle_compare_run(&mut self, hash: &str) {
        self.last_clicked_run = Some(hash.to_owned());
        if !self.selection.excluded.remove(hash) {
            if self.index.selected.len() > 1 {
                self.selection.excluded.insert(hash.to_owned());
            }
        } else {
            self.data.focus = hash.to_owned();
            self.resolve_metric_for_run(hash);
            if self.tab == 1 || self.tab == 2 {
                self.fetch_run_wall(hash);
            }
        }
        self.selection_changed();
    }
    /// Single-click a sweep: enter its env, auto-expand its trials, select its trials, and open Sweep Inspector.
    fn open_sweep(&mut self, sweep_key: &str) {
        self.expanded_sweeps.insert(sweep_key.to_owned());
        self.focused_sweep = Some(sweep_key.to_owned());
        self.hover = None;
        self.grid_hover = None;
        self.curve_zoom = Default::default();
        if self.tab == 0 {
            self.tab = 1;
        }
        if let Some(sw) = self.index.sweep_map.get(sweep_key).cloned() {
            if !sw.env.is_empty() {
                self.active_env = Some(sw.env.clone());
                self.dag_env = sw.env;
            }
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
            if let Some(best_i) = sw.best_run_idx.or_else(|| sw.runs.first().copied()) {
                let fh = id(&self.data.runs[best_i]).to_owned();
                self.data.focus = fh.clone();
                self.last_clicked_run = Some(fh.clone());
                self.resolve_metric_for_run(&fh);
            }
        }
        if let Some(ref e) = self.active_env {
            self.env_tabs.insert(e.clone(), self.tab);
        }
        self.index = cache::RunIndex::build(self);
        self.push_history();
        self.refresh();
    }
    fn focus_sweep(&mut self, sweep_key: &str) {
        self.open_sweep(sweep_key);
    }
    fn resolve_run_ref(&self, tok: &str) -> Option<String> {
        let t = tok.trim();
        if t.is_empty() {
            return None;
        }
        self.data
            .runs
            .iter()
            .find(|r| {
                id(r) == t
                    || field(r, "run_id") == t
                    || (t.len() >= 6
                        && t.bytes().all(|b| b.is_ascii_hexdigit())
                        && id(r).starts_with(t))
            })
            .map(|r| id(r).to_owned())
    }
    fn effective_baseline(&self) -> Option<String> {
        match self.baseline.as_deref() {
            Some("") => None, // explicitly unpinned over spec
            Some(b) => self.resolve_run_ref(b),
            None => self
                .data
                .view_spec
                .as_ref()
                .and_then(|v| v["baseline"].as_str())
                .and_then(|b| self.resolve_run_ref(b)),
        }
    }
    fn toggle_baseline(&mut self, hash: &str) {
        if self.effective_baseline().as_deref() == Some(hash) {
            self.baseline = Some(String::new());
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
        self.selection.active_sweeps =
            compute_active_sweeps(&self.data.runs, &self.selection.hidden);
        self.index = cache::RunIndex::build(self);
        if self.tab <= 3 {
            self.refresh()
        }
    }
    fn lineage_offset(&self, r: &Value) -> cache::LineageOffset {
        if !self.cumulative_lineage {
            return cache::LineageOffset::default();
        }
        self.index
            .lineage_offsets
            .get(id(r))
            .copied()
            .unwrap_or_default()
    }
    fn axis_offset(&self, r: &Value, axis: &str) -> f32 {
        let off = self.lineage_offset(r);
        match axis {
            "steps" | "agent_steps" | "learner_steps" => off.steps,
            "uptime" => off.uptime,
            "epoch" => off.epoch,
            _ => 0.0,
        }
    }
    fn plot_value(&self, r: &Value, k: &str) -> Option<f32> {
        self.value(r, k).map(|v| v + self.axis_offset(r, k))
    }
    fn save_dag_edit(&mut self) {
        let eid = self.dag_edit_id.trim().to_owned();
        if eid.is_empty() {
            return;
        }
        let hyp = self.dag_edit_hyp.text.trim().to_owned();
        let res = self.dag_edit_res.text.trim().to_owned();
        let status = self.dag_edit_status.trim().to_owned();
        let note = self.dag_edit_note.text.trim().to_owned();
        let hub = self.hub();
        let handle = self.handle.clone();
        self.dag_edit_msg = "Saving…".into();
        spawn(async move {
            let outcome = hub.update_experiment(eid, hyp, res, status, note).await;
            handle.update_if(move |s, tx| {
                match outcome {
                    Ok(()) => {
                        s.dag_edit_msg = "Saved".into();
                        s.dag_edit_note = TextEdit::new("");
                        s.dag_editing = false;
                        s.data.snapshot = Default::default();
                        s.refresh();
                    }
                    Err(e) => {
                        s.dag_edit_msg = format!("Save failed: {e}");
                    }
                }
                tx.instant();
                true
            });
        });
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
            "steps" | "agent_steps" | "learner_steps" => return number("latest_steps"),
            "uptime" => return number("latest_uptime"),
            "epoch" => return number("latest_epoch"),
            "SPS" => {
                return number("latest_sps")
                    .or_else(|| self.data.series.get("SPS")?.get(id(r))?.last().map(|p| p[3]));
            }
            _ => {}
        }
        let latest = |name: &str| self.data.series.get(name)?.get(id(r))?.last().map(|p| p[3]);
        if matches!(k, "score" | "env/score") {
            return number("latest_score")
                .or_else(|| self.data.scores.get(id(r)).copied())
                .or_else(|| latest("env/score"))
                .or_else(|| latest("score"))
                .or_else(|| final_score(r));
        }
        latest(k)
    }
    fn score(&self, r: &Value) -> String {
        let key = self
            .data
            .view_spec
            .as_ref()
            .and_then(|v| v["sidebar_metric"].as_str())
            .filter(|k| !k.is_empty() && field(r, "env") == focused_env(self))
            .unwrap_or("score");
        self.value(r, key)
            .or_else(|| self.value(r, "score"))
            .map(num)
            .unwrap_or("—".into())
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
    fn dismiss_alert(&mut self, key: String) {
        self.dismissed_alerts.insert(key);
        self.index = cache::RunIndex::build(self);
        self.save_prefs();
    }
    fn clear_all_alerts(&mut self) {
        let keys: Vec<String> = self.index.alerts.iter().map(|a| a.key.clone()).collect();
        for k in keys {
            self.dismissed_alerts.insert(k);
        }
        self.index = cache::RunIndex::build(self);
        self.save_prefs();
    }
    fn restore_alerts(&mut self) {
        self.dismissed_alerts.clear();
        self.index = cache::RunIndex::build(self);
        self.save_prefs();
    }
    fn save_prefs(&self) {
        prefs::save(self);
    }
    fn choose(&mut self, slot: Menu, v: String) {
        self.menu = None;
        self.menu_search = TextEdit::new("");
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
                self.pick_metric(v);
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
    let max_fit = (w / 1180.).min(h / 700.).max(1.0);
    let scale = s.ui_scale.clamp(1.0, 2.5).min(max_fit);
    let width = (w / scale).max(640.);
    let height = (h / scale).max(420.);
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
        let (mw, mh) = (width - 236., height - 42.);
        root = root.child(runs::sidebar(&mut layer, s, mh).absolute(0., 42.));
        let main = viewspec::render_page(s, s.tab, selected, &mut layer, mw, mh);
        root = root.child(main.absolute(236., 42.));
    }
    for overlay in layer {
        root = root.child(overlay);
    }
    if let Some(cm) = &s.ctx_menu {
        let scaled_cm = ContextMenu {
            x: cm.x / scale,
            y: cm.y / scale,
            target: cm.target.clone(),
        };
        root = root.child(context_menu_overlay(s, &scaled_cm, width, height));
    }
    if s.boxes_open {
        root = root.child(boxes_overlay(s, width, height));
    }
    if s.alerts_open {
        root = root.child(alerts_overlay(s, width, height));
    }
    #[cfg_attr(target_arch = "wasm32", allow(unused_mut))]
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
        .child(if (scale - 1.0).abs() > 1e-3 {
            root.scale(scale)
        } else {
            root
        });
    #[cfg(not(target_arch = "wasm32"))]
    if !cx.is_maximized() {
        frame = chrome::edges(frame, w, h);
    }
    frame
}

fn alerts_overlay(s: &State, w: f32, h: f32) -> El {
    let pw = 560.;
    let items = &s.index.alerts;
    let rules_n = s
        .data
        .view_spec
        .as_ref()
        .and_then(|v| v["alerts"].as_array())
        .map_or(0, Vec::len);
    let list_h = (items.len().max(1) as f32 * 48.).clamp(72., 288.);
    let ph = 134. + list_h + (rules_n.min(6) as f32 * 20.);
    let px = (w - pw - 20.).max(16.);
    let py = 46.;
    let count_txt = if items.is_empty() {
        "All clear".to_owned()
    } else {
        format!("{} active", items.len())
    };
    let mut panel = el()
        .size(pw, ph)
        .fill(c(PANEL))
        .border(1., c(EDGE))
        .radius(6.)
        .on_press(|_: &mut State| {})
        .child(display("Alerts", 15., WHITE).absolute(16., 11.))
        .child(
            mono(
                count_txt,
                11.,
                if items.is_empty() {
                    MINT
                } else if s.index.active_error_alerts > 0 {
                    ROSE
                } else {
                    GOLD
                },
            )
            .absolute(74., 15.),
        )
        .child(rule(pw, 1.).absolute(0., 42.));

    let mut bx = pw - 12.;
    bx -= 54.;
    panel = panel.child(
        pill("Close", 54., false)
            .on_press(|s: &mut State| s.alerts_open = false)
            .absolute(bx, 9.),
    );
    if !s.dismissed_alerts.is_empty() {
        let lbl = format!("Restore ({})", s.dismissed_alerts.len());
        let rw = (lbl.len() as f32 * 6.8 + 18.).max(82.);
        bx -= rw + 6.;
        panel = panel.child(
            pill(&lbl, rw, false)
                .help("Restore all dismissed alerts".to_owned())
                .on_press(|s: &mut State| s.restore_alerts())
                .absolute(bx, 9.),
        );
    }
    if !items.is_empty() {
        bx -= 76. + 6.;
        panel = panel.child(
            pill("Clear all", 76., false)
                .help("Dismiss all current alerts".to_owned())
                .on_press(|s: &mut State| s.clear_all_alerts())
                .absolute(bx, 9.),
        );
    }

    if items.is_empty() {
        panel = panel.child(
            label("All clear — no active alerts.", 12.5, MINT).absolute(16., 60.),
        );
    } else {
        let mut rows = scroll("alerts-list", pw - 2., list_h);
        for (i, a) in items.iter().enumerate() {
            let accent = match a.severity.as_str() {
                "error" => ROSE,
                "warn" => GOLD,
                _ => MUTED,
            };
            let rh = a.run_hash.clone();
            let metric_jump = a.metric.clone();
            let dismiss_key = a.key.clone();
            let click_area = el()
                .size(pw - 44., 48.)
                .hover_fill(c(RAISED))
                .child(rect(2.5, 32., accent, 1.).absolute(0., 8.))
                .child(alert_icon(&a.severity, 13.).absolute(14., 16.))
                .child(
                    mono(&a.title, 12., WHITE)
                        .w(188.)
                        .truncate_fade()
                        .absolute(35., 8.),
                )
                .child(
                    mono(format!("{} · {}", a.env, a.run_id), 11., PRIMARY)
                        .w(pw - 278.)
                        .truncate_fade()
                        .absolute(228., 8.),
                )
                .child(
                    mono(&a.detail, 10.5, MUTED)
                        .w(pw - 86.)
                        .truncate_fade()
                        .absolute(35., 26.),
                )
                .on_press(move |s: &mut State| {
                    s.alerts_open = false;
                    s.tab = 1;
                    s.select_single_run(&rh, true);
                    if !metric_jump.is_empty() {
                        s.pick_metric(metric_jump.clone());
                        s.refresh();
                    }
                });
            let dismiss_btn = el()
                .size(34., 48.)
                .center()
                .hover_fill(c(HIGHEST))
                .help("Dismiss alert".to_owned())
                .child(mono("×", 14., MUTED))
                .on_press(move |s: &mut State| s.dismiss_alert(dismiss_key.clone()));
            let row = el()
                .key(format!("alert-{i}"))
                .size(pw - 2., 48.)
                .child(click_area.absolute(0., 0.))
                .child(dismiss_btn.absolute(pw - 38., 0.))
                .child(rule(pw - 24., 1.).absolute(12., 47.));
            rows = rows.child(row);
        }
        panel = panel.child(rows.absolute(1., 44.));
    }

    let fy = 48. + list_h;
    panel = panel
        .child(rule(pw, 1.).absolute(0., fy))
        .child(
            mono("ARMED VIEWSPEC IR RULES", 9.5, MUTED).absolute(16., fy + 10.),
        );
    if let Some(arr) = s
        .data
        .view_spec
        .as_ref()
        .and_then(|v| v["alerts"].as_array())
    {
        for (ri, r) in arr.iter().take(6).enumerate() {
            let lbl = field(r, "label");
            let m = field(r, "metric");
            let op = field(r, "op");
            let thr = r["threshold"].as_f64().unwrap_or(0.0) as f32;
            let sev = field(r, "severity");
            panel = panel
                .child(alert_icon(sev, 10.).absolute(16., fy + 30. + ri as f32 * 20.))
                .child(
                    mono(
                        format!("{lbl}  ({m} {op} {})", num(thr)),
                        11.,
                        if sev == "error" { ROSE } else { GOLD },
                    )
                    .w(pw - 48.)
                    .truncate_fade()
                    .absolute(32., fy + 28. + ri as f32 * 20.),
                );
        }
        if arr.is_empty() {
            panel = panel.child(
                label("No IR alert rules in current ViewSpec JSON.", 11.5, MUTED)
                    .absolute(16., fy + 28.),
            );
        }
    } else {
        panel = panel.child(
            label("Add an `\"alerts\": [...]` array in ~/.config/puffertel/views/envs/<env>.json.", 11., MUTED)
                .w(pw - 32.)
                .truncate_fade()
                .absolute(16., fy + 28.),
        );
    }

    el().size(w, h)
        .fill(c(0x000000).alpha(0.45))
        .on_press(|s: &mut State| s.alerts_open = false)
        .child(panel.absolute(px, py))
        .absolute(0., 0.)
}

fn boxes_overlay(s: &State, w: f32, h: f32) -> El {
    let pw = 560.;
    let list_h = (s.data.box_list.len().max(1) as f32 * 38.).min(200.);
    let ph = 342. + list_h;
    let px = ((w - pw) * 0.5).max(16.);
    let py = ((h - ph) * 0.30).max(52.);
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
        .child(label(&s.box_msg, 12., GOLD).absolute(178., fy + 125.))
        .child(rule(pw, 1.).absolute(0., fy + 158.))
        .child(label("Global Input Controls", 12.5, WHITE).absolute(18., fy + 170.))
        .child(
            pill(
                if s.invert_zoom {
                    "Invert scroll zoom  ✓"
                } else {
                    "Invert scroll zoom"
                },
                168.,
                s.invert_zoom,
            )
            .on_press(|s: &mut State| {
                s.invert_zoom = !s.invert_zoom;
                s.save_prefs();
            })
            .absolute(18., fy + 196.),
        )
        .child(
            pill(
                if s.invert_pan {
                    "Invert horizontal pan  ✓"
                } else {
                    "Invert horizontal pan"
                },
                182.,
                s.invert_pan,
            )
            .on_press(|s: &mut State| {
                s.invert_pan = !s.invert_pan;
                s.save_prefs();
            })
            .absolute(196., fy + 196.),
        )
        .child(label("UI Scale", 12., MUTED).absolute(18., fy + 234.));
    for (si, (lbl, val)) in [("1.0×", 1.0_f32), ("1.25×", 1.25), ("1.5×", 1.5), ("2.0×", 2.0)]
        .into_iter()
        .enumerate()
    {
        let on = (s.ui_scale - val).abs() < 0.05;
        panel = panel.child(
            pill(lbl, 56., on)
                .on_press(move |s: &mut State| {
                    s.ui_scale = val;
                    s.save_prefs();
                })
                .absolute(84. + si as f32 * 62., fy + 230.),
        );
    }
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
                    s.pick_metric(k1.clone());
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
    let mut spec = AppSpec::new("Observatory", (1280., 800.), || unreachable!(), view);
    spec.fonts = &[FONT_SANS, FONT_MONO, FONT_DISPLAY];
    spec.families = ("Instrument Sans", "Source Code Pro");
    let app = App::new(spec);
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
    if let Some(ae) = s.active_env.as_deref() {
        return ae;
    }
    s.data
        .runs
        .iter()
        .find(|r| id(r) == s.data.focus)
        .map(|r| field(r, "env"))
        .unwrap_or("")
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[test]
fn running_filter_keeps_finished_trials_of_active_sweep() {
    use serde_json::json;
    let runs = vec![
        json!({"run_hash":"a0","run_id":"sweep_1798000000000_0000","env":"craftax","status":"done","latest_steps":2_000_000_000u64,"cfg":{"sweep.history_path":"logs/active_sw.history"}}),
        json!({"run_hash":"a1","run_id":"sweep_1798000000000_0001","env":"craftax","status":"running","latest_steps":500_000_000u64,"cfg":{"sweep.history_path":"logs/active_sw.history"}}),
        json!({"run_hash":"b0","run_id":"sweep_1797000000000_0000","env":"craftax","status":"done","latest_steps":2_000_000_000u64,"cfg":{"sweep.history_path":"logs/finished_sw.history"}}),
        json!({"run_hash":"s0","run_id":"standalone_done","env":"craftax","status":"done","latest_steps":2_000_000_000u64,"cfg":{}}),
    ];
    let mut sel = Selection::default();
    sel.filters[2] = "running".into();
    sel.active_sweeps = compute_active_sweeps(&runs, &sel.hidden);
    // Finished trial of active sweep stays visible & counts as running
    assert!(sel.visible_in(&runs[0], Some("craftax")));
    assert!(sel.is_running_or_active_sweep(&runs[0]));
    assert!(sel.visible_in(&runs[1], Some("craftax")));
    // Finished trial of inactive sweep & standalone finished run are filtered out
    assert!(!sel.visible_in(&runs[2], Some("craftax")));
    assert!(!sel.visible_in(&runs[3], Some("craftax")));
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[test]
fn per_run_metric_survives_minimal_run_fallback() {
    let app = App::new(AppSpec::new("t", (1280., 800.), || unreachable!(), view));
    let mut s = State::new(app.handle());
    s.data.runs = vec![
        serde_json::json!({"run_hash":"r_a","run_id":"run_a","env":"craftax","metrics":["SPS","env/score","perf/rollout"]}),
        serde_json::json!({"run_hash":"r_b","run_id":"run_b","env":"craftax","metrics":["SPS","env/score","perf/rollout"]}),
        serde_json::json!({"run_hash":"r_c","run_id":"run_c","env":"craftax","metrics":["SPS"]}),
        serde_json::json!({"run_hash":"r_d","run_id":"run_d","env":"craftax","metrics":["SPS","env/score","perf/rollout"]}),
    ];
    s.data.focus = "r_a".into();
    s.pick_metric("env/score".into());
    assert_eq!(s.metric, "env/score");

    s.data.focus = "r_b".into();
    s.pick_metric("perf/rollout".into());
    assert_eq!(s.metric, "perf/rollout");

    // Bounce A <-> B remembers each run's metric
    s.data.focus = "r_a".into();
    s.resolve_metric_for_run("r_a");
    assert_eq!(s.metric, "env/score");
    s.data.focus = "r_b".into();
    s.resolve_metric_for_run("r_b");
    assert_eq!(s.metric, "perf/rollout");

    // Jump to minimal run C (only SPS): falls back temporarily to SPS
    s.data.focus = "r_c".into();
    s.resolve_metric_for_run("r_c");
    assert_eq!(s.metric, "SPS");
    assert_eq!(s.preferred_metric, "perf/rollout");

    // Jumping back to A or B restores their remembered metrics (never stuck on SPS!)
    s.data.focus = "r_a".into();
    s.resolve_metric_for_run("r_a");
    assert_eq!(s.metric, "env/score");
    s.data.focus = "r_b".into();
    s.resolve_metric_for_run("r_b");
    assert_eq!(s.metric, "perf/rollout");

    // Jumping to fresh run D uses preferred_metric (perf/rollout), not SPS
    s.data.focus = "r_d".into();
    s.resolve_metric_for_run("r_d");
    assert_eq!(s.metric, "perf/rollout");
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
