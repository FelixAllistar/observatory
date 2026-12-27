use super::*;

// El clones share Rune's Rc<Shape>. Keep only the last size/settings for each
// plot so live 2s polling never throws away unchanged charts, stars, DAGs, or tiles.
#[derive(Default)]
pub struct PlotCache {
    pub curves: Slot<plots::CurveKey, plots::Curves>,
    pub curve_hi: Slot<(plots::CurveKey, usize), El>,
    pub grid_cells: std::collections::BTreeMap<String, Slot<plots::GridCellKey, plots::GridCell>>,
    pub stars: Slot<plots::StarKey, plots::Stars>,
    pub star_hi: Slot<(plots::StarKey, usize), Option<El>>,
    pub dag: Slot<overview::DagKey, overview::DagGraph>,
    pub dag_edges: Slot<overview::DagEdgeKey, (El, Vec<(f32, f32, String)>)>,
    pub tiles: std::collections::BTreeMap<String, Slot<(String, f32, f32, bool, bool, u32, bool, bool, u64, u64, u64, u8), El>>,
}

pub struct Slot<K, V>(Option<(K, V)>);
impl<K, V> Default for Slot<K, V> {
    fn default() -> Self {
        Self(None)
    }
}
impl<K: PartialEq, V> Slot<K, V> {
    pub fn current(&self) -> Option<&V> {
        self.0.as_ref().map(|p| &p.1)
    }
    pub fn get(&mut self, key: K, build: impl FnOnce() -> V) -> &V {
        if self.0.as_ref().is_none_or(|(old, _)| *old != key) {
            self.0 = Some((key, build()));
        }
        &self.0.as_ref().unwrap().1
    }
}

#[derive(Clone, Debug)]
pub enum SidebarItem {
    Sweep(String),
    Trial(usize),
    Run(usize),
}

#[derive(Clone, Debug)]
pub struct EnvSummary {
    pub name: String,
    pub runs: usize,
    pub active: usize,
    pub best_score: Option<f32>,
    pub exps: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LineageOffset {
    pub steps: f32,
    pub uptime: f32,
    pub epoch: f32,
}

#[derive(Clone, Debug)]
pub struct AlertItem {
    pub key: String,
    pub severity: String, // "error" | "warn" | "info"
    pub title: String,
    pub metric: String,
    pub detail: String,
    pub run_hash: String,
    pub run_id: String,
    pub env: String,
    pub active: bool,
}

#[derive(Default)]
pub struct RunIndex {
    pub visible: Vec<usize>,
    pub selected: Vec<usize>,
    pub visible_sig: u64,
    pub selected_sig: u64,
    pub all_envs: Vec<EnvSummary>,
    pub lineage_offsets: std::collections::BTreeMap<String, LineageOffset>,
    pub alerts: Vec<AlertItem>,
    pub active_alerts: usize,
    pub active_error_alerts: usize,
    pub run_alerts: std::collections::BTreeMap<String, String>,
    pub metric_alerts: std::collections::BTreeMap<(String, String), AlertItem>,
    pub sidebar_items: Vec<SidebarItem>,
    pub sweep_map: std::collections::BTreeMap<String, sweeps::SweepSummary>,
    pub filters: [Vec<String>; 4],
    pub triggers: [std::cell::OnceCell<El>; 4],
    pub sweeps: bool,
    pub active: usize,
    pub hidden: usize,
    pub drops: u64,
    pub metrics: Vec<String>,
    pub axes: Vec<String>,
}
fn fnv_mix(mut h: u64, s: &str) -> u64 {
    for &b in s.as_bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x100000001b3);
    }
    h ^ 0xff
}
impl RunIndex {
    pub fn build(s: &State) -> Self {
        let all = &s.data.runs;
        let mut index = Self::default();
        let mut vis_h = 0xcbf29ce484222325u64;
        let mut sel_h = 0xcbf29ce484222325u64;
        let mut options: [BTreeSet<String>; 4] = Default::default();
        let mut keys = BTreeSet::new();
        let mut config = BTreeSet::new();
        let mut sweep_groups: std::collections::BTreeMap<String, Vec<usize>> = Default::default();
        let mut env_acc: std::collections::BTreeMap<String, EnvSummary> = Default::default();
        for exp in &s.data.experiments {
            let e = field(exp, "env");
            if !e.is_empty() {
                env_acc
                    .entry(e.to_owned())
                    .or_insert_with(|| EnvSummary {
                        name: e.to_owned(),
                        runs: 0,
                        active: 0,
                        best_score: None,
                        exps: 0,
                    })
                    .exps += 1;
            }
        }
        let scope_env = s.active_env.as_deref();
        for (i, r) in all.iter().enumerate() {
            let r_env = field(r, "env");
            if !r_env.is_empty() && !s.selection.hidden.contains(id(r)) {
                let es = env_acc
                    .entry(r_env.to_owned())
                    .or_insert_with(|| EnvSummary {
                        name: r_env.to_owned(),
                        runs: 0,
                        active: 0,
                        best_score: None,
                        exps: 0,
                    });
                es.runs += 1;
                if r["status"] == "running" {
                    es.active += 1;
                }
                if let Some(sc) = s.value(r, "score") {
                    es.best_score = Some(es.best_score.map_or(sc, |b| b.max(sc)));
                }
            }
            if let Some(ae) = scope_env {
                if r_env != ae {
                    continue;
                }
            }
            index.active += usize::from(r["status"] == "running");
            index.hidden += usize::from(s.selection.hidden.contains(id(r)));
            index.drops += r["drops"].as_u64().unwrap_or_default();
            let sw = sweeps::sweep_id(r);
            index.sweeps |= sw.is_some();
            for (opts, k) in options.iter_mut().zip(FILTERS) {
                opts.insert(attr(r, k));
            }
            keys.extend(metrics(r));
            if let Some(cfg) = r["cfg"].as_object() {
                for name in cfg.keys() {
                    let k = format!("cfg.{name}");
                    if !config.contains(&k) && s.value(r, &k).is_some() {
                        config.insert(k);
                    }
                }
            }
            if s.selection.visible_in(r, scope_env) {
                index.visible.push(i);
                vis_h = fnv_mix(vis_h, id(r));
                if !s.selection.excluded.contains(id(r)) {
                    index.selected.push(i);
                    sel_h = fnv_mix(sel_h, id(r));
                }
                if let Some(sw_key) = sw {
                    sweep_groups.entry(sw_key).or_default().push(i);
                }
            }
        }
        let mut all_envs: Vec<EnvSummary> = env_acc.into_values().collect();
        all_envs.sort_by(|a, b| {
            b.active
                .cmp(&a.active)
                .then_with(|| b.runs.cmp(&a.runs))
                .then_with(|| a.name.cmp(&b.name))
        });
        index.all_envs = all_envs;
        index.visible_sig = vis_h;
        index.selected_sig = sel_h;
        let mut emitted_sweeps = BTreeSet::new();
        for (k, idxs) in sweep_groups {
            let summary = sweeps::SweepSummary::build(s, k.clone(), idxs);
            index.sweep_map.insert(k, summary);
        }
        for &i in &index.visible {
            let r = &all[i];
            if let Some(sw_key) = sweeps::sweep_id(r) {
                if emitted_sweeps.insert(sw_key.clone()) {
                    index.sidebar_items.push(SidebarItem::Sweep(sw_key.clone()));
                    if s.expanded_sweeps.contains(&sw_key) {
                        if let Some(sw) = index.sweep_map.get(&sw_key) {
                            for &ti in &sw.runs {
                                index.sidebar_items.push(SidebarItem::Trial(ti));
                            }
                        }
                    }
                }
            } else {
                index.sidebar_items.push(SidebarItem::Run(i));
            }
        }
        index.filters = options.map(|mut set| {
            set.insert(String::new());
            set.into_iter().collect()
        });
        let mut metrics_sorted: Vec<String> = keys.into_iter().map(String::from).collect();
        metrics_sorted.sort_by(|a, b| {
            let rank = |k: &str| match k {
                "env/score" => 0u8,
                "score" => 1,
                _ => 2,
            };
            rank(a)
                .cmp(&rank(b))
                .then_with(|| a.to_ascii_lowercase().cmp(&b.to_ascii_lowercase()))
                .then_with(|| a.cmp(b))
        });
        index.metrics = metrics_sorted;
        let defaults = ["env/score", "uptime", "steps", "epoch", "score"];
        let mut axes_vec: Vec<String> = Vec::new();
        for d in defaults {
            if d != "env/score" || index.metrics.iter().any(|m| m == "env/score") {
                axes_vec.push(d.to_owned());
            }
        }
        for m in &index.metrics {
            if !axes_vec.iter().any(|x| x == m) {
                axes_vec.push(m.clone());
            }
        }
        let mut cfg_sorted: Vec<String> = config.into_iter().collect();
        cfg_sorted.sort_by(|a, b| a.to_ascii_lowercase().cmp(&b.to_ascii_lowercase()));
        for c_k in cfg_sorted {
            if !axes_vec.iter().any(|x| x == &c_k) {
                axes_vec.push(c_k);
            }
        }
        index.axes = axes_vec;
        index.lineage_offsets = compute_lineage_offsets(all, &s.data.experiments);
        let (alerts, active_alerts, active_error_alerts, run_alerts, metric_alerts) =
            evaluate_alerts(s, all);
        index.alerts = alerts;
        index.active_alerts = active_alerts;
        index.active_error_alerts = active_error_alerts;
        index.run_alerts = run_alerts;
        index.metric_alerts = metric_alerts;
        index
    }
}

fn sev_rank(s: &str) -> u8 {
    match s {
        "error" => 2,
        "warn" => 1,
        _ => 0,
    }
}

fn evaluate_alerts(
    s: &State,
    runs: &[Value],
) -> (
    Vec<AlertItem>,
    usize,
    usize,
    std::collections::BTreeMap<String, String>,
    std::collections::BTreeMap<(String, String), AlertItem>,
) {
    let mut alerts: Vec<AlertItem> = Vec::new();
    let mut active_alerts = 0usize;
    let mut active_error_alerts = 0usize;
    let mut run_alerts: std::collections::BTreeMap<String, String> = Default::default();
    let mut metric_alerts: std::collections::BTreeMap<(String, String), AlertItem> =
        Default::default();
    let scope_env = s.active_env.as_deref();

    // Parse ViewSpec IR alert rules (if defined in global/env/run ViewSpec JSON)
    let mut rules: Vec<(String, String, String, String, f32, String, bool)> = Vec::new();
    if let Some(arr) = s
        .data
        .view_spec
        .as_ref()
        .and_then(|v| v["alerts"].as_array())
    {
        for (ri, r) in arr.iter().enumerate() {
            let rid = field(r, "id");
            let label = field(r, "label");
            let metric = field(r, "metric");
            let op = field(r, "op");
            let Some(thr) = r["threshold"].as_f64().map(|v| v as f32) else {
                continue;
            };
            if metric.is_empty() || op.is_empty() {
                continue;
            }
            let sev = match field(r, "severity") {
                "error" => "error",
                "info" => "info",
                _ => "warn",
            };
            let only_active = r["only_active"].as_bool().unwrap_or(true);
            let rule_id = if rid.is_empty() {
                format!("rule_{ri}_{metric}")
            } else {
                rid.to_owned()
            };
            rules.push((
                rule_id,
                if label.is_empty() { metric.to_owned() } else { label.to_owned() },
                metric.to_owned(),
                op.to_owned(),
                thr,
                sev.to_owned(),
                only_active,
            ));
        }
    }

    let mut push_alert = |item: AlertItem| {
        if s.dismissed_alerts.contains(&item.key) {
            return;
        }
        active_alerts += 1;
        if item.severity == "error" {
            active_error_alerts += 1;
        }
        if item.active || item.key.contains(":ir:") || item.severity == "error" {
            run_alerts
                .entry(item.run_hash.clone())
                .and_modify(|cur| {
                    if sev_rank(&item.severity) > sev_rank(cur) {
                        *cur = item.severity.clone();
                    }
                })
                .or_insert_with(|| item.severity.clone());
        }
        if !item.metric.is_empty() && (item.active || item.key.contains(":ir:")) {
            let mk = (item.run_hash.clone(), item.metric.clone());
            metric_alerts
                .entry(mk)
                .and_modify(|cur| {
                    if sev_rank(&item.severity) > sev_rank(&cur.severity) {
                        *cur = item.clone();
                    }
                })
                .or_insert_with(|| item.clone());
        }
        alerts.push(item);
    };

    for r in runs {
        if s.selection.hidden.contains(id(r)) {
            continue;
        }
        let r_env = field(r, "env");
        if let Some(ae) = scope_env {
            if r_env != ae {
                continue;
            }
        }
        let hash = id(r).to_owned();
        let rid = field(r, "run_id").to_owned();
        let is_live = r["status"] == "running";
        let drops = r["drops"].as_u64().unwrap_or(0);
        if is_live && drops > 0 {
            push_alert(AlertItem {
                key: format!("{hash}:drops:{drops}"),
                severity: "error".into(),
                title: format!("{drops} telemetry drop{}", if drops == 1 { "" } else { "s" }),
                metric: "SPS".into(),
                detail: format!("live · {}", field(r, "box")),
                run_hash: hash.clone(),
                run_id: rid.clone(),
                env: r_env.to_owned(),
                active: true,
            });
        }
        if matches!(r["status"].as_str(), Some("nan" | "sig")) {
            let st = field(r, "status");
            push_alert(AlertItem {
                key: format!("{hash}:status:{st}"),
                severity: "warn".into(),
                title: format!("Run ended with {st}"),
                metric: "env/score".into(),
                detail: format!("steps {}", num(r["latest_steps"].as_u64().unwrap_or(0) as f32)),
                run_hash: hash.clone(),
                run_id: rid.clone(),
                env: r_env.to_owned(),
                active: false,
            });
        }
        for (rule_id, lbl, metric, op, thr, sev, only_active) in &rules {
            if *only_active && !is_live {
                continue;
            }
            let Some(val) = s.value(r, metric) else {
                continue;
            };
            let hit = match op.as_str() {
                "<" => val < *thr,
                "<=" => val <= *thr,
                ">" => val > *thr,
                ">=" => val >= *thr,
                _ => false,
            };
            if hit {
                push_alert(AlertItem {
                    key: format!("{hash}:ir:{rule_id}"),
                    severity: sev.clone(),
                    title: lbl.clone(),
                    metric: metric.clone(),
                    detail: format!("{metric} = {} ({op} {})", num(val), num(*thr)),
                    run_hash: hash.clone(),
                    run_id: rid.clone(),
                    env: r_env.to_owned(),
                    active: is_live,
                });
            }
        }
    }
    alerts.sort_by(|a, b| {
        b.active
            .cmp(&a.active)
            .then_with(|| sev_rank(&b.severity).cmp(&sev_rank(&a.severity)))
            .then_with(|| a.run_id.cmp(&b.run_id))
    });
    (alerts, active_alerts, active_error_alerts, run_alerts, metric_alerts)
}

pub fn compute_lineage_offsets(
    runs: &[Value],
    experiments: &[Value],
) -> std::collections::BTreeMap<String, LineageOffset> {
    use std::collections::{BTreeMap, BTreeSet, HashMap};
    let mut by_env_id: HashMap<(&str, &str), usize> = HashMap::new();
    let mut by_id: HashMap<&str, usize> = HashMap::new();
    let mut by_hash: HashMap<&str, usize> = HashMap::new();
    for (i, r) in runs.iter().enumerate() {
        let rid = field(r, "run_id");
        let env = field(r, "env");
        let h = id(r);
        if !rid.is_empty() {
            by_env_id.entry((env, rid)).or_insert(i);
            by_id.entry(rid).or_insert(i);
        }
        if !h.is_empty() {
            by_hash.insert(h, i);
        }
    }
    let resolve_ref = |token: &str, env_hint: &str| -> Option<usize> {
        let tok = token.trim();
        if tok.is_empty() {
            return None;
        }
        if let Some(&idx) = by_hash.get(tok) {
            return Some(idx);
        }
        if !env_hint.is_empty() {
            if let Some(&idx) = by_env_id.get(&(env_hint, tok)) {
                return Some(idx);
            }
        }
        if let Some(&idx) = by_id.get(tok) {
            return Some(idx);
        }
        if tok.len() >= 6 && tok.bytes().all(|b| b.is_ascii_hexdigit()) {
            if let Some(pos) = runs.iter().position(|r| id(r).starts_with(tok)) {
                return Some(pos);
            }
        }
        None
    };

    // Map experiment id -> (parent_exp_id, resolved_run_idx)
    let mut exp_run: HashMap<&str, usize> = HashMap::new();
    let mut run_to_exp_parent: HashMap<usize, &str> = HashMap::new();
    for e in experiments {
        let eid = field(e, "id");
        let rref = field(e, "run");
        let env = field(e, "env");
        if let Some(ri) = resolve_ref(rref, env).or_else(|| resolve_ref(eid, env)) {
            if !eid.is_empty() {
                exp_run.insert(eid, ri);
            }
            let par = field(e, "parent");
            if !par.is_empty() {
                run_to_exp_parent.entry(ri).or_insert(par);
            }
        }
    }

    // Determine direct parent (parent_idx, ckpt_steps) for every fine-tuned run
    let mut direct: Vec<Option<(Option<usize>, Option<f64>)>> = vec![None; runs.len()];
    for (i, r) in runs.iter().enumerate() {
        let Some((parent_tok, ckpt_steps)) = plots::parent_info(r) else {
            continue;
        };
        let env = field(r, "env");
        let mut p_idx = resolve_ref(&parent_tok, env);
        // Fallback: if checkpoint was copied to e.g. `parent_r1_20b.bin`, use experiments.json parent!
        if p_idx.is_none() {
            if let Some(&par_eid) = run_to_exp_parent.get(&i) {
                p_idx = exp_run.get(par_eid).copied();
            }
        }
        if p_idx == Some(i) {
            p_idx = None;
        }
        direct[i] = Some((p_idx, ckpt_steps));
    }

    fn resolve_rec(
        i: usize,
        runs: &[Value],
        direct: &[Option<(Option<usize>, Option<f64>)>],
        memo: &mut Vec<Option<LineageOffset>>,
        visiting: &mut BTreeSet<usize>,
    ) -> LineageOffset {
        if let Some(v) = memo[i] {
            return v;
        }
        let Some((p_opt, ckpt_steps)) = direct[i] else {
            memo[i] = Some(LineageOffset::default());
            return LineageOffset::default();
        };
        if !visiting.insert(i) {
            return LineageOffset::default();
        }
        let off = if let Some(pi) = p_opt {
            let poff = resolve_rec(pi, runs, direct, memo, visiting);
            let pr = &runs[pi];
            let p_steps = pr["latest_steps"].as_f64().unwrap_or(0.0);
            let p_up = pr["latest_uptime"].as_f64().unwrap_or(0.0);
            let p_ep = pr["latest_epoch"].as_f64().unwrap_or(0.0);
            let stage_steps = ckpt_steps.filter(|&v| v > 0.0).unwrap_or(p_steps);
            let frac = if p_steps > 0.0 && stage_steps > 0.0 {
                (stage_steps / p_steps).clamp(0.0, 1.0)
            } else {
                1.0
            };
            LineageOffset {
                steps: poff.steps + stage_steps as f32,
                uptime: poff.uptime + (p_up * frac) as f32,
                epoch: poff.epoch + (p_ep * frac) as f32,
            }
        } else if let Some(cs) = ckpt_steps.filter(|&v| v > 0.0) {
            LineageOffset {
                steps: cs as f32,
                uptime: 0.0,
                epoch: 0.0,
            }
        } else {
            LineageOffset::default()
        };
        visiting.remove(&i);
        memo[i] = Some(off);
        off
    }

    let mut memo: Vec<Option<LineageOffset>> = vec![None; runs.len()];
    let mut visiting = BTreeSet::new();
    let mut out = BTreeMap::new();
    for i in 0..runs.len() {
        let off = resolve_rec(i, runs, &direct, &mut memo, &mut visiting);
        if off.steps > 0.0 || off.uptime > 0.0 || off.epoch > 0.0 {
            out.insert(id(&runs[i]).to_owned(), off);
        }
    }
    out
}

#[test]
fn lineage_offsets_sum_multi_hop_steps_and_uptime() {
    use serde_json::json;
    let runs = vec![
        json!({
            "run_hash": "aaaa1111", "run_id": "base_20b", "env": "craftax",
            "latest_steps": 20_000_000_000u64, "latest_uptime": 40_000.0, "latest_epoch": 10000,
            "cfg": {"base.load_model_path": "None"}
        }),
        json!({
            "run_hash": "bbbb2222", "run_id": "ft1_2b", "env": "craftax",
            "latest_steps": 2_000_000_000u64, "latest_uptime": 4_000.0, "latest_epoch": 1000,
            "cfg": {"base.load_model_path": "/w/parent_base_20b.bin"}
        }),
        json!({
            "run_hash": "cccc3333", "run_id": "ft2_1b", "env": "craftax",
            "latest_steps": 1_000_000_000u64, "latest_uptime": 2_000.0, "latest_epoch": 500,
            "cfg": {"base.load_model_path": "/w/checkpoints/craftax/ft1_2b/0000001000000000.bin"}
        }),
        json!({
            "run_hash": "dddd4444", "run_id": "fresh_scratch", "env": "craftax",
            "latest_steps": 500_000_000u64, "latest_uptime": 1_000.0, "latest_epoch": 250,
            "cfg": {"base.load_model_path": "None"}
        }),
    ];
    let exps = vec![
        json!({"id": "e_base", "env": "craftax", "run": "base_20b", "parent": ""}),
        json!({"id": "e_ft1", "env": "craftax", "run": "ft1_2b", "parent": "e_base"}),
        json!({"id": "e_fresh", "env": "craftax", "run": "fresh_scratch", "parent": "e_ft1"}),
    ];
    let offs = compute_lineage_offsets(&runs, &exps);
    assert!(!offs.contains_key("aaaa1111"));
    // Clean from-scratch run gets NO offset even if it has an experiment parent!
    assert!(!offs.contains_key("dddd4444"));
    // ft1 loaded copied parent_base_20b.bin -> resolved via experiment parent e_base
    let o1 = offs["bbbb2222"];
    assert!((o1.steps - 20e9).abs() < 1e4);
    assert!((o1.uptime - 40_000.0).abs() < 1.0);
    // ft2 loaded 1B (50%) checkpoint of ft1 -> 20B + 1B = 21B steps, 40000 + 2000 = 42000s uptime!
    let o2 = offs["cccc3333"];
    assert!((o2.steps - 21e9).abs() < 1e4);
    assert!((o2.uptime - 42_000.0).abs() < 1.0);
}

#[test]
fn slot_reuses_geometry_until_key_changes() {
    let mut slot = Slot::default();
    assert_eq!(*slot.get(1, || 42), 42);
    assert_eq!(*slot.get(1, || panic!("unexpected rebuild")), 42);
    assert_eq!(*slot.get(2, || 99), 99);
}
