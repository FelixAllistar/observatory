#[cfg(not(target_arch = "wasm32"))]
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
#[cfg(not(target_arch = "wasm32"))]
use std::path::PathBuf;

#[derive(Clone, Default)]
pub struct EnvWallPrefs {
    pub pins: BTreeSet<String>,
    pub hidden: BTreeSet<String>,
    pub order: Vec<String>,
}

#[derive(Default)]
pub struct Prefs {
    pub hidden_runs: BTreeSet<String>,
    pub dismissed_alerts: BTreeSet<String>,
    pub pinned_metrics: BTreeSet<String>,
    pub hidden_metrics: BTreeSet<String>,
    pub env_walls: BTreeMap<String, EnvWallPrefs>,
    pub hide_smoke: Option<bool>,
    pub same_env: Option<bool>,
    pub ema: Option<f32>,
    pub grouped: Option<bool>,
    pub bands: Option<bool>,
    pub metric: Option<String>,
    pub x: Option<String>,
    pub baseline: Option<String>,
    pub cumulative_lineage: Option<bool>,
    pub invert_zoom: Option<bool>,
    pub invert_pan: Option<bool>,
    pub ui_scale: Option<f32>,
    pub metric_order: Vec<String>,
}

#[cfg(not(target_arch = "wasm32"))]
fn path() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("PUF_UI_PREFS") {
        if !p.is_empty() {
            return Some(PathBuf::from(p));
        }
    }
    #[cfg(target_os = "windows")]
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        return Some(PathBuf::from(local).join("Observatory").join("ui.json"));
    }
    if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
        if !xdg.is_empty() {
            return Some(PathBuf::from(xdg).join("puffertel").join("ui.json"));
        }
    }
    std::env::var("HOME")
        .ok()
        .map(|h| PathBuf::from(h).join(".config").join("puffertel").join("ui.json"))
}

#[cfg(not(target_arch = "wasm32"))]
pub fn load() -> Prefs {
    let Some(p) = path() else {
        return Prefs::default();
    };
    let Ok(text) = std::fs::read_to_string(p) else {
        return Prefs::default();
    };
    let Ok(v) = serde_json::from_str::<Value>(&text) else {
        return Prefs::default();
    };
    let set = |k: &str| {
        v[k].as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(String::from)
            .collect()
    };
    let mut env_walls = BTreeMap::new();
    if let Some(map) = v["env_walls"].as_object() {
        for (env_k, ev) in map {
            let set_in = |k: &str| {
                ev[k]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .map(String::from)
                    .collect()
            };
            env_walls.insert(
                env_k.clone(),
                EnvWallPrefs {
                    pins: set_in("pins"),
                    hidden: set_in("hidden"),
                    order: ev["order"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str)
                        .map(String::from)
                        .collect(),
                },
            );
        }
    }
    Prefs {
        hidden_runs: set("hidden_runs"),
        dismissed_alerts: set("dismissed_alerts"),
        pinned_metrics: set("pinned_metrics"),
        hidden_metrics: set("hidden_metrics"),
        env_walls,
        hide_smoke: v["hide_smoke"].as_bool(),
        same_env: v["same_env"].as_bool(),
        ema: v["ema"].as_f64().map(|n| (n as f32).clamp(0.0, 0.99)),
        grouped: v["grouped"].as_bool(),
        bands: v["bands"].as_bool(),
        metric: v["metric"].as_str().map(String::from),
        x: v["x"].as_str().map(String::from),
        baseline: v["baseline"].as_str().filter(|s| !s.is_empty()).map(String::from),
        cumulative_lineage: v["cumulative_lineage"].as_bool(),
        invert_zoom: v["invert_zoom"].as_bool(),
        invert_pan: v["invert_pan"].as_bool(),
        ui_scale: v["ui_scale"].as_f64().map(|n| (n as f32).clamp(1.0, 2.5)),
        metric_order: v["metric_order"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(String::from)
            .collect(),
    }
}

#[cfg(target_arch = "wasm32")]
pub fn load() -> Prefs {
    Prefs::default()
}

#[cfg(not(target_arch = "wasm32"))]
pub fn save(s: &super::State) {
    let Some(p) = path() else {
        return;
    };
    if let Some(parent) = p.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let mut env_walls = serde_json::Map::new();
    for (env_k, ew) in &s.wall.by_env {
        env_walls.insert(
            env_k.clone(),
            json!({
                "pins": ew.pins.iter().collect::<Vec<_>>(),
                "hidden": ew.hidden.iter().collect::<Vec<_>>(),
                "order": ew.order,
            }),
        );
    }
    let payload = json!({
        "hidden_runs": s.selection.hidden.iter().collect::<Vec<_>>(),
        "dismissed_alerts": s.dismissed_alerts.iter().collect::<Vec<_>>(),
        "env_walls": env_walls,
        "hide_smoke": s.selection.hide_smoke,
        "same_env": s.same_env,
        "ema": s.ema,
        "grouped": s.grouped,
        "bands": s.bands,
        "metric": s.preferred_metric,
        "x": s.x,
        "baseline": s.baseline.as_deref().unwrap_or(""),
        "cumulative_lineage": s.cumulative_lineage,
        "invert_zoom": s.invert_zoom,
        "invert_pan": s.invert_pan,
        "ui_scale": s.ui_scale,
    });
    let tmp = p.with_extension("json.tmp");
    if let Ok(bytes) = serde_json::to_vec_pretty(&payload) {
        if std::fs::write(&tmp, bytes).is_ok() {
            let _ = std::fs::rename(&tmp, &p);
        }
    }
}

#[cfg(target_arch = "wasm32")]
pub fn save(_s: &super::State) {}
