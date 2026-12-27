use super::*;
use std::collections::BTreeMap;

const L: f32 = 62.;
const TOP: f32 = 74.;
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Zoom {
    pub x: Option<(f32, f32)>,
    pub y: Option<(f32, f32)>,
}
impl Zoom {
    pub fn is_zoomed(&self) -> bool {
        self.x.is_some() || self.y.is_some()
    }
    fn key(&self) -> (Option<[u32; 2]>, Option<[u32; 2]>) {
        (
            self.x.map(|(a, b)| [a.to_bits(), b.to_bits()]),
            self.y.map(|(a, b)| [a.to_bits(), b.to_bits()]),
        )
    }
}
fn zoom_axis(cur: Range, full: Range, frac: f32, factor: f32) -> Option<(f32, f32)> {
    let full_span = (full.1 - full.0).max(1e-6);
    let cur_span = (cur.1 - cur.0).max(1e-6);
    let anchor = cur.at(frac.clamp(0.0, 1.0));
    let new_span = (cur_span * factor).clamp(full_span * 1e-4, full_span);
    if new_span >= full_span * 0.99 {
        return None;
    }
    let mut lo = anchor - frac.clamp(0.0, 1.0) * new_span;
    let mut hi = lo + new_span;
    if lo < full.0 {
        hi += full.0 - lo;
        lo = full.0;
    }
    if hi > full.1 {
        lo -= hi - full.1;
        hi = full.1;
    }
    Some((lo.max(full.0), hi.min(full.1)))
}
fn pan_axis(start: Range, full: Range, delta_frac: f32) -> (f32, f32) {
    let span = (start.1 - start.0).max(1e-6);
    let shift = -delta_frac * span;
    let mut lo = start.0 + shift;
    let mut hi = lo + span;
    if lo < full.0 {
        lo = full.0;
        hi = lo + span;
    }
    if hi > full.1 {
        hi = full.1;
        lo = hi - span;
    }
    (lo.max(full.0), hi.min(full.1))
}
fn wheel_factor(s: &State, ev: &rune::WheelEvent) -> f32 {
    let delta = wheel_zoom_steps(s, ev);
    if delta == 0.0 {
        1.0
    } else {
        0.80_f32.powf(delta)
    }
}
pub fn parent_info(r: &Value) -> Option<(String, Option<f64>)> {
    let raw = field(&r["cfg"], "base.load_model_path").trim();
    if raw.is_empty() || raw.eq_ignore_ascii_case("none") || raw.eq_ignore_ascii_case("null") {
        return None;
    }
    let parts: Vec<&str> = raw.split(['/', '\\']).filter(|p| !p.is_empty()).collect();
    if parts.len() < 2 {
        return None;
    }
    let parent_id = parts[parts.len() - 2].to_owned();
    if parent_id.is_empty() || parent_id == field(r, "run_id") {
        return None;
    }
    let step = parts
        .last()
        .and_then(|f| f.strip_suffix(".bin").or(Some(*f)))
        .and_then(|stem| stem.parse::<f64>().ok())
        .filter(|v| v.is_finite() && *v > 0.0);
    Some((parent_id, step))
}
#[derive(Clone, Copy)]
struct Range(f32, f32);
impl Range {
    fn of(iter: impl Iterator<Item = f32>) -> Self {
        let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
        for v in iter {
            lo = lo.min(v);
            hi = hi.max(v)
        }
        if lo > hi {
            return Self(0., 1.);
        }
        if lo == hi {
            return Self(lo - 0.5, hi + 0.5);
        }
        Self(lo, hi)
    }
    fn at(self, t: f32) -> f32 {
        self.0 + (self.1 - self.0) * t
    }
    fn frac(self, x: f32) -> f32 {
        (x - self.0) / (self.1 - self.0)
    }
    fn ticks(self, count: f32) -> impl Iterator<Item = f32> {
        let raw = (self.1 - self.0) / count;
        let base = 10f32.powf(raw.log10().floor());
        let interval = [1., 2., 2.5, 5., 10.]
            .into_iter()
            .min_by(|a, b| (a * base - raw).abs().total_cmp(&(b * base - raw).abs()))
            .unwrap()
            * base;
        let start = (self.0 / interval).ceil();
        (0..12)
            .map(move |i| (start + i as f32) * interval)
            .take_while(move |v| *v <= self.1)
    }
    fn pad(self) -> Self {
        Self(self.at(-0.06), self.at(1.06))
    }
}
fn at(line: &[Sample], x: f32) -> Option<Sample> {
    let i = line.partition_point(|p| p[0] < x);
    let b = line.get(i)?;
    if b[0] == x {
        return Some(*b);
    }
    let a = line.get(i.checked_sub(1)?)?;
    let t = (x - a[0]) / (b[0] - a[0]);
    Some(std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t))
}
fn quantile(sorted: &[f32], q: f32) -> f32 {
    let p = q * (sorted.len() - 1) as f32;
    let a = sorted[p as usize];
    a + (sorted[p.ceil() as usize] - a) * p.fract()
}
fn grid(mut view: El, top: f32, width: f32, x: Range, y: Range, h: f32) -> El {
    for v in y.ticks(if h < 300. { 3. } else { 5. }) {
        let t = y.frac(v);
        let py = top + h * (1. - t);
        view = view
            .child(
                el().size(width, 1.)
                    .fill(c(0xffffff).alpha(0.075))
                    .absolute(L, py),
            )
            .child(right(num(v), 11.5, MUTED, L - 10.).absolute(0., py - 8.));
    }
    for v in x.ticks(if h < 300. { 3. } else { 4. }) {
        let t = x.frac(v);
        let px = L + t * width;
        view = view
            .child(
                el().size(1., h)
                    .fill(c(0xffffff).alpha(0.075))
                    .absolute(px, top),
            )
            .child(
                el().size(82., 22.)
                    .center()
                    .child(mono(num(v), 12., MUTED))
                    .absolute(px - 41., top + h + 9.),
            );
    }
    view
}
fn field_name(k: &str) -> &str {
    k.strip_prefix("cfg.").unwrap_or(k)
}
pub fn chart(s: &State, runs: &[usize], layer: &mut Vec<El>, w: f32, h: f32) -> El {
    let mut panel = el()
        .size(w, h)
        .child(ocean::sky(w, h - 46.).absolute(0., 0.));
    let keys = &s.index.axes;
    for (i, (x, t, dx, width)) in [
        (22., "X:", 14., 86.),
        (124., "Y:", 14., 104.),
        (244., "Color:", 38., 82.),
        (362., "Size:", 30., 122.),
    ]
    .into_iter()
    .enumerate()
    {
        let mut opts = keys.clone();
        if i == 2 {
            opts.splice(0..0, ["env".into(), "sweep".into()]);
        }
        if i == 3 {
            opts.insert(0, "fixed".into());
        }
        panel = panel
            .child(label(t, 12.5, MUTED).absolute(x, 21.))
            .child(pick(s, layer, Menu::Scatter(i), width, opts).absolute(x + dx, 17.));
    }
    panel = panel
        .child(
            link(
                if s.pareto {
                    "Pareto frontier  ✓"
                } else {
                    "Pareto frontier"
                },
                128.,
                s.pareto,
            )
            .on_press(|s: &mut State| s.pareto = !s.pareto)
            .absolute(496., 14.),
        )
        .child(
            link(
                if s.lineage {
                    "Lineage  ✓"
                } else {
                    "Lineage"
                },
                82.,
                s.lineage,
            )
            .on_press(|s: &mut State| s.lineage = !s.lineage)
            .absolute(626., 14.),
        )
        .child(
            pill(
                if s.constellation_all_env {
                    "All env"
                } else {
                    "Selected"
                },
                68.,
                s.constellation_all_env,
            )
            .help("Plot all runs in this environment (default) or only sidebar-selected runs".to_owned())
            .on_press(|s: &mut State| {
                s.constellation_all_env = !s.constellation_all_env;
                s.star_zoom = Zoom::default();
            })
            .absolute(708., 17.),
        )
        .child(
            pill(
                "Cumulative",
                84.,
                s.cumulative_lineage,
            )
            .help("Add parent checkpoint steps & wall-clock uptime to fine-tune runs".to_owned())
            .on_press(|s: &mut State| {
                s.cumulative_lineage = !s.cumulative_lineage;
                s.star_zoom = Zoom::default();
                s.curve_zoom = Zoom::default();
                s.save_prefs();
            })
            .absolute(780., 17.),
        );
    if s.star_zoom.is_zoomed() {
        panel = panel.child(
            link("Reset zoom", 80., true)
                .on_press(|s: &mut State| s.star_zoom = Zoom::default())
                .absolute(868., 14.),
        );
    }
    scatter(s, runs, panel, w, h)
}
pub fn curves(s: &State, runs: &[usize], layer: &mut Vec<El>, width: f32, height: f32) -> El {
    curves_scoped(s, runs, layer, width, height, None)
}
pub fn curves_scoped(
    s: &State,
    runs: &[usize],
    layer: &mut Vec<El>,
    width: f32,
    height: f32,
    sweep_scope: Option<&str>,
) -> El {
    let mut panel = rect(width, height, SURFACE_LOWEST, 0.);
    // Keep Rune's native range input, thumb and focus behavior over a single-point track.
    let mut slider = kit().clone();
    slider.c.layer_03 = c(BG).alpha(0.);
    slider.c.bg_accent = c(BG).alpha(0.);
    let split = (s.metric.len() as f32 * 8. + 56.).clamp(130., 234.);
    panel = panel
        .child(
            pick(s, layer, Menu::Metric, split - 12., s.index.metrics.clone()).absolute(12., 16.),
        )
        .child(rule(1., 20.).absolute(split, 18.));
    for (i, t) in ["steps", "uptime", "epoch"].into_iter().enumerate() {
        panel = panel.child(
            link(t, 65., s.x == t)
                .on_press(move |s: &mut State| s.choose(Menu::XAxis, t.into()))
                .absolute(split + 6. + 65. * i as f32, 13.),
        );
    }
    panel = panel
        .child(rule(1., 20.).absolute(split + 207., 18.))
        .child(label(format!("EMA  {:.2}", s.ema), 13., MUTED).absolute(split + 225., 19.))
        .child(rect(118., 1., 0x354052, 0.).absolute(split + 301., 28.))
        .child(rect(6. + 106. * s.ema / 0.98, 1., 0xbac8dc, 0.).absolute(split + 301., 28.))
        .child(
            rune_kit::Slider::new("ema", s.ema)
                .range(0.0..=0.98)
                .step(0.01)
                .width(118.)
                .control_size(rune_kit::ControlSize::Mini)
                .on_change(|s: &mut State, v, _| {
                    s.ema = v;
                    s.save_prefs();
                })
                .build(&slider)
                .absolute(split + 301., 20.),
        )
        .child(
            pill("Cumulative", 84., s.cumulative_lineage)
                .help("Offset fine-tune runs by parent checkpoint's cumulative steps & wall-clock uptime".to_owned())
                .on_press(|s: &mut State| {
                    s.cumulative_lineage = !s.cumulative_lineage;
                    s.curve_zoom = Zoom::default();
                    s.star_zoom = Zoom::default();
                    s.save_prefs();
                })
                .absolute(width - 344., 16.),
        )
        .child(
            link(
                if s.grouped {
                    "Group by sweep"
                } else {
                    "Individual runs"
                },
                128.,
                false,
            )
            .on_press(|s: &mut State| {
                s.grouped = !s.grouped;
                s.save_prefs();
            })
            .absolute(width - 250., 13.),
        )
        .child(
            link(
                if s.grouped && s.bands {
                    "Median ± IQR"
                } else {
                    "Show bands"
                },
                115.,
                false,
            )
            .on_press(|s: &mut State| {
                s.bands = !s.grouped || !s.bands;
                s.grouped = true;
                s.save_prefs();
            })
            .absolute(width - 122., 13.),
        );
    if s.curve_zoom.is_zoomed() {
        panel = panel.child(
            link("Reset zoom", 82., true)
                .on_press(|s: &mut State| s.curve_zoom = Zoom::default())
                .absolute(width - 436., 13.),
        );
    }
    lines(s, runs, panel, width - L - 30., height, sweep_scope)
}

fn downsample_pts(pts: &[[f32; 2]], max_pts: usize) -> Vec<[f32; 2]> {
    if pts.len() <= max_pts || max_pts < 2 {
        return pts.to_vec();
    }
    let last = pts.len() - 1;
    let mut out = Vec::with_capacity(max_pts);
    for i in 0..max_pts {
        let idx = i * last / (max_pts - 1);
        out.push(pts[idx]);
    }
    out
}

#[derive(Clone, PartialEq)]
pub struct GridCellKey {
    metric: String,
    x: String,
    env: String,
    focus: String,
    baseline: String,
    ema_bits: u32,
    same_env: bool,
    cumulative_lineage: bool,
    selected_sig: u64,
    series_gen: u64,
    cw: f32,
    ch: f32,
}

pub struct GridCell {
    layer: El,
    xr: Range,
    yr: Range,
    focus_val: Option<f32>,
    focus_color: u32,
    focus_line: Vec<Sample>,
}

fn build_grid_cell(s: &State, runs: &[usize], mkey: &str, cw: f32, ch: f32) -> GridCell {
    let pl = 48.;
    let pt = 34.;
    let pw = (cw - pl - 18.).max(60.);
    let ph = (ch - pt - 26.).max(40.);
    let f_env = focused_env(s);

    let mut series_list: Vec<(u32, Vec<Sample>, bool)> = Vec::new();
    for &ri in runs {
        let r = &s.data.runs[ri];
        if s.same_env && !f_env.is_empty() && field(r, "env") != f_env {
            continue;
        }
        if let Some(raw) = s
            .data
            .series
            .get(mkey)
            .and_then(|m| m.get(id(r)))
            .filter(|v| !v.is_empty())
        {
            let mut line = raw.clone();
            let x_off = s.axis_offset(r, &s.x);
            if x_off > 0.0 {
                for p in &mut line {
                    p[0] += x_off;
                }
            }
            for i in 1..line.len() {
                line[i][3] += s.ema * (line[i - 1][3] - line[i][3]);
            }
            let is_f = id(r) == s.data.focus;
            series_list.push((s.color(r), line, is_f));
        }
    }
    let ghost = s.effective_baseline().and_then(|bh| {
        let raw = s.data.series.get(mkey)?.get(&bh).filter(|v| !v.is_empty())?;
        let mut line = raw.clone();
        if let Some(br) = s.data.runs.iter().find(|r| id(r) == bh.as_str()) {
            let x_off = s.axis_offset(br, &s.x);
            if x_off > 0.0 {
                for p in &mut line {
                    p[0] += x_off;
                }
            }
        }
        for i in 1..line.len() {
            line[i][3] += s.ema * (line[i - 1][3] - line[i][3]);
        }
        Some(line)
    });
    let focus_entry = series_list
        .iter()
        .find(|(_, _, f)| *f)
        .or_else(|| series_list.first());
    // Use the exact un-averaged single-source readout (matches Sidebar, Vitals, and Metrics wall)
    let focus_val = s
        .data
        .runs
        .iter()
        .find(|r| id(r) == s.data.focus)
        .and_then(|r| s.value(r, mkey))
        .or_else(|| focus_entry.and_then(|(_, l, _)| l.last().map(|p| p[3])));
    let focus_color = focus_entry.map(|(col, _, _)| *col).unwrap_or(ICE);
    let focus_line = focus_entry.map(|(_, l, _)| l.clone()).unwrap_or_default();

    let mut base = el().size(cw, ch);
    if series_list.is_empty() {
        return GridCell {
            layer: base.child(label("No samples", 12., MUTED).absolute(pl + 12., pt + ph * 0.45)),
            xr: Range(0., 1.),
            yr: Range(0., 1.),
            focus_val,
            focus_color,
            focus_line,
        };
    }
    let all_pts = series_list
        .iter()
        .flat_map(|(_, l, _)| l.iter())
        .chain(ghost.iter().flat_map(|l| l.iter()));
    let mut xr = Range::of(all_pts.clone().map(|p| p[0]));
    if xr.0 > 0. && xr.0 < xr.1 * 0.05 {
        xr.0 = 0.;
    }
    let yr = Range::of(all_pts.map(|p| p[3])).pad();
    for v in yr.ticks(3.) {
        let py = pt + ph * (1. - yr.frac(v));
        base = base
            .child(el().size(pw, 1.).fill(c(0xffffff).alpha(0.06)).absolute(pl, py))
            .child(right(num(v), 10., MUTED, pl - 8.).absolute(2., py - 6.));
    }
    for v in xr.ticks(3.) {
        let px = pl + xr.frac(v) * pw;
        base = base
            .child(el().size(1., ph).fill(c(0xffffff).alpha(0.05)).absolute(px, pt))
            .child(
                el().size(56., 16.)
                    .center()
                    .child(mono(num(v), 10., MUTED))
                    .absolute(px - 28., pt + ph + 4.),
            );
    }
    let bg_cap = if series_list.len() > 20 { 44 } else if series_list.len() > 6 { 64 } else { 96 };
    let mut shape = Shape::new();
    if let Some(ref gline) = ghost {
        let raw_pts: Vec<[f32; 2]> = gline
            .iter()
            .map(|p| [xr.frac(p[0]) * pw, (1. - yr.frac(p[3])) * ph])
            .collect();
        let gpts = downsample_pts(&raw_pts, 80);
        for (si, pair) in gpts.windows(2).enumerate() {
            if si % 2 == 0 {
                shape = shape.segment(pair[0], pair[1], 1.3, rune::LineCap::Round, c(GOLD).alpha(0.75));
            }
        }
    }
    for (col, line, is_f) in &series_list {
        let ink = c(*col).alpha(if *is_f { 1.0 } else { 0.55 });
        let sw = if *is_f { 2.0 } else { 1.1 };
        let raw_pts: Vec<[f32; 2]> = line
            .iter()
            .map(|p| [xr.frac(p[0]) * pw, (1. - yr.frac(p[3])) * ph])
            .collect();
        let pts = downsample_pts(&raw_pts, if *is_f { 110 } else { bg_cap });
        for pair in pts.windows(2) {
            shape = shape.segment(pair[0], pair[1], sw, rune::LineCap::Round, ink);
        }
    }
    base = base.child(
        el().size(pw, ph)
            .clip_rounded(0.)
            .child(canvas(shape.view_box(pw, ph)).cache().size(pw, ph))
            .absolute(pl, pt),
    );
    GridCell {
        layer: base,
        xr,
        yr,
        focus_val,
        focus_color,
        focus_line,
    }
}

/// Synchronized 2×3 multi-metric Curves grid sharing a single hover crosshair (`SYNC STEP`).
pub fn curves_grid(s: &State, runs: &[usize], _layer: &mut Vec<El>, width: f32, height: f32) -> El {
    let hdr_h = 38.;
    let pad = 10.;
    let gap = 8.;
    let mut panel = rect(width, height, BG, 0.)
        .child(rect(width, hdr_h, PANEL, 0.).absolute(0., 0.))
        .child(rule(width, 1.).absolute(0., hdr_h - 1.));
    let mut slider = kit().clone();
    slider.c.layer_03 = c(BG).alpha(0.);
    slider.c.bg_accent = c(BG).alpha(0.);
    let mut x = 14.;
    for t in ["steps", "uptime", "epoch"] {
        panel = panel.child(
            link(t, 56., s.x == t)
                .on_press(move |s: &mut State| s.choose(Menu::XAxis, t.into()))
                .absolute(x, 4.),
        );
        x += 56.;
    }
    panel = panel
        .child(rule(1., 18.).absolute(x + 6., 10.))
        .child(label(format!("EMA {:.2}", s.ema), 12., MUTED).absolute(x + 16., 11.))
        .child(rect(92., 1., 0x2C3642, 0.).absolute(x + 82., 19.))
        .child(rect(5. + 82. * s.ema / 0.98, 1., PRIMARY, 0.).absolute(x + 82., 19.))
        .child(
            rune_kit::Slider::new("grid-ema", s.ema)
                .range(0.0..=0.98)
                .step(0.01)
                .width(92.)
                .control_size(rune_kit::ControlSize::Mini)
                .on_change(|s: &mut State, v, _| {
                    s.ema = v;
                    s.save_prefs();
                })
                .build(&slider)
                .absolute(x + 82., 11.),
        )
        .child(
            pill("Cumulative", 84., s.cumulative_lineage)
                .help("Offset fine-tune runs by parent checkpoint's cumulative steps & wall-clock uptime".to_owned())
                .on_press(|s: &mut State| {
                    s.cumulative_lineage = !s.cumulative_lineage;
                    s.save_prefs();
                })
                .absolute(width - 228., 7.),
        )
        .child(
            pill(
                if s.grouped {
                    "Group by sweep"
                } else {
                    "Individual runs"
                },
                122.,
                s.grouped,
            )
            .on_press(|s: &mut State| {
                s.grouped = !s.grouped;
                s.save_prefs();
            })
            .absolute(width - 136., 7.),
        );

    let metrics = s.grid_metrics();
    let cols = 2usize;
    let rows = 3usize;
    let inner_w = (width - pad * 2.).max(240.);
    let cw = (inner_w - gap * (cols - 1) as f32) / cols as f32;
    let ch = ((height - hdr_h - pad * 2. - gap * (rows - 1) as f32) / rows as f32).max(115.);
    let f_env = focused_env(s);
    let mut cache = s.plots.borrow_mut();

    for (idx, mkey) in metrics.iter().take(6).enumerate() {
        let r_i = idx / cols;
        let c_i = idx % cols;
        let cx = pad + c_i as f32 * (cw + gap);
        let cy = hdr_h + pad + r_i as f32 * (ch + gap);
        let pl = 48.;
        let pt = 34.;
        let pw = (cw - pl - 18.).max(60.);
        let ph = (ch - pt - 26.).max(40.);

        let gkey = GridCellKey {
            metric: mkey.clone(),
            x: s.x.clone(),
            env: if s.same_env { f_env.to_owned() } else { String::new() },
            focus: s.data.focus.clone(),
            baseline: s.effective_baseline().unwrap_or_default(),
            ema_bits: s.ema.to_bits(),
            same_env: s.same_env,
            cumulative_lineage: s.cumulative_lineage,
            selected_sig: s.index.selected_sig,
            series_gen: s.metric_gen(mkey),
            cw,
            ch,
        };
        let slot = cache.grid_cells.entry(mkey.clone()).or_default();
        let built = slot.get(gkey, || build_grid_cell(s, runs, mkey, cw, ch));

        let mut cell = el()
            .size(cw, ch)
            .radius(6.)
            .fill(c(SURFACE_LOWEST))
            .border(1., c(EDGE))
            .child(built.layer.clone().absolute(0., 0.));
        let mk_click = mkey.clone();
        cell = cell
            .child(
                mono(mkey, 12., WHITE)
                    .w(cw - 120.)
                    .truncate_fade()
                    .help("Click metric title to open in full Inspect view".to_owned())
                    .on_press(move |s: &mut State| {
                        s.pick_metric(mk_click.clone());
                        s.tab = 1;
                        s.refresh();
                    })
                    .absolute(14., 9.),
            )
            .child(
                right(
                    built.focus_val.map(num).unwrap_or_else(|| "—".into()),
                    14.,
                    WHITE,
                    86.,
                )
                .absolute(cw - 102., 8.),
            );

        if !built.focus_line.is_empty() {
            let xr = built.xr;
            let yr = built.yr;
            if let Some((h_idx, sx, my)) = s.grid_hover {
                if h_idx == idx && sx >= xr.0 && sx <= xr.1 {
                    if let Some(pt_s) = at(&built.focus_line, sx) {
                        let hy = (1. - yr.frac(pt_s[3])) * ph;
                        if hy >= 0. && hy <= ph && (hy - my).abs() <= 14.0 {
                            let hx = xr.frac(sx) * pw;
                            cell = cell
                                .child(rect(1., ph, MUTED, 0.).absolute(pl + hx, pt))
                                .child(
                                    rect(7., 7., built.focus_color, 4.)
                                        .absolute(pl + hx - 3.5, pt + hy - 3.5),
                                )
                                .child(
                                    el().size(56., 18.)
                                        .radius(3.)
                                        .fill(c(PANEL))
                                        .border(1., c(EDGE))
                                        .center()
                                        .child(mono(num(pt_s[3]), 10.5, WHITE))
                                        .absolute(
                                            (pl + hx + 6.).min(pl + pw - 58.),
                                            (pt + hy - 9.).clamp(pt, pt + ph - 18.),
                                        ),
                                );
                        }
                    }
                }
            }
            let x0 = xr.0;
            let x1 = xr.1;
            cell = cell.child(
                el().key(format!("grid-hit-{idx}"))
                    .size(pw, ph)
                    .on_pointer_move_local(move |s: &mut State, p, _| {
                        let frac = (p.x / pw).clamp(0.0, 1.0);
                        s.grid_hover = Some((idx, x0 + (x1 - x0) * frac, p.y));
                    })
                    .on_hover_change(move |s: &mut State, on, _| {
                        if !on && s.grid_hover.is_some_and(|(hi, _, _)| hi == idx) {
                            s.grid_hover = None;
                        }
                    })
                    .absolute(pl, pt),
            );
        }
        panel = panel.child(cell.absolute(cx, cy));
    }
    panel
}
fn legend(
    mut panel: El,
    baseline: f32,
    mut x: f32,
    end: f32,
    stars: bool,
    items: impl Iterator<Item = (String, u32)>,
) -> El {
    for (t, color) in items {
        let t = short(&t, 20);
        let span = if stars { 26. } else { 41. } + t.chars().count() as f32 * 6.9;
        if x + span > end {
            break;
        }
        let marker = if stars {
            rect(8., 8., color, 4.).absolute(x, baseline + 5.)
        } else {
            rect(15., 2., color, 1.).absolute(x, baseline + 8.)
        };
        panel = panel
            .child(marker)
            .child(label(&t, 12.5, 0xb0bdcf).absolute(x + if stars { 14. } else { 22. }, baseline));
        x += span;
    }
    panel
}
#[derive(Clone, PartialEq)]
pub struct CurveKey {
    metric: String,
    x: String,
    sweep_scope: String,
    env: String,
    focus: String,
    baseline: String,
    ckpt_n: usize,
    ema_bits: u32,
    grouped: bool,
    bands: bool,
    same_env: bool,
    cumulative_lineage: bool,
    selected_sig: u64,
    series_gen: u64,
    runs_len: usize,
    width: f32,
    height: f32,
    zx: Option<[u32; 2]>,
    zy: Option<[u32; 2]>,
}
pub struct Curves {
    layer: El,
    full_x: Range,
    x: Range,
    y: Range,
    // (label, optional target (run_hash or sweep_key), color, samples: [x, lo/p25, hi/p75, mean/med], is_iqr)
    hover: Vec<(String, Option<String>, u32, Vec<Sample>, bool)>,
}

fn build_curves(s: &State, runs: &[usize], width: f32, height: f32, sweep_scope: Option<&str>) -> Curves {
    let h = height - 151.;
    let top = 72.;
    let mut panel = el().size(width + L + 30., height);
    let mut indices = BTreeMap::new();
    let mut groups: Vec<(String, Vec<(&Value, Vec<Sample>)>)> = Vec::new();
    let f_env = focused_env(s);
    for &idx in runs {
        let r = &s.data.runs[idx];
        if sweep_scope.is_none() && s.same_env && !f_env.is_empty() && field(r, "env") != f_env {
            continue;
        }
        let Some(raw) = s
            .data
            .series
            .get(&s.metric)
            .and_then(|m| m.get(id(r)))
            .filter(|v| !v.is_empty())
        else {
            continue;
        };
        let mut line = raw.clone();
        let x_off = s.axis_offset(r, &s.x);
        if x_off > 0.0 {
            for p in &mut line {
                p[0] += x_off;
            }
        }
        for i in 1..line.len() {
            line[i][3] += s.ema * (line[i - 1][3] - line[i][3]);
        }
        let name = if s.grouped {
            group(r)
        } else {
            id(r).to_owned()
        };
        let index = *indices.entry(name.clone()).or_insert_with(|| {
            groups.push((name, Vec::new()));
            groups.len() - 1
        });
        groups[index].1.push((r, line));
    }
    let points = groups.iter().flat_map(|(_, g)| g).flat_map(|(_, v)| v);
    let mut full_x = Range::of(points.clone().map(|p| p[0]));
    if full_x.0 > 0. && full_x.0 < full_x.1 * 0.05 {
        full_x.0 = 0.;
    }
    let x = match s.curve_zoom.x {
        Some((lo, hi)) if hi > lo => Range(lo, hi),
        _ => full_x,
    };
    let visible_pts = points.filter(|p| p[0] >= x.0 && p[0] <= x.1);
    let mut y = Range::of(visible_pts.flat_map(|p| [p[1], p[2], p[3]])).pad();
    if y.0 <= 0. && y.1 > 0. && y.0 > -y.1 * 0.08 {
        let step = 10f32.powf(y.1.log10().floor()) * 0.5;
        y.1 = (y.1 / step).ceil() * step;
    }
    let xy = |a: f32, b: f32| [x.frac(a) * width, (1. - y.frac(b)) * h];
    let color = |i: usize, r: &Value| {
        if sweep_scope.is_some() && !s.grouped {
            PALETTE[i % PALETTE.len()]
        } else {
            s.color(r)
        }
    };
    panel = grid(panel, top, width, x, y, h);
    panel = legend(
        panel,
        height - 36.,
        20.,
        width + 82.,
        false,
        groups.iter().enumerate().map(|(i, (k, g))| {
            let lbl = if s.grouped {
                sweeps::display_sweep(k)
            } else if sweep_scope.is_some() {
                sweeps::trial_label(g[0].0)
            } else {
                sweeps::run_display(g[0].0)
            };
            (lbl, color(i, g[0].0))
        }),
    );
    let mut shape = Shape::new();
    let mut hover = vec![];
    let total_lines: usize = groups.iter().map(|(_, g)| g.len()).sum();
    let bg_pts = if total_lines > 40 {
        48
    } else if total_lines > 16 {
        72
    } else if total_lines > 6 {
        112
    } else {
        220
    };
    for (i, (name, g)) in groups.iter().enumerate() {
        let col = color(i, g[0].0);
        let ink = c(col);
        for (r_val, line) in g {
            let is_focus = !s.grouped && sweep_scope.is_none() && id(r_val) == s.data.focus;
            let raw_path = line.iter().map(|p| xy(p[0], p[3])).collect::<Vec<_>>();
            let path = downsample_pts(&raw_path, if is_focus { 220 } else { bg_pts });
            if path.len() == 1 {
                let [a, b] = path[0];
                shape = shape.rounded_rect([a - 3., b - 3., 7., 7.], 3.5, ink)
            } else {
                // Rune tessellates translucent polylines every paint. Separate
                // segments use its analytic GPU line primitive at any opacity.
                let stroke = if is_focus {
                    2.2
                } else if g.len() > 1 {
                    1.0
                } else {
                    1.3
                };
                let tint = ink.alpha(if is_focus {
                    1.0
                } else if g.len() > 1 {
                    0.40
                } else {
                    0.62
                });
                for pair in path.windows(2) {
                    shape = shape.segment(pair[0], pair[1], stroke, rune::LineCap::Round, tint);
                }
            }
        }
        let stats = |a: f32| {
            let vs = g
                .iter()
                .filter_map(|(_, line)| at(line, a))
                .collect::<Vec<_>>();
            if vs.is_empty() {
                return None;
            }
            let mut vals = vs.iter().map(|p| p[3]).collect::<Vec<_>>();
            vals.sort_by(f32::total_cmp);
            let bounds = Range::of(vs.iter().flat_map(|p| [p[1], p[2], p[3]]));
            Some([
                bounds.0,
                quantile(&vals, 0.25),
                quantile(&vals, 0.5),
                quantile(&vals, 0.75),
                bounds.1,
            ])
        };
        // Reuse the band medians for hover, even with bands hidden.
        // Individual lines keep their original x samples.
        let mut medians = vec![];
        if s.grouped && (s.bands || g.len() > 1) {
            let band = (0..=320)
                .filter_map(|j| {
                    let a = x.at(j as f32 / 320.);
                    let v = stats(a)?;
                    medians.push([a, v[1], v[3], v[2]]);
                    Some(v.map(|b| xy(a, b)))
                })
                .collect::<Vec<_>>();
            if s.bands && band.len() > 1 {
                for (k, opacity) in [(0, 0.065), (1, 0.19)] {
                    // The band is x-monotone. Emit a strip directly instead
                    // of asking the painter to triangulate a concave polygon.
                    let mut tris = Vec::with_capacity(6 * (band.len() - 1));
                    for pair in band.windows(2) {
                        let [a, b] = [pair[0][k], pair[0][4 - k]];
                        let [c, d] = [pair[1][k], pair[1][4 - k]];
                        tris.extend([a, b, c, b, d, c]);
                    }
                    shape = shape.triangles(tris, [ink.alpha(opacity)]);
                }
                shape = shape.stroke(band.iter().map(|v| v[2]).collect::<Vec<_>>(), 1.85, ink);
            }
        }
        let disp_name = if s.grouped {
            sweeps::display_sweep(name)
        } else if sweep_scope.is_some() {
            sweeps::trial_label(g[0].0)
        } else {
            sweeps::run_display(g[0].0)
        };
        let target = if s.grouped {
            s.index.sweep_map.contains_key(name).then(|| format!("sweep:{name}"))
        } else {
            Some(id(g[0].0).to_owned())
        };
        let is_iqr = s.grouped && g.len() > 1;
        let samples = if is_iqr {
            medians
        } else {
            g[0].1.clone()
        };
        hover.push((disp_name, target, col, samples, is_iqr));
    }
    // Pinned Ghost Baseline overlay (dashed amber line — from ViewSpec IR or Pin button)
    if let Some(bh) = s.effective_baseline() {
        if let Some(raw) = s
            .data
            .series
            .get(&s.metric)
            .and_then(|m| m.get(&bh))
            .filter(|v| !v.is_empty())
        {
            let mut gline = raw.clone();
            if let Some(br) = s.data.runs.iter().find(|r| id(r) == bh.as_str()) {
                let x_off = s.axis_offset(br, &s.x);
                if x_off > 0.0 {
                    for p in &mut gline {
                        p[0] += x_off;
                    }
                }
            }
            for i in 1..gline.len() {
                gline[i][3] += s.ema * (gline[i - 1][3] - gline[i][3]);
            }
            let gpath: Vec<[f32; 2]> = gline.iter().map(|p| xy(p[0], p[3])).collect();
            let gink = c(GOLD).alpha(0.78);
            for (si, pair) in gpath.windows(2).enumerate() {
                if si % 2 == 0 {
                    shape = shape.segment(pair[0], pair[1], 1.5, rune::LineCap::Round, gink);
                }
            }
            let b_label = s
                .data
                .runs
                .iter()
                .find(|r| id(r) == bh.as_str())
                .map(|r| format!("Ghost ({})", short(&sweeps::run_display(r), 12)))
                .unwrap_or_else(|| "Ghost baseline".into());
            hover.push((b_label, Some(bh), GOLD, gline, false));
        }
    }
    // Checkpoint vertical dashed guidelines on X = steps (clickable badges render above the plot hit layer)
    if s.x == "steps" && !s.data.checkpoints.is_empty() {
        let focus_off = s
            .data
            .runs
            .iter()
            .find(|r| id(r) == s.data.focus)
            .map(|r| s.axis_offset(r, "steps"))
            .unwrap_or(0.0);
        let ck_col = c(GOLD).alpha(0.32);
        for cp in &s.data.checkpoints {
            if let Some(st) = cp["agent_steps"].as_f64() {
                let cx_pos = x.frac(st as f32 + focus_off) * width;
                if cx_pos >= 0. && cx_pos <= width {
                    let mut y_cur = 0.0;
                    while y_cur < h {
                        shape = shape.segment(
                            [cx_pos, y_cur],
                            [cx_pos, (y_cur + 4.0).min(h)],
                            1.0,
                            rune::LineCap::Round,
                            ck_col,
                        );
                        y_cur += 8.0;
                    }
                }
            }
        }
    }
    panel = panel.child(
        el().size(width, h)
            .clip_rounded(0.)
            .child(
                canvas(shape.view_box(width, h))
                    .cache()
                    .size(width, h),
            )
            .absolute(L, top),
    );
    Curves {
        layer: panel,
        full_x,
        x,
        y,
        hover,
    }
}
fn lines(
    s: &State,
    runs: &[usize],
    mut panel: El,
    width: f32,
    height: f32,
    sweep_scope: Option<&str>,
) -> El {
    let top = 72.;
    let h = height - top - 79.;
    let mut cache_ref = s.plots.borrow_mut();
    let cache = &mut *cache_ref;
    let (zx, zy) = s.curve_zoom.key();
    let key = CurveKey {
        metric: s.metric.clone(),
        x: s.x.clone(),
        sweep_scope: sweep_scope.unwrap_or_default().to_owned(),
        env: if s.same_env {
            focused_env(s).to_owned()
        } else {
            String::new()
        },
        focus: s.data.focus.clone(),
        baseline: s.effective_baseline().unwrap_or_default(),
        ckpt_n: s.data.checkpoints.len(),
        ema_bits: s.ema.to_bits(),
        grouped: s.grouped,
        bands: s.bands,
        same_env: s.same_env,
        cumulative_lineage: s.cumulative_lineage,
        selected_sig: s.index.selected_sig,
        series_gen: s.metric_gen(&s.metric),
        runs_len: runs.len(),
        width,
        height,
        zx,
        zy,
    };
    let plot = cache
        .curves
        .get(key.clone(), || build_curves(s, runs, width, height, sweep_scope));
    if plot.hover.is_empty() {
        return panel.child(
            label("No samples for this selection", 15., MUTED).absolute(365., top + h / 2.),
        );
    }
    panel = panel.child(plot.layer.clone().absolute(0., 0.));
    let x = plot.x;
    let y = plot.y;
    if let Some([mx, my]) = s.hover {
        // Only activate hover crosshair & tooltip when cursor is close to a plotted line (~7-9x line width)
        const HOVER_DIST_PX: f32 = 14.0;
        let mut hover = plot
            .hover
            .iter()
            .enumerate()
            .filter_map(|(si, (name, target, col, series, is_iqr))| {
                let pt = at(series, x.at(mx / width))?;
                let py = (1. - y.frac(pt[3])) * h;
                Some((si, name, target, *col, series, pt, *is_iqr, (my - py).abs(), py))
            })
            .collect::<Vec<_>>();
        hover.sort_by(|a, b| a.7.total_cmp(&b.7));
        if hover.first().is_some_and(|h| h.7 <= HOVER_DIST_PX) {
            // Cache the hovered curve highlight so sliding the mouse along the same curve
            // reuses the cached GPU canvas with zero per-pixel Shape rebuilds.
            if let Some(&(hi_idx, _, _, hcol, hseries, _, _, _, _)) = hover.first() {
                if hseries.len() > 1 {
                    let hi_el = cache
                        .curve_hi
                        .get((key, hi_idx), || {
                            let mut hi_shape = Shape::new();
                            let hi_ink = c(hcol).alpha(1.0);
                            let halo = c(WHITE).alpha(0.30);
                            let raw_hpath: Vec<[f32; 2]> = hseries
                                .iter()
                                .map(|p| [x.frac(p[0]) * width, (1. - y.frac(p[3])) * h])
                                .collect();
                            let hpath = downsample_pts(&raw_hpath, 140);
                            for pair in hpath.windows(2) {
                                hi_shape = hi_shape
                                    .segment(pair[0], pair[1], 4.0, rune::LineCap::Round, halo)
                                    .segment(pair[0], pair[1], 2.2, rune::LineCap::Round, hi_ink);
                            }
                            el().size(width, h)
                                .clip_rounded(0.)
                                .child(canvas(hi_shape.view_box(width, h)).cache().size(width, h))
                        })
                        .clone();
                    panel = panel.child(hi_el.absolute(L, top));
                }
            }
            // Clamp tooltip row count so it never overflows behind Overview's lower panels.
            let max_rows = (((h - 58.) / 22.).floor() as usize).clamp(2, 10);
            let rows_n = hover.len().min(max_rows);
            let tip_w = 296.;
            let tip_h = 54. + 22. * rows_n as f32;
            let mut tip = rect(tip_w, tip_h, PANEL, 0.)
                .border(1., c(EDGE))
                .child(
                    mono(&s.metric, 12., WHITE)
                        .w(tip_w - 20.)
                        .truncate_fade()
                        .absolute(10., 8.),
                )
                .child(
                    mono(format!("{}  {}", s.x, num(x.at(mx / width))), 11.5, MUTED)
                        .absolute(10., 26.),
                );
            panel = panel.child(rect(1., h, MUTED, 0.).absolute(L + mx, top));
            for (i, (_, name, _target, col, _series, pt, is_iqr, _, py)) in
                hover.iter().take(rows_n).enumerate()
            {
                let closest = i == 0;
                let row_y = 48. + i as f32 * 22.;
                let band_txt = if (pt[2] - pt[1]).abs() > 1e-6 {
                    if *is_iqr {
                        format!("IQR {}–{}", num(pt[1]), num(pt[2]))
                    } else {
                        format!("[{}..{}]", num(pt[1]), num(pt[2]))
                    }
                } else {
                    String::new()
                };
                if closest {
                    tip = tip.child(rect(tip_w - 2., 20., RAISED, 0.).absolute(1., row_y - 3.));
                }
                tip = tip
                    .child(mono(short(name, 17), 12., *col).absolute(10., row_y))
                    .child(
                        right(
                            num(pt[3]),
                            12.,
                            if closest { WHITE } else { 0xc3cedf },
                            60.,
                        )
                        .absolute(134., row_y),
                    );
                if !band_txt.is_empty() {
                    tip = tip.child(
                        right(band_txt, 10.5, MUTED, 90.).absolute(tip_w - 98., row_y + 1.),
                    );
                }
                if *py >= -4. && *py <= h + 4. {
                    if closest {
                        panel = panel
                            .child(
                                el().size(15., 15.)
                                    .radius(8.)
                                    .border(1.5, c(*col))
                                    .absolute(L + mx - 7.5, top + py - 7.5),
                            )
                            .child(rect(7., 7., *col, 4.).absolute(L + mx - 3.5, top + py - 3.5));
                    } else {
                        panel = panel.child(
                            el().size(7., 7.)
                                .radius(4.)
                                .fill(c(*col).alpha(0.65))
                                .absolute(L + mx - 3.5, top + py - 3.5),
                        );
                    }
                }
            }
            let tip_y = top + my.min((h - tip_h).max(0.)).max(0.);
            panel = panel.child(tip.absolute(
                L + mx + if mx > width - tip_w - 24. { -(tip_w + 14.) } else { 14. },
                tip_y,
            ));
        }
    }
    panel = panel.child(
        el().key("plot")
            .size(width, h)
            .on_pointer_move_local(|s: &mut State, p, _| s.hover = Some([p.x, p.y]))
            .on_hover_change(|s: &mut State, on, _| {
                if !on {
                    s.hover = None
                }
            })
            .on_wheel(move |s: &mut State, ev, tx| {
                if let Some(dx) = wheel_hpan_px(s, &ev) {
                    let ranges = s
                        .plots
                        .borrow()
                        .curves
                        .current()
                        .map(|p| (p.x, p.full_x));
                    if let Some((cur, full)) = ranges {
                        if s.curve_zoom.is_zoomed() {
                            s.curve_zoom.x = Some(pan_axis(cur, full, dx / width));
                            tx.instant();
                            return true;
                        }
                    }
                    return false;
                }
                let factor = wheel_factor(s, &ev);
                if factor == 1.0 {
                    return false;
                }
                let ranges = s
                    .plots
                    .borrow()
                    .curves
                    .current()
                    .map(|p| (p.x, p.full_x));
                if let Some((cur, full)) = ranges {
                    s.curve_zoom.x = zoom_axis(cur, full, ev.x / width, factor);
                    s.hover = Some([ev.x, ev.y]);
                    tx.instant();
                    return true;
                }
                false
            })
            .on_drag(move |s: &mut State, d, tx| {
                if d.phase == rune::Phase::Down {
                    if s.curve_zoom.is_zoomed() {
                        s.curve_pan = s
                            .plots
                            .borrow()
                            .curves
                            .current()
                            .map(|p| (p.x.0, p.x.1));
                    }
                    return;
                }
                if d.phase == rune::Phase::Up && !d.cancelled {
                    s.curve_pan = None;
                    let moved = (d.x - d.start_x).hypot(d.y - d.start_y);
                    let slop = if s.curve_zoom.is_zoomed() { 6.0 } else { 10.0 };
                    if moved <= slop {
                        let target = s.plots.borrow().curves.current().and_then(|p| {
                            let x_val = p.x.at(d.start_x / width);
                            p.hover
                                .iter()
                                .filter_map(|(_, tgt, _, series, _)| {
                                    let tgt = tgt.as_ref()?;
                                    let pt = at(series, x_val)?;
                                    let py = (1. - p.y.frac(pt[3])) * h;
                                    Some((tgt.clone(), (d.start_y - py).abs()))
                                })
                                .min_by(|a, b| a.1.total_cmp(&b.1))
                                .filter(|(_, dist)| *dist <= 24.0)
                                .map(|(t, _)| t)
                        });
                        if let Some(tgt) = target {
                            if let Some(sw) = tgt.strip_prefix("sweep:") {
                                s.focus_sweep(sw);
                            } else {
                                s.focus(&tgt);
                            }
                            tx.instant();
                        }
                    }
                    return;
                }
                if d.cancelled {
                    s.curve_pan = None;
                    return;
                }
                if let Some((lo, hi)) = s.curve_pan {
                    let full = s.plots.borrow().curves.current().map(|p| p.full_x);
                    if let Some(full) = full {
                        s.curve_zoom.x = Some(pan_axis(Range(lo, hi), full, (d.x - d.start_x) / width));
                        tx.instant();
                    }
                }
            })
            .on_double_press(|s: &mut State| {
                if s.curve_zoom.is_zoomed() {
                    s.curve_zoom = Zoom::default();
                }
            })
            .absolute(L, top),
    );
    // Clickable CKPT pills rendered above the plot hit layer so clicking jumps to Checkpoints
    if s.x == "steps" && !s.data.checkpoints.is_empty() {
        let focus_off = s
            .data
            .runs
            .iter()
            .find(|r| id(r) == s.data.focus)
            .map(|r| s.axis_offset(r, "steps"))
            .unwrap_or(0.0);
        let mut last_badge_x = -100.0_f32;
        for (ci, cp) in s.data.checkpoints.iter().enumerate() {
            if let Some(st) = cp["agent_steps"].as_f64() {
                let abs_st = st as f32 + focus_off;
                let cx_pos = x.frac(abs_st) * width;
                if cx_pos >= 16. && cx_pos <= width - 16. && (cx_pos - last_badge_x).abs() >= 36. {
                    last_badge_x = cx_pos;
                    let fname = field(cp, "path")
                        .rsplit(['/', '\\'])
                        .next()
                        .unwrap_or("checkpoint");
                    let tag = field(cp, "tag");
                    let tip = format!(
                        "{fname} · {} · {} steps — click to open Checkpoints",
                        if tag.is_empty() { "ckpt" } else { tag },
                        num(abs_st)
                    );
                    panel = panel.child(
                        el().key(format!("ckpt-badge-{ci}"))
                            .size(34., 16.)
                            .radius(3.)
                            .fill(c(0x231d12))
                            .border(1., c(GOLD).alpha(0.65))
                            .hover_fill(c(0x362b17))
                            .center()
                            .help(tip)
                            .child(mono("CKPT", 8.5, GOLD))
                            .on_press(|s: &mut State| {
                                s.navigate(5, None, None);
                            })
                            .absolute(L + cx_pos - 17., top + 2.),
                    );
                }
            }
        }
    }
    panel
}
fn frontier<T: Copy>(p: &[(f32, f32, T)]) -> Vec<usize> {
    let mut order: Vec<_> = (0..p.len()).collect();
    order.sort_by(|&i, &j| p[i].0.total_cmp(&p[j].0).then(p[j].1.total_cmp(&p[i].1)));
    let mut top = f32::NEG_INFINITY;
    let mut last = None;
    order.retain(|&i| {
        let (x, y, _) = p[i];
        if y > top {
            top = y;
            last = Some(x);
            true
        } else {
            top == y && last == Some(x)
        }
    });
    order
}
pub type StarKey = (
    [String; 4],
    bool,
    bool,
    bool,
    f32,
    f32,
    Option<[u32; 2]>,
    Option<[u32; 2]>,
    u64,
    u64,
);
pub struct Stars {
    layer: El,
    full_x: Range,
    full_y: Range,
    x: Range,
    y: Range,
    coords: Vec<(f32, f32, usize)>,
    edges: Vec<(usize, usize)>,
    ink: Vec<Color>,
    by_hash: std::collections::HashMap<String, usize>,
}

fn nearest(coords: &[(f32, f32, usize)], px: f32, py: f32) -> Option<usize> {
    let mut best = 14. * 14.;
    let mut result = None;
    for (i, &(x, y, _)) in coords.iter().enumerate() {
        let d = (px - x) * (px - x) + (py - y) * (py - y);
        if d <= best {
            best = d;
            result = Some(i);
        }
    }
    result
}

fn build_stars(s: &State, runs: &[usize], w: f32, height: f32) -> Stars {
    let mut panel = el().size(w, height);
    let width = w - L - 32.;
    let h = height - TOP - 92.;
    let [kx, ky, kc, kz] = &s.axes;
    let points = runs
        .iter()
        .filter_map(|&idx| {
            let r = &s.data.runs[idx];
            Some((s.plot_value(r, kx)?, s.plot_value(r, ky)?, idx))
        })
        .collect::<Vec<_>>();
    let full_x = Range::of(points.iter().map(|p| p.0)).pad();
    let full_y = Range::of(points.iter().map(|p| p.1)).pad();
    let x = match s.star_zoom.x {
        Some((lo, hi)) if hi > lo => Range(lo, hi),
        _ => full_x,
    };
    let y = match s.star_zoom.y {
        Some((lo, hi)) if hi > lo => Range(lo, hi),
        _ => full_y,
    };
    let range = |k: &str| Range::of(points.iter().filter_map(|p| s.value(&s.data.runs[p.2], k)));
    let (colors, sizes) = (range(kc), range(kz));
    let xy = |i: usize| [x.frac(points[i].0) * width, (1. - y.frac(points[i].1)) * h];
    panel = grid(panel, TOP, width, x, y, h);
    panel = panel
        .child(mono(format!("Y · {}", field_name(ky)), 11., MUTED).absolute(L + 8., TOP - 16.))
        .child(
            right(format!("X · {}", field_name(kx)), 11., MUTED, 140.)
                .absolute(L + width - 144., TOP + h + 28.),
        );
    let categorical = matches!(kc.as_str(), "env" | "sweep");
    let mut categories = BTreeMap::new();
    let mut items = vec![];
    if categorical {
        let shown = points
            .iter()
            .map(|p| attr(&s.data.runs[p.2], kc))
            .collect::<BTreeSet<_>>();
        for r in &s.data.runs {
            let name = attr(r, kc);
            let color = if kc == "sweep" {
                s.color(r)
            } else {
                PALETTE[categories.len() % PALETTE.len()]
            };
            if !categories.contains_key(&name) {
                if shown.contains(&name) {
                    let disp = if kc == "sweep" {
                        sweeps::display_sweep(&name)
                    } else {
                        name.clone()
                    };
                    items.push((disp, color));
                }
                categories.insert(name, color);
            }
        }
    } else {
        items = vec![
            (num(colors.0), 0x828afa),
            (num(colors.at(0.5)), 0x68b6dd),
            (num(colors.1), MINT),
        ];
    }
    let front = frontier(&points);
    let end = w - if s.pareto { 144. } else { 14. };
    panel = legend(panel, 21., 956., end, true, items.into_iter());
    let mut shape = Shape::new();
    // Build parent -> child lineage edges from cfg.base.load_model_path
    let mut by_run_id: std::collections::HashMap<(&str, &str), usize> = Default::default();
    let mut by_id_only: std::collections::HashMap<&str, usize> = Default::default();
    for (i, &(_, _, idx)) in points.iter().enumerate() {
        let r = &s.data.runs[idx];
        by_run_id.insert((field(r, "env"), field(r, "run_id")), i);
        by_id_only.insert(field(r, "run_id"), i);
    }
    let mut edges = Vec::new();
    for (child_i, &(_, _, idx)) in points.iter().enumerate() {
        let r = &s.data.runs[idx];
        if let Some((parent_id, _)) = parent_info(r) {
            let parent_i = by_run_id
                .get(&(field(r, "env"), parent_id.as_str()))
                .or_else(|| by_id_only.get(parent_id.as_str()))
                .copied();
            if let Some(p_i) = parent_i {
                if p_i != child_i {
                    edges.push((p_i, child_i));
                }
            }
        }
    }
    if s.lineage {
        let edge_col = c(ICE).alpha(0.38);
        for &(p_i, c_i) in &edges {
            let a = xy(p_i);
            let b = xy(c_i);
            let dx = b[0] - a[0];
            let dy = b[1] - a[1];
            let len = (dx * dx + dy * dy).sqrt();
            if len < 14.0 {
                continue;
            }
            let (ux, uy) = (dx / len, dy / len);
            let start = [a[0] + ux * 7.0, a[1] + uy * 7.0];
            let tip = [b[0] - ux * 8.0, b[1] - uy * 8.0];
            shape = shape.segment(start, tip, 1.15, rune::LineCap::Round, edge_col);
            let wing = 6.0;
            let perp = [-uy * 3.0, ux * 3.0];
            let left = [tip[0] - ux * wing + perp[0], tip[1] - uy * wing + perp[1]];
            let right_pt = [tip[0] - ux * wing - perp[0], tip[1] - uy * wing - perp[1]];
            shape = shape
                .segment(tip, left, 1.15, rune::LineCap::Round, edge_col)
                .segment(tip, right_pt, 1.15, rune::LineCap::Round, edge_col);
        }
    }
    if s.pareto {
        panel = panel
            .child(rect(17., 1., GOLD, 0.).absolute(end, 30.))
            .child(
                label(format!("Pareto · {} runs", front.len()), 12., MUTED)
                    .absolute(end + 23., 21.),
            );
        if front.len() > 1 {
            shape = shape.stroke(
                front.iter().copied().map(xy).collect::<Vec<_>>(),
                1.35,
                c(0xead3ae),
            );
        }
    }
    let mut coords = Vec::with_capacity(points.len());
    let mut inks = Vec::with_capacity(points.len());
    let mut by_hash = std::collections::HashMap::new();
    for (i, &(_, _, idx)) in points.iter().enumerate() {
        let r = &s.data.runs[idx];
        let [a, b] = xy(i);
        let rad = if kz == "fixed" {
            4.2
        } else {
            s.value(r, kz)
                .map(|v| 3.2 + 2.2 * sizes.frac(v))
                .unwrap_or(4.2)
        };
        let ink = if categorical {
            c(categories[&attr(r, kc)])
        } else if let Some(v) = s.value(r, kc) {
            let t = colors.frac(v);
            Color::srgb_u8(
                (130. - 47. * t) as u8,
                (138. + 87. * t) as u8,
                (250. - 57. * t) as u8,
            )
        } else {
            c(MUTED)
        };
        coords.push((a, b, idx));
        inks.push(ink);
        by_hash.insert(id(r).to_owned(), i);
        for (radius, alpha) in [
            (rad + 4.8, 0.045),
            (rad + 2.0, 0.11),
            (rad, 1.0),
        ] {
            shape = shape.rounded_rect(
                [a - radius, b - radius, 2. * radius, 2. * radius],
                radius,
                if alpha >= 1.0 { ink } else { ink.alpha(alpha) },
            );
        }
    }
    panel = panel.child(
        el().size(width, h)
            .clip_rounded(0.)
            .child(
                canvas(shape.view_box(width, h))
                    .cache()
                    .key("stars")
                    .size(width, h),
            )
            .absolute(L, TOP),
    );
    Stars {
        layer: panel,
        full_x,
        full_y,
        x,
        y,
        coords,
        edges,
        ink: inks,
        by_hash,
    }
}

fn scatter(s: &State, runs: &[usize], mut panel: El, w: f32, height: f32) -> El {
    let width = w - L - 32.;
    let h = height - TOP - 92.;
    let mut cache_ref = s.plots.borrow_mut();
    let cache = &mut *cache_ref;
    let (zx, zy) = s.star_zoom.key();
    let runs_sig = if s.constellation_all_env {
        s.index.visible_sig
    } else {
        s.index.selected_sig
    };
    let key = (
        s.axes.clone(),
        s.pareto,
        s.lineage,
        s.cumulative_lineage,
        w,
        height,
        zx,
        zy,
        runs_sig,
        s.runs_gen,
    );
    let stars = cache
        .stars
        .get(key.clone(), || build_stars(s, runs, w, height));
    if stars.coords.is_empty() {
        return panel
            .child(label("No runs with both axis values", 15., MUTED).absolute(364., 320.));
    }
    let hovered = s.hover.and_then(|[x, y]| nearest(&stars.coords, x, y));
    let inspect = hovered
        .or_else(|| stars.by_hash.get(&s.data.focus).copied())
        .unwrap_or(0);
    let (a, b, idx) = stars.coords[inspect];
    let r = &s.data.runs[idx];
    let tx = if a > width - 148. {
        L + a - 166.
    } else {
        L + a + 22.
    };
    let mut overlay = el()
        .key("star-hit")
        .size(width, h)
        .on_pointer_move_local(|s: &mut State, p, _| s.hover = Some([p.x, p.y]))
        .on_hover_change(|s: &mut State, on, _| {
            if !on {
                s.hover = None
            }
        })
        .on_wheel(move |s: &mut State, ev, tx| {
            if let Some(dx) = wheel_hpan_px(s, &ev) {
                if s.star_zoom.is_zoomed() {
                    let ranges = s
                        .plots
                        .borrow()
                        .stars
                        .current()
                        .map(|st| (st.x, st.full_x));
                    if let Some((cx, fx)) = ranges {
                        s.star_zoom.x = Some(pan_axis(cx, fx, dx / width));
                        tx.instant();
                        return true;
                    }
                }
                return false;
            }
            let factor = wheel_factor(s, &ev);
            if factor == 1.0 {
                return false;
            }
            let ranges = s
                .plots
                .borrow()
                .stars
                .current()
                .map(|st| (st.x, st.full_x, st.y, st.full_y));
            if let Some((cx, fx, cy, fy)) = ranges {
                s.star_zoom.x = zoom_axis(cx, fx, ev.x / width, factor);
                s.star_zoom.y = zoom_axis(cy, fy, 1.0 - ev.y / h, factor);
                s.hover = Some([ev.x, ev.y]);
                tx.instant();
                return true;
            }
            false
        })
        .on_drag(move |s: &mut State, d, tx| {
            if d.phase == rune::Phase::Down {
                s.star_pan = s
                    .plots
                    .borrow()
                    .stars
                    .current()
                    .map(|st| (st.x.0, st.x.1, st.y.0, st.y.1));
                return;
            }
            if d.phase == rune::Phase::Up && !d.cancelled {
                s.star_pan = None;
                let moved = (d.x - d.start_x).hypot(d.y - d.start_y);
                if moved <= 4.0 {
                    let idx = s.plots.borrow().stars.current().and_then(|stars| {
                        let i = nearest(&stars.coords, d.x, d.y)?;
                        (nearest(&stars.coords, d.start_x, d.start_y) == Some(i))
                            .then_some(stars.coords[i].2)
                    });
                    if let Some(idx) = idx {
                        s.focus(&id(&s.data.runs[idx]).to_owned());
                    }
                }
                return;
            }
            if d.cancelled {
                s.star_pan = None;
                return;
            }
            if s.star_zoom.is_zoomed() {
                if let Some((x0, x1, y0, y1)) = s.star_pan {
                    let full = s
                        .plots
                        .borrow()
                        .stars
                        .current()
                        .map(|st| (st.full_x, st.full_y));
                    if let Some((fx, fy)) = full {
                        s.star_zoom.x = Some(pan_axis(Range(x0, x1), fx, (d.x - d.start_x) / width));
                        s.star_zoom.y = Some(pan_axis(Range(y0, y1), fy, -(d.y - d.start_y) / h));
                        tx.instant();
                    }
                }
            }
        })
        .on_double_press(|s: &mut State| {
            let target_hash = s.hover.and_then(|[hx, hy]| {
                s.plots.borrow().stars.current().and_then(|stars| {
                    let i = nearest(&stars.coords, hx, hy)?;
                    let idx = stars.coords[i].2;
                    s.data.runs.get(idx).map(|r| id(r).to_owned())
                })
            });
            if let Some(hash) = target_hash {
                s.tab = 1;
                s.select_single_run(&hash, true);
            } else if s.star_zoom.is_zoomed() {
                s.star_zoom = Zoom::default();
            }
        });
    let lineage_tag = parent_info(r).map(|(pid, step)| match step {
        Some(st) => format!("{pid} @ {}", num(st as f32)),
        None => pid,
    });
    if hovered.is_some() {
        let [kx, ky, _, _] = &s.axes;
        let from = lineage_tag
            .as_ref()
            .map(|t| format!("   from: {t}"))
            .unwrap_or_default();
        overlay = overlay.help(format!(
            "{}   {}: {}   {}: {}{from}   (double-click to inspect)",
            field(r, "run_id"),
            field_name(kx),
            num(s.plot_value(r, kx).unwrap_or_default()),
            field_name(ky),
            num(s.plot_value(r, ky).unwrap_or_default())
        ));
    }
    panel = panel.child(stars.layer.clone().absolute(0., 0.));
    let star_ink = stars.ink[inspect];
    if s.lineage && !stars.edges.is_empty() {
        let hi_opt = cache
            .star_hi
            .get((key, inspect), || {
                let mut hi = Shape::new();
                let mut any = false;
                let hi_col = c(ICE).alpha(0.85);
                for &(p_i, c_i) in &stars.edges {
                    if p_i == inspect || c_i == inspect {
                        let (ax, ay, _) = stars.coords[p_i];
                        let (bx, by, _) = stars.coords[c_i];
                        let dx = bx - ax;
                        let dy = by - ay;
                        let len = (dx * dx + dy * dy).sqrt();
                        if len >= 14.0 {
                            any = true;
                            let (ux, uy) = (dx / len, dy / len);
                            let start = [ax + ux * 7.0, ay + uy * 7.0];
                            let tip = [bx - ux * 8.0, by - uy * 8.0];
                            let wing = 6.5;
                            let perp = [-uy * 3.2, ux * 3.2];
                            hi = hi
                                .segment(start, tip, 1.8, rune::LineCap::Round, hi_col)
                                .segment(
                                    tip,
                                    [tip[0] - ux * wing + perp[0], tip[1] - uy * wing + perp[1]],
                                    1.8,
                                    rune::LineCap::Round,
                                    hi_col,
                                )
                                .segment(
                                    tip,
                                    [tip[0] - ux * wing - perp[0], tip[1] - uy * wing - perp[1]],
                                    1.8,
                                    rune::LineCap::Round,
                                    hi_col,
                                );
                        }
                    }
                }
                any.then(|| {
                    el().size(width, h)
                        .clip_rounded(0.)
                        .child(canvas(hi.view_box(width, h)).cache().size(width, h))
                })
            })
            .clone();
        if let Some(hi_el) = hi_opt {
            panel = panel.child(hi_el.absolute(L, TOP));
        }
    }
    let show_ring = a >= -14. && a <= width + 14. && b >= -14. && b <= h + 14.;
    if show_ring {
        panel = panel
            .child(
                el().size(28., 28.)
                    .radius(14.)
                    .border(1., star_ink)
                    .absolute(L + a - 14., TOP + b - 14.),
            )
            .child(label(short(field(r, "run_id"), 19), 13., WHITE).absolute(tx, TOP + b - 9.));
    }
    panel = panel.child(overlay.absolute(L, TOP));
    let mut info = el()
        .size(w, 46.)
        .child(rule(w, 1.))
        .child(mono(short(field(r, "run_id"), 18), 12.5, WHITE).absolute(20., 14.));
    let mut px = 177.;
    let loff = s.lineage_offset(r);
    let raw_up = s.value(r, "uptime").unwrap_or_default();
    let tot_up = raw_up + loff.uptime;
    let raw_st = s.value(r, "steps").unwrap_or_default();
    let tot_st = raw_st + loff.steps;
    let cost_s = if loff.uptime > 0.0 {
        format!("{}s (+{}s)", num(tot_up), num(raw_up))
    } else {
        format!("{}s", num(tot_up))
    };
    let steps_s = if loff.steps > 0.0 {
        format!("{} (+{})", num(tot_st), num(raw_st))
    } else {
        num(tot_st)
    };
    let mut values = vec![
        ("Score", s.score(r)),
        ("Cost", cost_s),
        ("Steps", steps_s),
        ("Box", field(r, "box").into()),
    ];
    if let Some(tag) = lineage_tag {
        values.insert(0, ("From", tag));
    }
    if let Some(cfg) = r["cfg"].as_object() {
        let mut entries = cfg.iter().collect::<Vec<_>>();
        let aliases = [
            ("train.learning_rate", "lr"),
            ("policy.hidden_size", "hidden"),
            ("train.minibatch_size", "batch"),
            ("train.gamma", "gamma"),
            ("train.ent_coef", "ent"),
        ];
        entries.sort_by_key(|(k, _)| {
            aliases
                .iter()
                .position(|(key, _)| key == k)
                .unwrap_or(aliases.len())
        });
        for (k, v) in entries {
            let name = aliases
                .iter()
                .find(|(key, _)| key == k)
                .map_or(k.as_str(), |p| p.1);
            values.push((
                name,
                v.as_str()
                    .map(str::to_owned)
                    .unwrap_or_else(|| v.to_string()),
            ));
        }
    }
    for (name, value) in values {
        let span = (name.len() + value.len() + 1) as f32 * 7.5 + 20.;
        if px + span > w {
            break;
        }
        info = info
            .child(mono(name, 12., MUTED).absolute(px, 14.))
            .child(mono(value, 12., WHITE).absolute(px + (name.len() + 1) as f32 * 7.5, 14.));
        px += span;
    }
    panel.child(info.absolute(0., height - 46.))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nearest_respects_radius_and_draw_order() {
        let mut points = (0..10000).map(|i| (i as f32, 0., i)).collect::<Vec<_>>();
        assert_eq!(nearest(&points, 9998.7, 1.), Some(9999));
        assert_eq!(nearest(&points, 30., 15.), None);
        points.push((30., 0., 55));
        assert_eq!(nearest(&points, 30., 0.), Some(10000));
    }

    #[test]
    fn pareto_drops_ties_on_one_axis_only() {
        let points = [(3., 4.), (1., 2.), (1., 3.), (2., 3.), (3., 4.), (4., 1.)]
            .map(|(x, y)| (x, y, &Value::Null));
        assert_eq!(frontier(&points), [2, 0, 4]);
    }

    #[test]
    fn sweep_alignment_does_not_extrapolate_short_runs() {
        let line = [[1., 2., 4., 3.], [5., 4., 8., 6.]];
        assert_eq!(at(&line, 3.), Some([3., 3., 6., 4.5]));
        assert_eq!(at(&line, 6.), None);
        assert_eq!(at(&line, 0.), None);
        assert_eq!(quantile(&[2., 4., 6., 20.], 0.75), 9.5);
    }

    #[test]
    fn lineage_parses_parent_checkpoint_and_ignores_none() {
        let r = serde_json::json!({
            "run_id": "s2_child",
            "cfg": {"base.load_model_path": "checkpoints/craftax/v9_1024x4_12b_4080s/0000011999903744.bin"}
        });
        assert_eq!(
            parent_info(&r),
            Some(("v9_1024x4_12b_4080s".into(), Some(11999903744.0)))
        );
        let none = serde_json::json!({"run_id": "a", "cfg": {"base.load_model_path": "None"}});
        assert_eq!(parent_info(&none), None);
    }

    #[test]
    fn zoom_anchors_and_snaps_back_to_full() {
        let full = Range(0., 100.);
        let (lo, hi) = zoom_axis(full, full, 0.25, 0.5).unwrap();
        assert!((hi - lo - 50.).abs() < 1e-3);
        assert!((lo - 12.5).abs() < 1e-3);
        assert_eq!(zoom_axis(Range(lo, hi), full, 0.5, 4.0), None);
        let (plo, phi) = pan_axis(Range(lo, hi), full, 1.0);
        assert_eq!((plo, phi), (0., 50.));
    }

    #[test]
    fn individual_curve_hover_and_click_picks_closest_run() {
        fn app_view(s: &State, cx: &mut Cx<State>) -> El {
            let mut layer = vec![];
            let sel = (0..s.data.runs.len()).collect::<Vec<_>>();
            let _ = cx;
            curves(s, &sel, &mut layer, 1000., 500.)
        }
        let app = App::new(AppSpec::new("t", (1000., 500.), || unreachable!(), app_view));
        let mut s = State::new(app.handle());
        s.grouped = false;
        s.same_env = true;
        s.metric = "env/score".into();
        s.x = "steps".into();
        s.ema = 0.0;
        s.data.runs = vec![
            serde_json::json!({"run_hash":"aaa","run_id":"run_hi","env":"craftax","status":"running","metrics":["env/score"]}),
            serde_json::json!({"run_hash":"bbb","run_id":"run_lo","env":"craftax","status":"running","metrics":["env/score"]}),
        ];
        s.data.focus = "aaa".into();
        let mut m = Series::new();
        m.insert("aaa".into(), vec![[0., 100., 100., 100.], [100., 100., 100., 100.]]);
        m.insert("bbb".into(), vec![[0., 10., 10., 10.], [100., 10., 10., 10.]]);
        s.data.series.insert("env/score".into(), m);
        s.index = cache::RunIndex::build(&s);
        let mut rt = rune::Runtime::new(s, app_view, (1000., 500.), rune::Env::new(true, 1.));
        rt.frame(0.);
        // Clicking far away from any line (empty center) does not switch focus.
        rt.pointer_move(500., 240.);
        rt.pointer_down(500., 240.);
        rt.pointer_up(500., 240.);
        rt.frame(0.05);
        assert_eq!(rt.state.data.focus, "aaa");
        // Click near lower curve (plot area starts at L=62, TOP=72; lower curve y=10 is at ~397).
        let (x, y) = (500., 396.);
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.1);
        assert_eq!(rt.state.data.focus, "bbb");
        // Now click near upper curve (y=100 is at ~96).
        let y_hi = 96.;
        rt.pointer_move(x, y_hi);
        rt.pointer_down(x, y_hi);
        rt.pointer_up(x, y_hi);
        rt.frame(0.2);
        assert_eq!(rt.state.data.focus, "aaa");
    }
}
