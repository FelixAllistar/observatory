use super::*;

pub struct Wall {
    pub filter: usize,
    pub search: TextEdit,
    pub by_env: std::collections::BTreeMap<String, prefs::EnvWallPrefs>,
    pub drag_over: Option<String>,
}
impl Default for Wall {
    fn default() -> Self {
        Self {
            filter: 0,
            search: TextEdit::new(""),
            by_env: Default::default(),
            drag_over: None,
        }
    }
}
impl Wall {
    pub fn from_prefs(
        mut by_env: std::collections::BTreeMap<String, prefs::EnvWallPrefs>,
        legacy_pins: BTreeSet<String>,
        legacy_hidden: BTreeSet<String>,
        legacy_order: Vec<String>,
    ) -> Self {
        if by_env.is_empty()
            && (!legacy_pins.is_empty() || !legacy_hidden.is_empty() || !legacy_order.is_empty())
        {
            by_env.insert(
                "default".into(),
                prefs::EnvWallPrefs {
                    pins: legacy_pins,
                    hidden: legacy_hidden,
                    order: legacy_order,
                },
            );
        }
        Self {
            by_env,
            ..Default::default()
        }
    }
    fn env_key(env: &str) -> &str {
        if env.is_empty() { "default" } else { env }
    }
    fn env_ref(&self, env: &str) -> Option<&prefs::EnvWallPrefs> {
        self.by_env
            .get(Self::env_key(env))
            .or_else(|| self.by_env.get("default"))
    }
    fn env_mut(&mut self, env: &str) -> &mut prefs::EnvWallPrefs {
        let k = Self::env_key(env).to_owned();
        if !self.by_env.contains_key(&k) {
            let seed = self.by_env.get("default").cloned().unwrap_or_default();
            self.by_env.insert(k.clone(), seed);
        }
        self.by_env.get_mut(&k).unwrap()
    }
    pub fn is_pinned(&self, env: &str, key: &str) -> bool {
        self.env_ref(env).is_some_and(|e| e.pins.contains(key))
    }
    pub fn is_hidden(&self, env: &str, key: &str) -> bool {
        self.env_ref(env).is_some_and(|e| e.hidden.contains(key))
    }
    pub fn has_hidden(&self, env: &str) -> bool {
        self.env_ref(env).is_some_and(|e| !e.hidden.is_empty())
    }
    pub fn toggle_pin(&mut self, env: &str, key: &str) {
        toggle(&mut self.env_mut(env).pins, key);
    }
    pub fn toggle_hidden(&mut self, env: &str, key: &str) {
        toggle(&mut self.env_mut(env).hidden, key);
    }
    pub fn hide_metric(&mut self, env: &str, key: &str) {
        self.env_mut(env).hidden.insert(key.to_owned());
    }
    pub fn clear_hidden(&mut self, env: &str) {
        self.env_mut(env).hidden.clear();
    }
    pub fn set_order(&mut self, env: &str, order: Vec<String>) {
        self.env_mut(env).order = order;
    }
}
#[derive(Clone, Debug)]
struct MetricDrag(String);
const DEFAULT_ORDER: [&str; 12] = [
    "env/score",
    "env/episode_return",
    "env/episode_length",
    "env/max_depth",
    "SPS",
    "loss/policy",
    "loss/value",
    "loss/entropy",
    "perf/rollout",
    "perf/train",
    "rnd/error",
    "pool/size",
];
const GROUPS: [&str; 7] = ["All", "env", "loss", "perf", "rnd", "pool", "scalars"];
fn prefix(key: &str) -> &str {
    key.split_once('/').map_or("scalars", |(k, _)| k)
}
fn toggle(set: &mut BTreeSet<String>, key: &str) {
    if !set.remove(key) {
        set.insert(key.into());
    }
}
fn spark(line: &[Sample], w: f32, color: u32) -> El {
    let (lo, hi) = line
        .iter()
        .fold((f32::INFINITY, f32::NEG_INFINITY), |(a, b), p| {
            (a.min(p[3]), b.max(p[3]))
        });
    // Preserve context for nearly constant throughput and timing metrics.
    let range = (hi - lo).max(hi.abs() * 0.12).max(1e-5);
    let first = line[0][0];
    let span = line.last().unwrap()[0] - first;
    let points: Vec<_> = line
        .iter()
        .map(|p| {
            let x = if span == 0. {
                w
            } else {
                w * (p[0] - first) / span
            };
            let y = if hi == lo {
                13.
            } else {
                (13. - 21. * (p[3] - (lo + hi) * 0.5) / range).clamp(2., 25.)
            };
            [x, y]
        })
        .collect();
    if points.len() < 2 {
        return el();
    }
    let mut tris = Vec::with_capacity(6 * (points.len() - 1));
    for pair in points.windows(2) {
        let a = pair[0];
        let b = pair[1];
        tris.extend([a, [a[0], 27.], b, [a[0], 27.], [b[0], 27.], b]);
    }
    let ink = c(color);
    canvas(
        Shape::new()
            .triangles(tris, [ink.alpha(0.14)])
            .stroke(points, 1.6, ink)
            .view_box(w, 27.),
    )
    .cache()
    .size(w, 27.)
}
pub fn selected_wall_runs(s: &State) -> Vec<usize> {
    let f_env = focused_env(s);
    let mut out: Vec<usize> = Vec::new();
    if let Some(fi) = s.data.runs.iter().position(|r| id(r) == s.data.focus) {
        if s.index.selected.contains(&fi) || s.index.selected.is_empty() {
            out.push(fi);
        }
    }
    for &ri in &s.index.selected {
        if out.len() >= 8 {
            break;
        }
        if out.contains(&ri) {
            continue;
        }
        if s.same_env && !f_env.is_empty() && field(&s.data.runs[ri], "env") != f_env {
            continue;
        }
        out.push(ri);
    }
    if out.is_empty() {
        if let Some(fi) = s.data.runs.iter().position(|r| id(r) == s.data.focus) {
            out.push(fi);
        }
    }
    out
}

fn spark_multi(lines: &[(u32, bool, Vec<Sample>)], w: f32, sh: f32) -> El {
    let mut x_lo = f32::INFINITY;
    let mut x_hi = f32::NEG_INFINITY;
    let mut y_lo = f32::INFINITY;
    let mut y_hi = f32::NEG_INFINITY;
    for (_, _, line) in lines {
        for p in line {
            x_lo = x_lo.min(p[0]);
            x_hi = x_hi.max(p[0]);
            y_lo = y_lo.min(p[3]);
            y_hi = y_hi.max(p[3]);
        }
    }
    if !x_lo.is_finite() || !y_lo.is_finite() {
        return el().size(w, sh);
    }
    let x_span = (x_hi - x_lo).max(1e-5);
    let y_range = (y_hi - y_lo).max(y_hi.abs() * 0.12).max(1e-5);
    let y_mid = (y_lo + y_hi) * 0.5;
    let mut shape = Shape::new();
    // Draw non-focused runs first, focused run on top
    for pass in [false, true] {
        for (col, is_focus, line) in lines {
            if *is_focus != pass || line.len() < 2 {
                continue;
            }
            let pts: Vec<[f32; 2]> = line
                .iter()
                .map(|p| {
                    let px = w * (p[0] - x_lo) / x_span;
                    let py = if y_hi == y_lo {
                        sh * 0.5
                    } else {
                        (sh * 0.5 - (sh - 6.) * (p[3] - y_mid) / y_range).clamp(2., sh - 2.)
                    };
                    [px, py]
                })
                .collect();
            let ink = c(*col);
            if *is_focus {
                let mut tris = Vec::with_capacity(6 * (pts.len() - 1));
                for pair in pts.windows(2) {
                    let a = pair[0];
                    let b = pair[1];
                    tris.extend([a, [a[0], sh], b, [a[0], sh], [b[0], sh], b]);
                }
                shape = shape.triangles(tris, [ink.alpha(0.11)]).stroke(pts, 1.7, ink);
            } else {
                shape = shape.stroke(pts, 1.25, ink.alpha(0.85));
            }
        }
    }
    canvas(shape.view_box(w, sh)).cache().size(w, sh)
}

fn tile(s: &State, key: &str, sel_runs: &[usize], w: f32, h: f32, drop_target: bool) -> El {
    let on = s.metric == key;
    let multi = sel_runs.len() >= 2;
    let top_alert = sel_runs
        .iter()
        .filter_map(|&ri| {
            let rh = id(&s.data.runs[ri]);
            s.index.metric_alerts.get(&(rh.to_owned(), key.to_owned()))
        })
        .max_by_key(|al| if al.severity == "error" { 2u8 } else { 1u8 });
    let hairline = 0x16202B;
    let (bg_col, hover_col, left_bar, name_col) = if drop_target {
        (0x132232, 0x182A3D, Some(PRIMARY), PRIMARY)
    } else if let Some(al) = top_alert {
        if al.severity == "error" {
            (0x1E1115, 0x28161B, Some(ROSE), ROSE)
        } else {
            (0x1C170F, 0x261F14, Some(GOLD), GOLD)
        }
    } else if on {
        (0x101B26, 0x152230, Some(PRIMARY), PRIMARY)
    } else {
        (0x0B1118, 0x111A24, None, MUTED)
    };
    let env_k = focused_env(s);
    let pinned = s.wall.is_pinned(env_k, key);
    let mut name_x = if pinned { 18. } else { 12. };
    let mut tile = el()
        .size(w, h)
        .fill(c(bg_col))
        .hover_fill(c(hover_col))
        .child(el().size(w, 1.).fill(c(hairline)).absolute(0., h - 1.))
        .child(el().size(1., h).fill(c(hairline)).absolute(w - 1., 0.));
    if let Some(bar_col) = left_bar {
        tile = tile.child(el().size(2.5, h).fill(c(bar_col)).absolute(0., 0.));
    }
    if pinned {
        tile = tile.child(label("★", 10.5, GOLD).absolute(6., 9.));
    }
    if let Some(al) = top_alert {
        tile = tile.child(alert_icon(&al.severity, 11.5).absolute(name_x, 10.));
        name_x += 15.;
    }
    tile = tile.child(
        mono(key, 11., name_col)
            .w((w - name_x - 82.).max(40.))
            .truncate_fade()
            .absolute(name_x, 9.),
    );

    let unit = if matches!(key, "perf/train" | "perf/rollout") {
        "s"
    } else {
        ""
    };
    let series_map = s.data.series.get(key);

    if !multi {
        let focus_hash = sel_runs
            .first()
            .map(|&ri| id(&s.data.runs[ri]))
            .unwrap_or(s.data.focus.as_str());
        let line = series_map
            .and_then(|m| m.get(focus_hash))
            .map_or(&[][..], Vec::as_slice);
        if let Some(last) = line.last() {
            let mut smooth = line.to_vec();
            let ema = s.ema;
            for i in 1..smooth.len() {
                smooth[i][3] += ema * (smooth[i - 1][3] - smooth[i][3]);
            }
            let mut min_v = f32::INFINITY;
            let mut max_v = f32::NEG_INFINITY;
            for p in line {
                let lo = if p[1].is_finite() { p[1].min(p[3]) } else { p[3] };
                let hi = if p[2].is_finite() { p[2].max(p[3]) } else { p[3] };
                min_v = min_v.min(lo);
                max_v = max_v.max(hi);
            }
            let sw = (w * 0.40).min(126.);
            let mut spark_col = 0x7a8a9e;
            if line.len() > 1 {
                let d = last[3] - line[line.len() - 2][3];
                let delta = if d.abs() >= 1. && d.abs() < 1000. {
                    format!("{d:+.1}")
                } else {
                    format!("{}{}", if d > 0. { "+" } else { "" }, num(d))
                };
                let better = if matches!(prefix(key), "loss" | "perf" | "rnd") {
                    d < 0.
                } else {
                    d > 0.
                };
                let worse = if matches!(prefix(key), "loss" | "perf" | "rnd") {
                    d > 0.
                } else {
                    d < 0.
                };
                spark_col = if better {
                    MINT
                } else if worse {
                    ROSE
                } else {
                    0x7a8a9e
                };
                tile = tile.child(
                    right(
                        format!("{delta}{unit}"),
                        11.,
                        if better {
                            MINT
                        } else if worse {
                            ROSE
                        } else {
                            MUTED
                        },
                        70.,
                    )
                    .absolute(w - 82., 9.),
                );
            }
            let cur_val = sel_runs
                .first()
                .and_then(|&ri| s.value(&s.data.runs[ri], key))
                .unwrap_or(last[3]);
            let val_col = if let Some(al) = top_alert {
                if al.severity == "error" { ROSE } else { GOLD }
            } else {
                WHITE
            };
            let spark_y = (h - 42.).max(26.);
            tile = tile
                .child(mono(format!("{}{unit}", num(cur_val)), 18.5, val_col).absolute(12., (h - 32.).max(30.)))
                .child(spark(&smooth, sw, spark_col).absolute(w - sw - 12., spark_y));
            if min_v.is_finite() && max_v.is_finite() {
                let range_txt = format!("↓{}  ↑{}", num(min_v), num(max_v));
                let base_tip = format!(
                    "{key}: cur {}{unit}  ·  min {}{unit}  ·  max {}{unit}",
                    num(cur_val),
                    num(min_v),
                    num(max_v)
                );
                let full_tip = if let Some(al) = top_alert {
                    format!("{base_tip}  ·  ALERT: {} ({})", al.title, al.detail)
                } else {
                    base_tip
                };
                tile = tile
                    .child(
                        right(range_txt, 9.5, MUTED, (sw + 12.).min(w * 0.56))
                            .absolute(w - (sw + 12.).min(w * 0.56) - 12., (h - 15.).max(52.)),
                    )
                    .help(full_tip);
            }
        } else {
            let txt = if s.wall_loading.as_deref() == Some(s.data.focus.as_str()) {
                "Loading…"
            } else {
                "No samples"
            };
            tile = tile.child(label(txt, 11.5, MUTED).absolute(12., (h - 26.).max(28.)));
            if let Some(al) = top_alert {
                tile = tile.help(format!("{key}  ·  ALERT: {} ({})", al.title, al.detail));
            }
        }
    } else {
        // Multi-run mode: overlaid colored sparklines + per-run colored readouts & alerts
        let mut spark_lines: Vec<(u32, bool, Vec<Sample>)> = Vec::new();
        let mut min_v = f32::INFINITY;
        let mut max_v = f32::NEG_INFINITY;
        let mut tip_parts: Vec<String> = Vec::new();
        let mut rows_data: Vec<(u32, String, bool, Option<&cache::AlertItem>)> = Vec::new();
        for &ri in sel_runs {
            let r = &s.data.runs[ri];
            let rh = id(r);
            let col = s.color(r);
            let is_focus = rh == s.data.focus;
            let raw_line = series_map
                .and_then(|m| m.get(rh))
                .map_or(&[][..], Vec::as_slice);
            if !raw_line.is_empty() {
                let mut smooth = raw_line.to_vec();
                let x_off = s.axis_offset(r, &s.x);
                if x_off > 0.0 {
                    for p in &mut smooth {
                        p[0] += x_off;
                    }
                }
                for p in raw_line {
                    let lo = if p[1].is_finite() { p[1].min(p[3]) } else { p[3] };
                    let hi = if p[2].is_finite() { p[2].max(p[3]) } else { p[3] };
                    min_v = min_v.min(lo);
                    max_v = max_v.max(hi);
                }
                for i in 1..smooth.len() {
                    smooth[i][3] += s.ema * (smooth[i - 1][3] - smooth[i][3]);
                }
                spark_lines.push((col, is_focus, smooth));
            }
            let val_opt = s
                .value(r, key)
                .or_else(|| raw_line.last().map(|p| p[3]));
            let val_s = val_opt
                .map(|v| format!("{}{unit}", num(v)))
                .unwrap_or_else(|| "—".into());
            let al = s.index.metric_alerts.get(&(rh.to_owned(), key.to_owned()));
            let rn = sweeps::run_display(r);
            if let Some(a) = al {
                tip_parts.push(format!("{rn}: {val_s} [⚠ {}]", a.title));
            } else {
                tip_parts.push(format!("{rn}: {val_s}"));
            }
            rows_data.push((col, val_s, is_focus, al));
        }

        tile = tile.child(
            right(format!("{} runs", sel_runs.len()), 9.5, MUTED, 54.).absolute(w - 64., 10.),
        );

        let sw = (w * 0.44).min(132.);
        let left_w = (w - sw - 26.).max(64.);
        let show_cap = if rows_data.len() > 4 { 3 } else { rows_data.len() };
        let row_count = if rows_data.len() > 4 { 4 } else { show_cap.max(1) };
        let avail_y = (h - 28.).max(28.);
        let row_step = (avail_y / row_count as f32).clamp(11.5, 19.);
        let fsize = if row_count <= 2 { 13. } else if row_count == 3 { 11.5 } else { 10.5 };
        for (ri, (col, val_s, is_focus, al)) in rows_data.iter().take(show_cap).enumerate() {
            let ry = 25. + ri as f32 * row_step;
            let vcol = if let Some(a) = al {
                if a.severity == "error" { ROSE } else { GOLD }
            } else if *is_focus {
                WHITE
            } else {
                0xC7D4E3
            };
            tile = tile
                .child(rect(5., 5., *col, 2.5).absolute(12., ry + (fsize * 0.38)))
                .child(
                    mono(val_s, fsize, vcol)
                        .w((left_w - if al.is_some() { 24. } else { 12. }).max(24.))
                        .truncate_fade()
                        .absolute(21., ry),
                );
            if let Some(a) = al {
                tile = tile.child(alert_icon(&a.severity, 9.5).absolute(12. + left_w - 11., ry + 2.));
            }
        }
        if rows_data.len() > 4 {
            let ry = 25. + 3. * row_step;
            tile = tile.child(
                mono(format!("+{} more", rows_data.len() - 3), 9.5, MUTED).absolute(21., ry),
            );
        }

        if !spark_lines.is_empty() {
            let sh = (h - 42.).clamp(24., 36.);
            let sy = (h - sh - 16.).max(24.);
            tile = tile.child(spark_multi(&spark_lines, sw, sh).absolute(w - sw - 10., sy));
        } else {
            tile = tile.child(label("Loading…", 11., MUTED).absolute(w - sw - 6., (h - 30.).max(28.)));
        }
        if min_v.is_finite() && max_v.is_finite() {
            let range_txt = format!("↓{}  ↑{}", num(min_v), num(max_v));
            tile = tile.child(
                right(range_txt, 9.5, MUTED, (sw + 10.).min(w * 0.56))
                    .absolute(w - (sw + 10.).min(w * 0.56) - 10., (h - 15.).max(52.)),
            );
        }
        tile = tile.help(format!("{key}  ·  {}", tip_parts.join("  |  ")));
    }
    let metric = key.to_owned();
    let ctx_metric = key.to_owned();
    let drag_key = key.to_owned();
    let hover_key = key.to_owned();
    let drop_key = key.to_owned();
    tile.key(format!("metric-{key}"))
        .role("button")
        .label(metric.clone())
        .focusable(true)
        .drag_payload(MetricDrag(drag_key))
        .drag_preview_label(key.to_owned())
        .accepts_payload(move |_: &State, p| {
            p.downcast_ref::<MetricDrag>()
                .is_some_and(|d| d.0 != hover_key)
        })
        .on_payload_hover({
            let target = key.to_owned();
            move |s: &mut State, h, _| {
                if h.over() {
                    if s.wall.drag_over.as_deref() != Some(target.as_str()) {
                        s.wall.drag_over = Some(target.clone());
                    }
                } else if s.wall.drag_over.as_deref() == Some(target.as_str()) {
                    s.wall.drag_over = None;
                }
            }
        })
        .on_payload_drop_as(move |s: &mut State, drag: &MetricDrag, _, _| {
            s.wall.drag_over = None;
            if drag.0 == drop_key {
                return;
            }
            let mut full = ordered_keys(s);
            if let (Some(from), Some(to)) = (
                full.iter().position(|k| *k == drag.0),
                full.iter().position(|k| *k == drop_key),
            ) {
                let item = full.remove(from);
                full.insert(to, item);
                let env_k = focused_env(s).to_owned();
                s.wall.set_order(&env_k, full);
                s.save_prefs();
            }
        })
        .on_press(move |s: &mut State| {
            s.pick_metric(metric.clone());
            s.refresh()
        })
        .on_secondary_press(move |s: &mut State, p, _| {
            s.menu = None;
            s.ctx_menu = Some(ContextMenu {
                x: p.x,
                y: p.y,
                target: ContextTarget::Metric(ctx_metric.clone()),
            });
        })
}
fn ordered_keys(s: &State) -> Vec<String> {
    let env_k = focused_env(s);
    let sel_runs = selected_wall_runs(s);
    let mut keys: Vec<String> = if !sel_runs.is_empty() {
        let mut set = BTreeSet::new();
        for &ri in &sel_runs {
            for k in metrics(&s.data.runs[ri]) {
                if s.data.series.contains_key(k) {
                    set.insert(k.to_owned());
                }
            }
        }
        set.into_iter().collect()
    } else {
        s.data.series.keys().cloned().collect()
    };
    let custom_order = s.wall.env_ref(env_k).map(|e| e.order.as_slice()).unwrap_or(&[]);
    keys.sort_by_key(|k| {
        let custom = custom_order.iter().position(|v| v == k);
        let fallback = DEFAULT_ORDER.iter().position(|v| *v == k.as_str());
        let alerting = sel_runs.iter().any(|&ri| {
            s.index
                .metric_alerts
                .contains_key(&(id(&s.data.runs[ri]).to_owned(), k.clone()))
        });
        (
            !alerting,
            !s.wall.is_pinned(env_k, k),
            custom.unwrap_or(usize::MAX),
            fallback.unwrap_or(DEFAULT_ORDER.len()),
        )
    });
    keys
}
fn fmt_uptime(secs: f32) -> String {
    let total = secs.max(0.) as u64;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{h}h {m:02}m")
    } else if m > 0 {
        format!("{m}m {s:02}s")
    } else {
        format!("{s}s")
    }
}
pub fn vitals_strip(s: &State, w: f32) -> El {
    let mut bar = rect(w, 58., 0x0A1016, 0.)
        .child(el().size(w, 1.).fill(c(0x18222E)).absolute(0., 57.));
    let Some(r) = s.data.runs.iter().find(|r| id(r) == s.data.focus) else {
        return bar.child(label("Select or restore a run to view live vitals", 13., MUTED).absolute(16., 20.));
    };
    let env_name = field(r, "env");
    let run_id = field(r, "run_id");
    let box_name = field(r, "box");
    let running = r["status"] == "running";
    let mut x = 16.;
    if running {
        bar = bar.child(live_spinner(10.).absolute(x, 10.));
        x += 16.;
    }
    let env_label = if env_name.is_empty() { "env" } else { env_name };
    let env_up = env_label.to_uppercase();
    let env_w = (env_up.len() as f32 * 6.8 + 14.).max(52.);
    bar = bar.child(
        el().size(env_w, 18.)
            .radius(3.)
            .fill(c(if running { 0x16293B } else { 0x121A23 }))
            .border(1., c(if running { 0x2F4C67 } else { 0x222D38 }))
            .center()
            .help(format!("Environment: {env_label}"))
            .child(mono(&env_up, 9.5, if running { PRIMARY } else { WHITE }))
            .absolute(x, 6.),
    );
    x += env_w + 10.;
    let avail_w = (w - x - 140.).max(120.);
    let run_w = if box_name.is_empty() {
        avail_w
    } else {
        (run_id.len() as f32 * 8.4 + 10.).min(avail_w * 0.62)
    };
    bar = bar.child(
        display(run_id, 14.5, WHITE)
            .w(run_w)
            .truncate_fade()
            .help(format!("Run ID: {run_id}"))
            .absolute(x, 5.),
    );
    if !box_name.is_empty() {
        let bx = x + run_w + 6.;
        let bw = (avail_w - run_w - 14.).max(40.);
        bar = bar
            .child(mono("·", 12., 0x4C5B6E).absolute(bx, 7.))
            .child(
                mono(box_name, 11.5, MUTED)
                    .w(bw)
                    .truncate_fade()
                    .help(format!("Box: {box_name}"))
                    .absolute(bx + 12., 7.),
            );
    }
    if let Some(sev) = s.index.run_alerts.get(&s.data.focus) {
        let run_alert_n = s
            .index
            .alerts
            .iter()
            .filter(|a| a.run_hash == s.data.focus)
            .count()
            .max(1);
        let txt = format!("{run_alert_n} alert{}", if run_alert_n == 1 { "" } else { "s" });
        let txt_col = if sev == "error" { ROSE } else { GOLD };
        bar = bar.child(
            el().size(98., 20.)
                .radius(4.)
                .fill(c(if sev == "error" { 0x2E1519 } else { 0x2A2212 }))
                .border(1., c(if sev == "error" { 0x6B3035 } else { 0x69542F }))
                .hover_fill(c(if sev == "error" { 0x3D1D22 } else { 0x3A2E19 }))
                .help("Active alert on this run — click to inspect Alerts".to_owned())
                .child(alert_icon(sev, 11.).absolute(12., 4.5))
                .child(mono(txt, 10.5, txt_col).absolute(29., 3.5))
                .on_press(|s: &mut State| {
                    s.alerts_open = true;
                    s.boxes_open = false;
                })
                .absolute(w - 114., 5.),
        );
    }

    let score = s.score(r);
    let sps_val = s.value(r, "SPS");
    let sps = sps_val.map(num).unwrap_or_else(|| "—".into());
    let steps_val = r["latest_steps"].as_f64().or_else(|| s.value(r, "steps").map(f64::from));
    let steps = steps_val.map(|v| num(v as f32)).unwrap_or_else(|| "—".into());
    let total_val = r["cfg"]["train.total_timesteps"]
        .as_str()
        .and_then(|v| v.parse::<f64>().ok())
        .or_else(|| r["cfg"]["train.total_timesteps"].as_f64())
        .filter(|v| *v > 0.0);
    let uptime = s
        .value(r, "uptime")
        .map(fmt_uptime)
        .unwrap_or_else(|| "—".into());
    let epoch = s
        .value(r, "epoch")
        .map(|v| format!("{}", v as u64))
        .unwrap_or_else(|| "—".into());

    let y2 = 31.;
    let mut sx = 16.;
    bar = bar
        .child(mono("SCORE", 10., MUTED).absolute(sx, y2 + 4.))
        .child(display(&score, 18., WHITE).absolute(sx + 42., y2 - 2.));
    sx += 42. + (score.len() as f32 * 10.8).max(56.) + 18.;

    if let (Some(cur), Some(tot)) = (steps_val, total_val) {
        let pct = (cur / tot).clamp(0.0, 1.0) as f32;
        let eta = if running {
            sps_val
                .filter(|v| *v > 1.0)
                .filter(|_| tot > cur)
                .map(|rate| fmt_uptime(((tot - cur) / f64::from(rate)) as f32))
        } else {
            None
        };
        let top_txt = if let Some(ref e) = eta {
            format!("{:.1}% ~{e}", pct * 100.0)
        } else if r["status"] == "done" || pct >= 0.999 {
            "DONE".into()
        } else {
            format!("{:.1}%", pct * 100.0)
        };
        let tip = if let Some(ref e) = eta {
            format!("Progress: {} / {} ({:.2}%) · ETA ~{e} at {sps} SPS", num(cur as f32), num(tot as f32), pct * 100.0)
        } else {
            format!("Progress: {} / {} ({:.2}%)", num(cur as f32), num(tot as f32), pct * 100.0)
        };
        let p_w = 188.;
        bar = bar.child(
            el().size(p_w, 22.)
                .help(tip)
                .child(mono("PROGRESS", 10.5, MUTED).absolute(0., 3.))
                .child(mono(&top_txt, 11.5, if running { PRIMARY } else { WHITE }).absolute(62., 2.))
                .child(el().size(p_w - 8., 2.5).radius(1.25).fill(c(HIGHEST)).absolute(0., 18.))
                .child(
                    el().size(((p_w - 8.) * pct).max(if pct > 0.0 { 2.0 } else { 0.0 }), 2.5)
                        .radius(1.25)
                        .fill(c(PRIMARY))
                        .absolute(0., 18.),
                )
                .absolute(sx, y2),
        );
        sx += p_w + 14.;
    }
    for (k, v, col) in [
        ("SPS", sps, PRIMARY),
        ("STEPS", steps, WHITE),
        ("UPTIME", uptime, WHITE),
        ("EPOCH", epoch, MUTED),
    ] {
        let kl = k.len() as f32 * 6.8 + 6.;
        let vl = (v.len() as f32 * 7.8).max(36.);
        if sx + kl + vl > w - 122. {
            break;
        }
        bar = bar
            .child(mono(k, 10.5, MUTED).absolute(sx, y2 + 3.))
            .child(mono(v, 12.5, col).absolute(sx + kl, y2 + 2.));
        sx += kl + vl + 16.;
    }

    let eff_base = s.effective_baseline();
    let is_base = eff_base.as_deref() == Some(s.data.focus.as_str());
    let focus_h = s.data.focus.clone();
    bar = bar.child(
        pill(
            if is_base { "★ Baseline" } else { "Pin Baseline" },
            98.,
            is_base,
        )
        .help(
            if is_base {
                "Pinned as dashed Ghost Baseline on charts — click to unpin"
            } else {
                "Pin this run as a dashed Ghost Baseline on all charts"
            }
            .to_owned(),
        )
        .on_press(move |s: &mut State| s.toggle_baseline(&focus_h))
        .absolute(w - 114., 28.),
    );
    bar
}
pub fn metric_wall_panel(s: &State, runs: &[usize], w: f32, height: f32) -> El {
    let mut view = rect(w, height, BG, 0.)
        .child(display("Metrics", 14.5, WHITE).absolute(16., 9.));
    let mut x = 78.;
    for (i, t) in GROUPS.iter().enumerate() {
        let width = 18. + t.len() as f32 * 7.;
        view = view.child(
            link(t, width, s.wall.filter == i)
                .key(format!("group-{t}"))
                .on_press(move |s: &mut State| s.wall.filter = i)
                .absolute(x, 4.),
        );
        x += width;
    }
    let env_k = focused_env(s).to_owned();
    let has_hidden = s.wall.has_hidden(&env_k);
    let end = if has_hidden { w - 88. } else { w - 8. };
    let search_w = 156.;
    let search_x = (end - 116. - search_w - 8.).max(x + 12.);
    if search_x + search_w <= end - 114. {
        view = view.child(
            text_input(&s.wall.search, TextStyle::new(12., 400.))
                .key("metric-search")
                .size(search_w, 24.)
                .padding(5.)
                .radius(4.)
                .fill(c(SURFACE_LOWEST))
                .border(1., c(EDGE))
                .color(c(WHITE))
                .placeholder("Filter metrics…", c(MUTED))
                .on_edit(|s: &mut State| &mut s.wall.search)
                .absolute(search_x, 7.),
        );
    }
    let env_pin = env_k.clone();
    let env_hide = env_k.clone();
    let env_show = env_k.clone();
    view = view
        .child(
            action(
                if s.wall.is_pinned(&env_k, &s.metric) {
                    "Unpin"
                } else {
                    "Pin"
                },
                52.,
                false,
            )
            .key("pin")
            .on_press(move |s: &mut State| {
                let k = s.metric.clone();
                s.wall.toggle_pin(&env_pin, &k);
                s.save_prefs();
            })
            .absolute(end - 108., 4.),
        )
        .child(
            action(
                if s.wall.is_hidden(&env_k, &s.metric) {
                    "Show"
                } else {
                    "Hide"
                },
                48.,
                false,
            )
            .key("hide")
            .on_press(move |s: &mut State| {
                let k = s.metric.clone();
                s.wall.toggle_hidden(&env_hide, &k);
                s.save_prefs();
            })
            .absolute(end - 56., 4.),
        );
    if has_hidden {
        view = view.child(
            action("Show all", 76., false)
                .on_press(move |s: &mut State| {
                    s.wall.clear_hidden(&env_show);
                    s.save_prefs();
                })
                .absolute(w - 86., 4.),
        );
    }
    let q = s.wall.search.text.trim().to_lowercase();
    let keys: Vec<String> = ordered_keys(s)
        .into_iter()
        .filter(|k| {
            !s.wall.is_hidden(&env_k, k)
                && (s.wall.filter == 0 || prefix(k) == GROUPS[s.wall.filter])
                && (q.is_empty() || k.to_lowercase().contains(&q))
        })
        .collect();
    let cols = 4;
    let inner_w = w.max(200.);
    let width = inner_w / cols as f32;
    let available = (height - 38.).max(40.);
    view = view.child(el().size(w, 1.).fill(c(0x16202B)).absolute(0., 37.));
    if s.data.focus.is_empty() && runs.is_empty() {
        let msg = if !s.selection.hidden.is_empty() {
            "All runs are hidden — click Restore in the sidebar"
        } else {
            "No runs selected"
        };
        return view.child(
            el().size(w, available)
                .center()
                .child(label(msg, 14., MUTED))
                .absolute(0., 38.),
        );
    }
    let sel_runs = selected_wall_runs(s);
    let h = if sel_runs.len() >= 3 {
        (available / 3.).clamp(78., 96.)
    } else {
        (available / 3.).clamp(66., 84.)
    };
    let mut grid = scroll("metric-wall", inner_w, available);
    for chunk in keys.chunks(cols) {
        let mut row = el().size(inner_w, h);
        for (i, key) in chunk.iter().enumerate() {
            let drop_target = s.wall.drag_over.as_deref() == Some(key.as_str());
            let mut cache = s.plots.borrow_mut();
            let slot = cache.tiles.entry(key.clone()).or_default();
            let loading = s.wall_loading.as_deref() == Some(s.data.focus.as_str());
            let mut vals_sig: u64 = 0xcbf29ce484222325u64 ^ (sel_runs.len() as u64);
            let mut alert_sev_rank: u8 = 0;
            for &ri in &sel_runs {
                let r = &s.data.runs[ri];
                let rh = id(r);
                let col = s.color(r);
                let bits = s.value(r, key).map(f32::to_bits).unwrap_or(0);
                let ar: u8 = match s
                    .index
                    .metric_alerts
                    .get(&(rh.to_owned(), key.clone()))
                    .map(|a| a.severity.as_str())
                {
                    Some("error") => 2,
                    Some("warn") => 1,
                    _ => 0,
                };
                alert_sev_rank = alert_sev_rank.max(ar);
                vals_sig = vals_sig.wrapping_mul(0x100000001b3) ^ u64::from(bits) ^ (u64::from(col) << 32) ^ u64::from(ar);
            }
            let spec = (
                s.data.focus.clone(),
                width,
                h,
                s.metric == *key,
                s.wall.is_pinned(&env_k, key),
                s.ema.to_bits(),
                drop_target,
                loading,
                s.metric_gen(key),
                s.index.selected_sig,
                vals_sig,
                alert_sev_rank,
            );
            let cell = slot.get(spec, || {
                tile(s, key, &sel_runs, width, h, drop_target)
            });
            row = row.child(cell.clone().absolute(i as f32 * width, 0.));
        }
        grid = grid.child(row);
    }
    view.child(grid.absolute(0., 38.))
}
