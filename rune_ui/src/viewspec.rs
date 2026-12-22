use super::*;
use serde_json::{Value, json};

pub fn default_spec(env: &str) -> Value {
    match env {
        "craftax" => json!({
            "schemaVersion": 1,
            "name": "Craftax",
            "scope": "builtin:craftax",
            "root": {
                "type": "col",
                "children": [
                    { "type": "vitals", "height": 40.0 },
                    { "type": "hero_chart", "weight": 0.44 },
                    {
                        "type": "row",
                        "height": 96.0,
                        "children": [
                            {
                                "type": "metric_group",
                                "title": "Progression",
                                "cols": 3,
                                "metrics": [
                                    { "key": "env/score", "label": "score" },
                                    { "key": "env/achievement_rate", "label": "ach" },
                                    { "key": "env/episode_length", "label": "ep_len" },
                                    { "key": "env/floor_5_troll_mines", "label": "F5" },
                                    { "key": "env/floor_6_fire_realm", "label": "F6" },
                                    { "key": "env/floor_7_ice_realm", "label": "F7" }
                                ]
                            },
                            {
                                "type": "metric_group",
                                "title": "Losses & Perf",
                                "cols": 3,
                                "metrics": [
                                    { "key": "loss/policy", "label": "policy" },
                                    { "key": "loss/value", "label": "value" },
                                    { "key": "loss/entropy", "label": "ent" },
                                    { "key": "perf/rollout", "label": "roll", "unit": "s" },
                                    { "key": "perf/train", "label": "train", "unit": "s" },
                                    { "key": "SPS", "label": "SPS" }
                                ]
                            }
                        ]
                    },
                    { "type": "metric_wall", "weight": 0.56 }
                ]
            }
        }),
        "nethack" => json!({
            "schemaVersion": 1,
            "name": "NetHack",
            "scope": "builtin:nethack",
            "root": {
                "type": "col",
                "children": [
                    { "type": "vitals", "height": 40.0 },
                    { "type": "hero_chart", "weight": 0.44 },
                    {
                        "type": "row",
                        "height": 96.0,
                        "children": [
                            {
                                "type": "metric_group",
                                "title": "Dungeon",
                                "cols": 3,
                                "metrics": [
                                    { "key": "env/score", "label": "score" },
                                    { "key": "env/max_depth", "label": "depth" },
                                    { "key": "env/episode_length", "label": "turns" },
                                    { "key": "env/episode_return", "label": "ret" },
                                    { "key": "env/buys", "label": "buys" },
                                    { "key": "SPS", "label": "SPS" }
                                ]
                            },
                            {
                                "type": "metric_group",
                                "title": "Losses & Perf",
                                "cols": 3,
                                "metrics": [
                                    { "key": "loss/policy", "label": "policy" },
                                    { "key": "loss/value", "label": "value" },
                                    { "key": "loss/entropy", "label": "ent" },
                                    { "key": "perf/rollout", "label": "roll", "unit": "s" },
                                    { "key": "perf/train", "label": "train", "unit": "s" },
                                    { "key": "uptime", "label": "up", "unit": "s" }
                                ]
                            }
                        ]
                    },
                    { "type": "metric_wall", "weight": 0.56 }
                ]
            }
        }),
        _ => json!({
            "schemaVersion": 1,
            "name": "Default",
            "scope": "builtin:global",
            "root": {
                "type": "col",
                "children": [
                    { "type": "vitals", "height": 40.0 },
                    { "type": "hero_chart", "weight": 0.48 },
                    { "type": "metric_wall", "weight": 0.52 }
                ]
            }
        }),
    }
}

pub fn render_overview(
    s: &State,
    runs: &[usize],
    layer: &mut Vec<El>,
    w: f32,
    h: f32,
) -> El {
    let env_name = focused_env(s);
    let fallback;
    let spec = if let Some(v) = s.data.view_spec.as_ref().filter(|v| v["root"].is_object()) {
        v
    } else {
        fallback = default_spec(env_name);
        &fallback
    };
    render_node(s, runs, layer, &spec["root"], w, h)
}

fn render_node(
    s: &State,
    runs: &[usize],
    layer: &mut Vec<El>,
    node: &Value,
    w: f32,
    h: f32,
) -> El {
    match node["type"].as_str().unwrap_or("col") {
        "col" => {
            let children = node["children"].as_array().map(Vec::as_slice).unwrap_or(&[]);
            if children.is_empty() {
                return el().size(w, h);
            }
            let fixed: f32 = children
                .iter()
                .filter_map(|c| c["height"].as_f64().map(|v| v as f32))
                .sum();
            let flex_w: f32 = children
                .iter()
                .filter(|c| c["height"].is_null())
                .map(|c| c["weight"].as_f64().unwrap_or(1.0) as f32)
                .sum::<f32>()
                .max(1e-4);
            let rem = (h - fixed).max(0.0);
            let mut out = el().size(w, h);
            let mut y = 0.0;
            for c_node in children {
                let ch = if let Some(fh) = c_node["height"].as_f64() {
                    (fh as f32).min((h - y).max(0.0))
                } else {
                    let wt = c_node["weight"].as_f64().unwrap_or(1.0) as f32;
                    (rem * wt / flex_w).round().min((h - y).max(0.0))
                };
                if ch > 0.0 {
                    out = out.child(render_node(s, runs, layer, c_node, w, ch).absolute(0., y));
                    y += ch;
                }
            }
            out
        }
        "row" => {
            let children = node["children"].as_array().map(Vec::as_slice).unwrap_or(&[]);
            if children.is_empty() {
                return el().size(w, h);
            }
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
            let rem = (w - fixed).max(0.0);
            let mut out = el().size(w, h);
            let mut x = 0.0;
            for (i, c_node) in children.iter().enumerate() {
                let cw = if let Some(fw) = c_node["width"].as_f64() {
                    (fw as f32).min((w - x).max(0.0))
                } else {
                    let wt = c_node["weight"].as_f64().unwrap_or(1.0) as f32;
                    (rem * wt / flex_w).round().min((w - x).max(0.0))
                };
                if cw > 0.0 {
                    if i > 0 {
                        out = out.child(rule(1., h).absolute(x, 0.));
                    }
                    out = out.child(render_node(s, runs, layer, c_node, cw, h).absolute(x, 0.));
                    x += cw;
                }
            }
            out
        }
        "vitals" => wall::vitals_strip(s, w),
        "hero_chart" => plots::curves(s, runs, layer, w, h),
        "metric_wall" => wall::metric_wall_panel(s, runs, w, h),
        "metric_group" => metric_group(s, node, w, h),
        "note" => {
            let txt = node["text"].as_str().unwrap_or("");
            rect(w, h, PANEL, 0.)
                .child(rule(w, 1.).absolute(0., 0.))
                .child(label(txt, 12.5, MUTED).w(w - 32.).truncate_fade().absolute(16., (h - 16.) * 0.5))
        }
        "divider" => rule(w, 1.),
        _ => el().size(w, h),
    }
}

fn metric_group(s: &State, node: &Value, w: f32, h: f32) -> El {
    let title = node["title"].as_str().unwrap_or("Metrics");
    let cols = node["cols"].as_u64().unwrap_or(3).clamp(1, 6) as usize;
    let items = node["metrics"].as_array().map(Vec::as_slice).unwrap_or(&[]);
    let mut box_el = rect(w, h, PANEL, 0.)
        .child(rule(w, 1.).absolute(0., 0.))
        .child(
            label(title.to_uppercase(), 10.5, MUTED)
                .font(TextStyle::new(10.5, 600.))
                .absolute(16., 8.),
        );
    let body_y = 26.;
    let body_h = (h - body_y - 6.).max(16.);
    let rows_n = items.len().div_ceil(cols).max(1);
    let row_h = (body_h / rows_n as f32).min(30.);
    let col_w = (w - 32.) / cols as f32;
    let focused_run = s.data.runs.iter().find(|r| id(r) == s.data.focus);
    for (idx, item) in items.iter().enumerate() {
        let key = item["key"].as_str().or_else(|| item.as_str()).unwrap_or("");
        if key.is_empty() {
            continue;
        }
        let lbl = item["label"]
            .as_str()
            .unwrap_or_else(|| key.rsplit('/').next().unwrap_or(key));
        let unit = item["unit"].as_str().unwrap_or("");
        let r = idx / cols;
        let col_i = idx % cols;
        let x = 16. + col_i as f32 * col_w;
        let y = body_y + r as f32 * row_h;
        let line = s
            .data
            .series
            .get(key)
            .and_then(|m| m.get(&s.data.focus))
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let val_opt = line
            .last()
            .map(|p| p[3])
            .or_else(|| focused_run.and_then(|run| s.value(run, key)));
        let val_str = val_opt
            .map(|v| format!("{}{unit}", num(v)))
            .unwrap_or_else(|| "—".into());
        let active = s.metric == key;
        let k_owned = key.to_owned();
        let cell = el()
            .size((col_w - 8.).max(40.), row_h)
            .radius(3.)
            .fill(if active { c(RAISED) } else { c(PANEL) })
            .hover_fill(c(RAISED))
            .help(format!("{key}: {val_str} (click to plot)"))
            .child(mono(lbl, 11.5, MUTED).w((col_w * 0.48).max(28.)).truncate_fade().absolute(4., 5.))
            .child(
                right(val_str, 12.5, if active { ICE } else { WHITE }, (col_w * 0.48).max(34.))
                    .absolute((col_w * 0.48).max(30.), 4.),
            )
            .on_press(move |s: &mut State| {
                s.metric = k_owned.clone();
                s.curve_zoom = Default::default();
                s.hover = None;
                s.save_prefs();
                s.refresh();
            });
        box_el = box_el.child(cell.absolute(x, y));
    }
    box_el
}
