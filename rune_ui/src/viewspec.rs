use super::*;
use serde_json::{Value, json};

pub fn default_spec(env: &str) -> Value {
    let kpis = match env {
        "craftax" => json!([
            { "key": "env/achievement_rate", "label": "ach" },
            { "key": "env/episode_length", "label": "ep_len" },
            { "key": "env/floor_5_troll_mines", "label": "F5" },
            { "key": "env/floor_6_fire_realm", "label": "F6" },
            { "key": "loss/policy", "label": "policy" },
            { "key": "loss/value", "label": "value" },
            { "key": "loss/entropy", "label": "entropy" },
            { "key": "perf/rollout", "label": "rollout", "unit": "s" }
        ]),
        "nethack" => json!([
            { "key": "env/max_depth", "label": "depth" },
            { "key": "env/episode_length", "label": "turns" },
            { "key": "env/episode_return", "label": "return" },
            { "key": "env/buys", "label": "buys" },
            { "key": "loss/policy", "label": "policy" },
            { "key": "loss/value", "label": "value" },
            { "key": "loss/entropy", "label": "entropy" },
            { "key": "perf/rollout", "label": "rollout", "unit": "s" }
        ]),
        _ => json!([
            { "key": "env/episode_return", "label": "return" },
            { "key": "env/episode_length", "label": "ep_len" },
            { "key": "loss/policy", "label": "policy" },
            { "key": "loss/value", "label": "value" },
            { "key": "loss/entropy", "label": "entropy" },
            { "key": "perf/rollout", "label": "rollout", "unit": "s" }
        ]),
    };

    json!({
        "schemaVersion": 2,
        "name": if env.is_empty() { "Global" } else { env },
        "scope": if env.is_empty() { "builtin:global".to_owned() } else { format!("builtin:{env}") },
        "sidebar_metric": "env/score",
        "pages": {
            "home": {
                "type": "col",
                "children": [
                    { "type": "env_strip", "height": "auto" },
                    { "type": "active_fleet", "height": "auto" },
                    { "type": "experiment_dag", "weight": 1.0 }
                ]
            },
            "overview": {
                "type": "col",
                "children": [
                    { "type": "active_fleet", "height": "auto" },
                    { "type": "experiment_dag", "weight": 1.0 }
                ]
            },
            "inspect": {
                "type": "col",
                "children": [
                    { "type": "vitals", "height": 58.0 },
                    { "type": "hero_chart", "weight": 0.50 },
                    { "type": "kpi_strip", "height": 44.0, "metrics": kpis },
                    { "type": "metric_wall", "weight": 0.50 }
                ]
            },
            "curves": {
                "type": "col",
                "children": [
                    { "type": "vitals", "height": 58.0 },
                    { "type": "curves_grid", "weight": 1.0 }
                ]
            },
            "constellation": {
                "type": "constellation"
            },
            "eval": {
                "type": "eval_viewer"
            },
            "checkpoints": {
                "type": "checkpoints_view"
            }
        }
    })
}

fn page_name(s: &State, tab: usize) -> &'static str {
    if s.active_env.is_none() {
        return "home";
    }
    match tab {
        0 => "overview",
        1 => "inspect",
        2 => "curves",
        3 => "constellation",
        4 => "eval",
        _ => "checkpoints",
    }
}

pub fn render_page(
    s: &State,
    tab: usize,
    runs: &[usize],
    layer: &mut Vec<El>,
    w: f32,
    h: f32,
) -> El {
    // Dedicated sweep inspector when a sweep is focused on Inspect tab
    if s.active_env.is_some() && tab == 1 && s.focused_sweep.is_some() {
        return sweeps::leaderboard(
            s,
            s.focused_sweep.as_deref().unwrap_or_default(),
            layer,
            w,
            h,
        );
    }

    let env_name = focused_env(s);
    let fallback = default_spec(env_name);
    let pname = page_name(s, tab);
    let node = s
        .data
        .view_spec
        .as_ref()
        .and_then(|v| {
            if let Some(p) = v["pages"].get(pname).filter(|p| p.is_object()) {
                Some(p)
            } else if pname == "inspect" && v["root"].is_object() {
                Some(&v["root"])
            } else {
                None
            }
        })
        .unwrap_or(&fallback["pages"][pname]);

    let node = if valid_layout(node, 0, &mut 512) { node } else { &fallback["pages"][pname] };
    render_node(s, runs, layer, node, w, h)
}

fn valid_layout(node: &Value, depth: usize, remaining: &mut usize) -> bool {
    if depth >= 16 || *remaining == 0 || !node.is_object() {
        return false;
    }
    *remaining -= 1;
    for key in ["pad", "gap", "height", "width", "weight"] {
        if let Some(n) = node[key].as_f64() {
            if !(0.0..=10000.0).contains(&n) || (key == "weight" && n < 0.001) {
                return false;
            }
        }
    }
    node["children"].as_array().map_or(true, |children| {
        children.iter().all(|child| valid_layout(child, depth + 1, remaining))
    })
}

fn auto_height(s: &State, node: &Value) -> f32 {
    match node["type"].as_str().unwrap_or("") {
        "env_strip" => overview::env_strip_height(s),
        "active_fleet" => overview::active_fleet_height(s),
        "vitals" => 58.,
        "kpi_strip" | "metric_group" => 44.,
        "note" => 34.,
        "divider" => 1.,
        _ => 120.,
    }
}

fn render_node(
    s: &State,
    runs: &[usize],
    layer: &mut Vec<El>,
    node: &Value,
    w: f32,
    h: f32,
) -> El {
    let pad = node["pad"].as_f64().unwrap_or(0.0) as f32;
    let gap = node["gap"].as_f64().unwrap_or(0.0) as f32;
    match node["type"].as_str().unwrap_or("col") {
        "col" => {
            let children = node["children"].as_array().map(Vec::as_slice).unwrap_or(&[]);
            if children.is_empty() {
                return el().size(w, h);
            }
            let iw = (w - pad * 2.).max(0.0);
            let total_gaps = gap * children.len().saturating_sub(1) as f32;
            let kpi_count = children
                .iter()
                .filter(|c| matches!(c["type"].as_str(), Some("kpi_strip" | "metric_group")))
                .count();
            let sel_n = wall::selected_wall_runs(s).len();
            let eff_fixed = |c: &Value| -> Option<f32> {
                let t = c["type"].as_str().unwrap_or("");
                if let Some(fh) = c["height"].as_f64() {
                    let v = fh as f32;
                    if matches!(t, "kpi_strip" | "metric_group") {
                        if sel_n >= 3 {
                            Some(if kpi_count >= 2 { 48.0 } else { 54.0 })
                        } else if sel_n == 2 {
                            Some(if kpi_count >= 2 { 44.0 } else { 50.0 })
                        } else if kpi_count >= 2 {
                            Some(v.min(35.0))
                        } else {
                            Some(v)
                        }
                    } else if t == "note" {
                        Some(v.min(26.0))
                    } else {
                        Some(v)
                    }
                } else if c["height"].as_str() == Some("auto") {
                    Some(auto_height(s, c))
                } else {
                    None
                }
            };
            let fixed: f32 = children.iter().filter_map(&eff_fixed).sum();
            let flex_w: f32 = children
                .iter()
                .filter(|c| eff_fixed(c).is_none())
                .map(|c| c["weight"].as_f64().unwrap_or(1.0) as f32)
                .sum::<f32>()
                .max(1e-4);
            let rem = (h - pad * 2. - total_gaps - fixed).max(0.0);
            let mut out = el().size(w, h);
            let mut y = pad;
            let max_y = (h - pad).max(pad);
            for (idx, c_node) in children.iter().enumerate() {
                let ch = if let Some(fh) = eff_fixed(c_node) {
                    fh.min((max_y - y).max(0.0))
                } else {
                    let wt = c_node["weight"].as_f64().unwrap_or(1.0) as f32;
                    (rem * wt / flex_w).round().min((max_y - y).max(0.0))
                };
                if ch > 0.0 {
                    out = out.child(render_node(s, runs, layer, c_node, iw, ch).absolute(pad, y));
                    y += ch;
                    if idx + 1 < children.len() {
                        y += gap;
                    }
                }
            }
            out
        }
        "row" => {
            let children = node["children"].as_array().map(Vec::as_slice).unwrap_or(&[]);
            if children.is_empty() {
                return el().size(w, h);
            }
            let ih = (h - pad * 2.).max(0.0);
            let total_gaps = gap * children.len().saturating_sub(1) as f32;
            let fixed: f32 = children
                .iter()
                .filter_map(|c| c["width"].as_f64().map(|v| v as f32))
                .sum();
            let flex_w: f32 = children
                .iter()
                .filter(|c| c["width"].is_null())
                .map(|c| c["weight"].as_f64().unwrap_or(1.0) as f32)
                .sum::<f32>()
                .max(1e-4);
            let rem = (w - pad * 2. - total_gaps - fixed).max(0.0);
            let mut out = el().size(w, h);
            let mut x = pad;
            let max_x = (w - pad).max(pad);
            for (i, c_node) in children.iter().enumerate() {
                let cw = if let Some(fw) = c_node["width"].as_f64() {
                    (fw as f32).min((max_x - x).max(0.0))
                } else {
                    let wt = c_node["weight"].as_f64().unwrap_or(1.0) as f32;
                    (rem * wt / flex_w).round().min((max_x - x).max(0.0))
                };
                if cw > 0.0 {
                    out = out.child(render_node(s, runs, layer, c_node, cw, ih).absolute(x, pad));
                    x += cw;
                    if i + 1 < children.len() {
                        x += gap;
                    }
                }
            }
            out
        }
        "env_strip" => overview::render_env_strip(s, w, h),
        "active_fleet" => overview::render_active_fleet(s, w, h),
        "experiment_dag" => overview::render_experiment_dag(s, w, h),
        "vitals" => wall::vitals_strip(s, w),
        "hero_chart" => plots::curves(s, runs, layer, w, h),
        "curves_grid" => plots::curves_grid(s, runs, layer, w, h),
        "metric_wall" => wall::metric_wall_panel(s, runs, w, h),
        "kpi_strip" | "metric_group" => metric_group(s, node, w, h),
        "constellation" => {
            let star_runs = if s.constellation_all_env {
                &s.index.visible
            } else {
                runs
            };
            plots::chart(s, star_runs, layer, w, h)
        }
        "eval_viewer" => eval::evaluation(s, layer, w, h),
        "checkpoints_view" => {
            let refs: Vec<&Value> = runs.iter().map(|&i| &s.data.runs[i]).collect();
            tables::checkpoints(s, &refs, w, h)
        }
        "note" => {
            let txt = node["text"].as_str().unwrap_or("");
            rect(w, h, PANEL, 0.)
                .help(txt.to_owned())
                .child(rect(2.5, (h - 10.).max(8.), PRIMARY, 1.).absolute(12., 5.))
                .child(rule(w, 1.).absolute(0., h - 1.))
                .child(
                    label(txt, 11.5, 0xC4CFDE)
                        .w(w - 32.)
                        .truncate_fade()
                        .absolute(22., (h - 15.) * 0.5),
                )
        }
        "divider" => rule(w, 1.),
        _ => el().size(w, h),
    }
}

fn metric_group(s: &State, node: &Value, w: f32, h: f32) -> El {
    let items = node["metrics"].as_array().map(Vec::as_slice).unwrap_or(&[]);
    let cols = items.len().clamp(1, 10);
    let hairline = 0x17212C;
    let strip_bg = 0x0A1016;
    let mut box_el = rect(w, h, strip_bg, 0.)
        .child(el().size(w, 1.).fill(c(hairline)).absolute(0., 0.))
        .child(el().size(w, 1.).fill(c(hairline)).absolute(0., h - 1.));
    let col_w = w / cols as f32;
    let sel_runs = wall::selected_wall_runs(s);
    let multi = sel_runs.len() >= 2;
    let compact = h <= 36.5;

    for (idx, item) in items.iter().take(10).enumerate() {
        let key = item["key"].as_str().or_else(|| item.as_str()).unwrap_or("");
        if key.is_empty() {
            continue;
        }
        let lbl = item["label"]
            .as_str()
            .unwrap_or_else(|| key.rsplit('/').next().unwrap_or(key));
        let unit = item["unit"].as_str().unwrap_or("");
        let x = idx as f32 * col_w;
        let active = s.metric == key;
        let cw = col_w.max(44.);
        let k_owned = key.to_owned();

        // Collect per-run value + color + alert across all selected runs
        let mut entries: Vec<(&Value, u32, Option<f32>, Option<&cache::AlertItem>)> = Vec::new();
        for &ri in &sel_runs {
            let run = &s.data.runs[ri];
            let rh = id(run);
            let line = s
                .data
                .series
                .get(key)
                .and_then(|m| m.get(rh))
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            let val_opt = s.value(run, key).or_else(|| line.last().map(|p| p[3]));
            let al = s.index.metric_alerts.get(&(rh.to_owned(), key.to_owned()));
            entries.push((run, s.color(run), val_opt, al));
        }

        let top_alert = entries
            .iter()
            .filter_map(|(_, _, _, al)| *al)
            .max_by_key(|al| if al.severity == "error" { 2u8 } else { 1u8 });

        let (cell_bg, hover_bg, accent_col, top_bar) = if let Some(al) = top_alert {
            if al.severity == "error" {
                (0x231316, 0x2E181C, ROSE, Some(ROSE))
            } else {
                (0x201A10, 0x2B2214, GOLD, Some(GOLD))
            }
        } else if active {
            (0x111B26, 0x162230, PRIMARY, Some(PRIMARY))
        } else {
            (strip_bg, 0x101822, WHITE, None)
        };

        let tip = if !multi {
            let val_str = entries
                .first()
                .and_then(|(_, _, v, _)| *v)
                .map(|v| format!("{}{unit}", num(v)))
                .unwrap_or_else(|| "—".into());
            if let Some(al) = top_alert {
                format!("{key}: {val_str}  ·  ALERT: {} ({})  — click to plot", al.title, al.detail)
            } else {
                format!("{key}: {val_str} (click to plot)")
            }
        } else {
            let parts: Vec<String> = entries
                .iter()
                .map(|(r, _, v, al)| {
                    let vs = v.map(|n| format!("{}{unit}", num(n))).unwrap_or_else(|| "—".into());
                    let rn = sweeps::run_display(r);
                    if let Some(a) = al {
                        format!("{rn}: {vs} [⚠ {}]", a.title)
                    } else {
                        format!("{rn}: {vs}")
                    }
                })
                .collect();
            format!("{key}  ·  {}  (click to plot)", parts.join("  |  "))
        };

        let lbl_w = if top_alert.is_some() { cw - 28. } else { cw - 14. };
        let mut cell = el()
            .size(cw, (h - 2.).max(24.))
            .fill(c(cell_bg))
            .hover_fill(c(hover_bg))
            .help(tip)
            .child(
                mono(
                    lbl,
                    if compact || multi { 9.5 } else { 10. },
                    if top_alert.is_some() { accent_col } else { MUTED },
                )
                .w(lbl_w.max(20.))
                .truncate_fade()
                .absolute(8., if compact || multi { 2. } else { 5. }),
            )
            .on_press(move |s: &mut State| {
                s.pick_metric(k_owned.clone());
                s.refresh();
            });

        if !multi {
            let val_str = entries
                .first()
                .and_then(|(_, _, v, _)| *v)
                .map(|v| format!("{}{unit}", num(v)))
                .unwrap_or_else(|| "—".into());
            cell = cell.child(
                mono(val_str, if compact { 12.5 } else { 13.5 }, accent_col)
                    .w((cw - 16.).max(24.))
                    .truncate_fade()
                    .absolute(8., if compact { 15. } else { 19. }),
            );
        } else if entries.len() == 2 {
            for (ei, (run, col, val_opt, al)) in entries.iter().enumerate() {
                let ry = 14. + ei as f32 * 13.5;
                let vs = val_opt
                    .map(|v| format!("{}{unit}", num(v)))
                    .unwrap_or_else(|| "—".into());
                let vcol = if let Some(a) = al {
                    if a.severity == "error" { ROSE } else { GOLD }
                } else if id(run) == s.data.focus {
                    WHITE
                } else {
                    0xC7D4E3
                };
                cell = cell
                    .child(rect(5., 5., *col, 2.5).absolute(8., ry + 4.))
                    .child(
                        mono(vs, 11., vcol)
                            .w((cw - 22.).max(20.))
                            .truncate_fade()
                            .absolute(16., ry),
                    );
            }
        } else {
            // 3+ selected runs: compact 2x2 grid matching Hero curve colors
            let half_w = ((cw - 12.) * 0.5).max(24.);
            for (ei, (run, col, val_opt, al)) in entries.iter().take(4).enumerate() {
                let c_i = ei % 2;
                let r_i = ei / 2;
                let rx = 7. + c_i as f32 * half_w;
                let ry = 15. + r_i as f32 * 14.5;
                let vs = val_opt
                    .map(|v| format!("{}{unit}", num(v)))
                    .unwrap_or_else(|| "—".into());
                let vcol = if let Some(a) = al {
                    if a.severity == "error" { ROSE } else { GOLD }
                } else if id(run) == s.data.focus {
                    WHITE
                } else {
                    0xC7D4E3
                };
                cell = cell
                    .child(rect(4.5, 4.5, *col, 2.25).absolute(rx, ry + 4.))
                    .child(
                        mono(vs, 10.5, vcol)
                            .w((half_w - 9.).max(16.))
                            .truncate_fade()
                            .absolute(rx + 7., ry),
                    );
            }
        }

        if let Some(bar_col) = top_bar {
            cell = cell.child(el().size(cw, 2.).fill(c(bar_col)).absolute(0., 0.));
        }
        if let Some(al) = top_alert {
            let icon_sz = if compact || multi { 10. } else { 11.5 };
            cell = cell.child(
                alert_icon(&al.severity, icon_sz)
                    .absolute(cw - icon_sz - 6., if compact || multi { 3. } else { 6. }),
            );
        }
        if idx > 0 {
            cell = cell.child(el().size(1., (h - 10.).max(14.)).fill(c(hairline)).absolute(0., 4.));
        }
        box_el = box_el.child(cell.absolute(x, 1.));
    }
    box_el
}
