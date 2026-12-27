use super::*;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug)]
pub struct DagNode {
    id: String,
    label: String,
    sub: String,
    env: String,
    status: String,
    budget: String,
    metric: String,
    score: Option<f32>,
    active: bool,
    is_external: bool,
    is_best: bool,
    target_sweep: Option<String>,
    target_run: Option<String>,
    rep_run_idx: Option<usize>,
    hypothesis: String,
    toggles: Vec<(String, String)>,
    diff: Vec<(String, String)>,
    result: String,
    notes: Vec<String>,
    col: usize,
    row: usize,
}

#[derive(Clone, Debug)]
pub struct DagEdge {
    from: usize,
    to: usize,
    tag: String,
}

#[derive(Clone, PartialEq, Eq)]
pub struct DagKey {
    runs_gen: u64,
    visible_sig: u64,
    dag_env: String,
    all_lineage: bool,
    exp_len: usize,
}

pub struct DagGraph {
    nodes: Vec<DagNode>,
    edges: Vec<DagEdge>,
    envs: Vec<String>,
    has_experiments: bool,
}

#[derive(Clone, PartialEq)]
pub struct DagEdgeKey {
    dag_key: DagKey,
    zoom_bits: u32,
    pan_x_bits: u32,
    pan_y_bits: u32,
    w: f32,
    h: f32,
}

fn parse_ckpt_parent(raw: &str) -> Option<(String, Option<String>)> {
    let t = raw.trim();
    if t.is_empty() || t.eq_ignore_ascii_case("none") || t.eq_ignore_ascii_case("null") {
        return None;
    }
    let parts: Vec<&str> = t.split(['/', '\\']).filter(|p| !p.is_empty()).collect();
    if parts.is_empty() {
        return None;
    }
    let file = *parts.last()?;
    let stem = file.strip_suffix(".bin").unwrap_or(file);
    if parts.len() >= 2 && !stem.is_empty() && stem.bytes().all(|b| b.is_ascii_digit()) {
        let parent_dir = parts[parts.len() - 2];
        if !parent_dir.is_empty() {
            return Some((parent_dir.to_owned(), Some(stem.to_owned())));
        }
    }
    Some((stem.to_owned(), None))
}

fn short_kv(k: &str, v: &str) -> String {
    let sk = k
        .strip_prefix("train.")
        .or_else(|| k.strip_prefix("env."))
        .or_else(|| k.strip_prefix("policy."))
        .or_else(|| k.strip_prefix("base."))
        .unwrap_or(k);
    let sk = match sk {
        "total_timesteps" => "steps",
        "learning_rate" => "lr",
        "ent_coef" => "ent",
        "anneal_lr" => "anneal_lr",
        "anneal_ent_coef" => "anneal_ent",
        "verb_eps_anneal" => "verb_anneal",
        _ => sk,
    };
    format!("{sk}={}", short(v, 10))
}

fn short_edge_diff(parent: &Value, child: &Value) -> String {
    const KEYS: [(&str, &str); 10] = [
        ("train.learning_rate", "lr"),
        ("train.ent_coef", "ent"),
        ("train.gamma", "γ"),
        ("policy.hidden_size", "h"),
        ("policy.num_layers", "L"),
        ("train.rnd", "rnd"),
        ("train.rnd_arch", "rnd_arch"),
        ("env.pool_share", "pool"),
        ("train.replay_ratio", "rr"),
        ("train.minibatch_size", "mb"),
    ];
    let mut tags = Vec::new();
    for (k, alias) in KEYS {
        let a = field(&parent["cfg"], k);
        let b = field(&child["cfg"], k);
        if !a.is_empty() && !b.is_empty() && a != b {
            let v = b
                .parse::<f64>()
                .ok()
                .filter(|n| n.is_finite())
                .map(|n| {
                    let av = n.abs();
                    if av == 0.0 {
                        "0".into()
                    } else if av < 0.001 || av >= 1e5 {
                        format!("{n:.1e}")
                    } else if av < 1.0 {
                        format!("{n:.3}")
                    } else {
                        num(n as f32)
                    }
                })
                .unwrap_or_else(|| short(b, 8));
            tags.push(format!("{alias}={v}"));
            if tags.len() >= 2 {
                break;
            }
        }
    }
    tags.join(" · ")
}

fn kv_vec(v: &Value) -> Vec<(String, String)> {
    v.as_object()
        .map(|o| {
            o.iter()
                .map(|(k, val)| {
                    let s = val
                        .as_str()
                        .map(str::to_owned)
                        .unwrap_or_else(|| val.to_string());
                    (k.clone(), s)
                })
                .collect()
        })
        .unwrap_or_default()
}

fn build_dag(s: &State) -> DagGraph {
    let mut nodes: Vec<DagNode> = Vec::new();
    let mut id_to_idx: BTreeMap<String, usize> = BTreeMap::new();
    let mut run_id_to_node: BTreeMap<String, usize> = BTreeMap::new();
    let mut run_hash_to_node: BTreeMap<String, usize> = BTreeMap::new();
    let env_filter = s
        .active_env
        .as_deref()
        .unwrap_or(s.dag_env.as_str());

    let mut envs_set: BTreeSet<String> = BTreeSet::new();
    for exp in &s.data.experiments {
        let e = field(exp, "env");
        if !e.is_empty() {
            envs_set.insert(e.to_owned());
        }
    }
    for r in &s.data.runs {
        let e = field(r, "env");
        if !e.is_empty() {
            envs_set.insert(e.to_owned());
        }
    }

    let has_experiments = !s.data.experiments.is_empty();
    let include_lineage = s.dag_all_lineage || !has_experiments;

    // Lookup maps for linking experiments to live/completed runs or sweeps
    let mut run_by_ref: BTreeMap<String, usize> = BTreeMap::new();
    for (i, r) in s.data.runs.iter().enumerate() {
        run_by_ref.insert(id(r).to_owned(), i);
        run_by_ref.insert(field(r, "run_id").to_owned(), i);
    }

    let mut best_by_env: BTreeMap<String, f32> = BTreeMap::new();
    let mut explicit_edges: Vec<(String, String, String)> = Vec::new();

    // 1. Structured Research Experiments (`puffertel exp`) come FIRST so intent, toggles,
    //    and hypotheses own the graph!
    for exp in &s.data.experiments {
        let eid = field(exp, "id");
        let env = field(exp, "env");
        if eid.is_empty() || (!env_filter.is_empty() && env != env_filter) {
            continue;
        }
        let title_s = field(exp, "title");
        let label = if title_s.is_empty() { eid } else { title_s }.to_owned();
        let run_ref = field(exp, "run");
        let hyp = field(exp, "hypothesis").to_owned();
        let par = field(exp, "parent");
        let budget = field(exp, "budget").to_owned();
        let metric = field(exp, "metric").to_owned();
        let result = field(exp, "result").to_owned();
        let toggles = kv_vec(&exp["toggles"]);
        let diff = kv_vec(&exp["diff"]);
        let notes: Vec<String> = exp["notes"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect();

        let mut status = field(exp, "status").to_owned();
        if status.is_empty() {
            status = "planned".into();
        }
        let mut active = status == "active";
        let mut score: Option<f32> = None;
        let mut target_sweep: Option<String> = None;
        let mut target_run: Option<String> = None;
        let mut rep_run_idx: Option<usize> = None;

        let find_run = |tok: &str| -> Option<usize> {
            let t = tok.trim();
            if t.is_empty() {
                return None;
            }
            if let Some(&ri) = run_by_ref.get(t) {
                return Some(ri);
            }
            if t.len() >= 6 && t.bytes().all(|b| b.is_ascii_hexdigit()) {
                if let Some(pos) = s.data.runs.iter().position(|r| id(r).starts_with(t)) {
                    return Some(pos);
                }
            }
            None
        };
        let find_sweep = |tok: &str, env_hint: &str| -> Option<String> {
            let t = tok.trim();
            if t.is_empty() {
                return None;
            }
            if s.index.sweep_map.contains_key(t) {
                return Some(t.to_owned());
            }
            let t_low = t.to_ascii_lowercase();
            // Match by display label or substring/token match within the same env
            let toks: Vec<&str> = t_low
                .split('_')
                .filter(|p| p.len() >= 2 && *p != "sweep")
                .collect();
            let mut best: Option<(usize, String)> = None;
            for (k, sw) in &s.index.sweep_map {
                if !env_hint.is_empty() && sw.env != env_hint {
                    continue;
                }
                let kl = k.to_ascii_lowercase();
                if kl == t_low || sw.label.to_ascii_lowercase() == t_low {
                    return Some(k.clone());
                }
                if !toks.is_empty() && toks.iter().all(|p| kl.contains(p)) {
                    let score = toks.len();
                    if best.as_ref().is_none_or(|(b, _)| score > *b) {
                        best = Some((score, k.clone()));
                    }
                }
            }
            best.map(|(_, k)| k)
        };

        if let Some(sw_k) = find_sweep(run_ref, env)
            .or_else(|| if run_ref.is_empty() { find_sweep(eid, env) } else { None })
        {
            if let Some(sw) = s.index.sweep_map.get(&sw_k) {
                active = sw.active_count > 0;
                score = sw.best_score;
                target_sweep = Some(sw_k);
                rep_run_idx = sw.runs.first().copied();
                if active {
                    status = "live".into();
                }
            }
        }
        if let Some(ri) = find_run(run_ref).or_else(|| if run_ref.is_empty() { find_run(eid) } else { None }) {
            let r = &s.data.runs[ri];
            target_run = Some(id(r).to_owned());
            if target_sweep.is_none() && eid.ends_with("_sweep") {
                if let Some(sw_k) = sweeps::sweep_id(r) {
                    if s.index.sweep_map.contains_key(&sw_k) {
                        target_sweep = Some(sw_k);
                    }
                }
            }
            if target_sweep.is_none() || rep_run_idx.is_none() {
                active = r["status"] == "running";
                score = if !metric.is_empty() {
                    s.value(r, &metric).or_else(|| s.value(r, "score"))
                } else {
                    s.value(r, "score")
                };
                rep_run_idx = Some(ri);
                if active {
                    status = "live".into();
                }
            }
        }
        if let Some(sc) = score {
            best_by_env
                .entry(env.to_owned())
                .and_modify(|v| *v = v.max(sc))
                .or_insert(sc);
        }

        let sub = if let Some(ri) = rep_run_idx {
            let r = &s.data.runs[ri];
            let steps = r["latest_steps"].as_u64().unwrap_or(0);
            format!("{} · {}", num(steps as f32), if active { "live" } else { status.as_str() })
        } else if !budget.is_empty() {
            format!("{status} · {budget}")
        } else {
            status.clone()
        };

        let idx = nodes.len();
        nodes.push(DagNode {
            id: eid.to_owned(),
            label,
            sub,
            env: env.to_owned(),
            status,
            budget,
            metric,
            score,
            active,
            is_external: false,
            is_best: false,
            target_sweep,
            target_run: target_run.clone(),
            rep_run_idx,
            hypothesis: hyp,
            toggles,
            diff: diff.clone(),
            result,
            notes,
            col: 0,
            row: 0,
        });
        id_to_idx.insert(eid.to_owned(), idx);
        if let Some(rh) = target_run {
            run_hash_to_node.insert(rh, idx);
        }
        if !run_ref.is_empty() {
            run_id_to_node.insert(run_ref.to_owned(), idx);
        }
        if !par.is_empty() {
            let edge_tag = if !diff.is_empty() {
                diff.iter()
                    .take(2)
                    .map(|(k, v)| short_kv(k, v))
                    .collect::<Vec<_>>()
                    .join(" · ")
            } else {
                String::new()
            };
            explicit_edges.push((par.to_owned(), eid.to_owned(), edge_tag));
        }
    }

    // 2. Optionally include auto-inferred checkpoint lineage from sweeps & runs
    if include_lineage {
        for (sw_key, sw) in &s.index.sweep_map {
            if !env_filter.is_empty() && sw.env != env_filter {
                continue;
            }
            if id_to_idx.contains_key(sw_key) {
                continue;
            }
            if let Some(sc) = sw.best_score {
                best_by_env
                    .entry(sw.env.clone())
                    .and_modify(|v| *v = v.max(sc))
                    .or_insert(sc);
            }
            let idx = nodes.len();
            let rep = sw.runs.first().copied();
            let sub = if sw.active_count > 0 {
                format!("{} live · {} trials", sw.active_count, sw.runs.len())
            } else if let Some(m) = sw.max_runs {
                format!("{}/{m} trials", sw.runs.len())
            } else {
                format!("{} trials", sw.runs.len())
            };
            nodes.push(DagNode {
                id: format!("sweep:{sw_key}"),
                label: sw.label.clone(),
                sub,
                env: sw.env.clone(),
                status: if sw.active_count > 0 { "live" } else { "done" }.into(),
                budget: String::new(),
                metric: sw.metric_name.clone(),
                score: sw.best_score,
                active: sw.active_count > 0,
                is_external: false,
                is_best: false,
                target_sweep: Some(sw_key.clone()),
                target_run: None,
                rep_run_idx: rep,
                hypothesis: String::new(),
                toggles: Vec::new(),
                diff: Vec::new(),
                result: String::new(),
                notes: Vec::new(),
                col: 0,
                row: 0,
            });
            id_to_idx.insert(format!("sweep:{sw_key}"), idx);
            id_to_idx.insert(sw_key.clone(), idx);
            id_to_idx.insert(sw.label.clone(), idx);
            for &ri in &sw.runs {
                let r = &s.data.runs[ri];
                run_id_to_node.insert(field(r, "run_id").to_owned(), idx);
                run_hash_to_node.insert(id(r).to_owned(), idx);
            }
        }

        for &ri in &s.index.visible {
            let r = &s.data.runs[ri];
            if sweeps::sweep_id(r).is_some() {
                continue;
            }
            let env = field(r, "env");
            if !env_filter.is_empty() && env != env_filter {
                continue;
            }
            let hash = id(r).to_owned();
            if run_hash_to_node.contains_key(&hash) {
                continue;
            }
            let steps = r["latest_steps"].as_u64().unwrap_or(0);
            let active = r["status"] == "running";
            if !active && steps < 1_000_000 {
                continue;
            }
            let sc = s.value(r, "score");
            if let Some(v) = sc {
                best_by_env
                    .entry(env.to_owned())
                    .and_modify(|b| *b = b.max(v))
                    .or_insert(v);
            }
            let rid = field(r, "run_id").to_owned();
            let idx = nodes.len();
            nodes.push(DagNode {
                id: format!("run:{hash}"),
                label: rid.clone(),
                sub: format!(
                    "{} · {}",
                    num(steps as f32),
                    if active { "live" } else { field(r, "status") }
                ),
                env: env.to_owned(),
                status: if active { "live" } else { field(r, "status") }.into(),
                budget: String::new(),
                metric: "env/score".into(),
                score: sc,
                active,
                is_external: false,
                is_best: false,
                target_sweep: None,
                target_run: Some(hash.clone()),
                rep_run_idx: Some(ri),
                hypothesis: String::new(),
                toggles: Vec::new(),
                diff: Vec::new(),
                result: String::new(),
                notes: Vec::new(),
                col: 0,
                row: 0,
            });
            id_to_idx.insert(format!("run:{hash}"), idx);
            run_id_to_node.insert(rid, idx);
            run_hash_to_node.insert(hash, idx);
        }
    }

    for n in &mut nodes {
        if let (Some(sc), Some(&best)) = (n.score, best_by_env.get(&n.env)) {
            if (sc - best).abs() < 1e-4 && best > 0.0 {
                n.is_best = true;
            }
        }
    }

    let mut edges: Vec<DagEdge> = Vec::new();
    let mut seen_edges: BTreeSet<(usize, usize)> = BTreeSet::new();
    for (p_id, c_id, tag) in explicit_edges {
        if let (Some(&pi), Some(&ci)) = (id_to_idx.get(&p_id), id_to_idx.get(&c_id)) {
            if pi != ci && seen_edges.insert((pi, ci)) {
                edges.push(DagEdge { from: pi, to: ci, tag });
            }
        }
    }

    if include_lineage {
        let initial_n = nodes.len();
        for ci in 0..initial_n {
            let Some(ri) = nodes[ci].rep_run_idx else {
                continue;
            };
            let child_run = &s.data.runs[ri];
            let lmp = field(&child_run["cfg"], "base.load_model_path");
            let Some((parent_token, _)) = parse_ckpt_parent(lmp) else {
                continue;
            };
            if parent_token == field(child_run, "run_id") {
                continue;
            }
            let parent_idx = if let Some(&pi) = run_id_to_node
                .get(&parent_token)
                .or_else(|| id_to_idx.get(&parent_token))
            {
                pi
            } else {
                let ext_key = format!("ext:{parent_token}");
                if let Some(&pi) = id_to_idx.get(&ext_key) {
                    pi
                } else {
                    let pi = nodes.len();
                    let child_env = nodes[ci].env.clone();
                    nodes.push(DagNode {
                        id: ext_key.clone(),
                        label: parent_token.clone(),
                        sub: "checkpoint seed".into(),
                        env: child_env,
                        status: "seed".into(),
                        budget: String::new(),
                        metric: String::new(),
                        score: None,
                        active: false,
                        is_external: true,
                        is_best: false,
                        target_sweep: None,
                        target_run: None,
                        rep_run_idx: None,
                        hypothesis: String::new(),
                        toggles: Vec::new(),
                        diff: Vec::new(),
                        result: String::new(),
                        notes: Vec::new(),
                        col: 0,
                        row: 0,
                    });
                    id_to_idx.insert(ext_key, pi);
                    pi
                }
            };
            if parent_idx == ci || !seen_edges.insert((parent_idx, ci)) {
                continue;
            }
            let mut tag_parts = Vec::new();
            if let Some(tnum) = sweeps::sweep_trial_num(&parent_token) {
                tag_parts.push(format!("#{tnum}"));
            }
            if let Some(pri) = nodes[parent_idx].rep_run_idx {
                let diff_s = short_edge_diff(&s.data.runs[pri], child_run);
                if !diff_s.is_empty() {
                    tag_parts.push(diff_s);
                }
            }
            edges.push(DagEdge {
                from: parent_idx,
                to: ci,
                tag: tag_parts.join(" · "),
            });
        }
    }

    // Topological column assignment + barycenter ordering to minimize edge crossings
    let mut in_deg = vec![0usize; nodes.len()];
    let mut out_adj: Vec<Vec<usize>> = vec![vec![]; nodes.len()];
    let mut in_adj: Vec<Vec<usize>> = vec![vec![]; nodes.len()];
    for e in &edges {
        in_deg[e.to] += 1;
        out_adj[e.from].push(e.to);
        in_adj[e.to].push(e.from);
    }
    let mut depth = vec![0usize; nodes.len()];
    let mut q: std::collections::VecDeque<usize> = (0..nodes.len())
        .filter(|&i| in_deg[i] == 0)
        .collect();
    let mut rem_in = in_deg.clone();
    while let Some(u) = q.pop_front() {
        for &v in &out_adj[u] {
            depth[v] = depth[v].max(depth[u] + 1);
            if rem_in[v] > 0 {
                rem_in[v] -= 1;
                if rem_in[v] == 0 {
                    q.push_back(v);
                }
            }
        }
    }
    let mut by_col: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for i in 0..nodes.len() {
        nodes[i].col = depth[i];
        by_col.entry(depth[i]).or_default().push(i);
    }
    let cols_sorted: Vec<usize> = by_col.keys().copied().collect();
    for c_idx in cols_sorted {
        if let Some(col_nodes) = by_col.get_mut(&c_idx) {
            if c_idx == 0 {
                let chain_len = |root: usize| -> usize {
                    let mut best = 0usize;
                    let mut stack = vec![(root, 0usize)];
                    let mut vis = BTreeSet::new();
                    while let Some((u, d)) = stack.pop() {
                        if !vis.insert(u) {
                            continue;
                        }
                        best = best.max(d);
                        for &v in &out_adj[u] {
                            stack.push((v, d + 1));
                        }
                    }
                    best
                };
                col_nodes.sort_by(|&a, &b| {
                    chain_len(b)
                        .cmp(&chain_len(a))
                        .then_with(|| nodes[b].active.cmp(&nodes[a].active))
                        .then_with(|| {
                            nodes[b]
                                .score
                                .unwrap_or(f32::NEG_INFINITY)
                                .total_cmp(&nodes[a].score.unwrap_or(f32::NEG_INFINITY))
                        })
                });
            } else {
                col_nodes.sort_by(|&a, &b| {
                    let bary = |u: usize| -> f32 {
                        let ps = &in_adj[u];
                        if ps.is_empty() {
                            return 1e6;
                        }
                        ps.iter().map(|&p| nodes[p].row as f32).sum::<f32>() / ps.len() as f32
                    };
                    bary(a)
                        .total_cmp(&bary(b))
                        .then_with(|| nodes[a].id.cmp(&nodes[b].id))
                });
            }
            for (r_idx, &ni) in col_nodes.iter().enumerate() {
                nodes[ni].row = r_idx;
            }
        }
    }

    DagGraph {
        nodes,
        edges,
        envs: envs_set.into_iter().collect(),
        has_experiments,
    }
}

fn mini_area_spark(line: &[Sample], w: f32, h: f32, color: u32) -> El {
    if line.len() < 2 {
        return el().size(w, h);
    }
    let (lo, hi) = line
        .iter()
        .fold((f32::INFINITY, f32::NEG_INFINITY), |(a, b), p| {
            (a.min(p[3]), b.max(p[3]))
        });
    let range = (hi - lo).max(hi.abs() * 0.12).max(1e-5);
    let first = line[0][0];
    let span = (line.last().unwrap()[0] - first).max(1e-5);
    let pts: Vec<[f32; 2]> = line
        .iter()
        .map(|p| {
            let x = w * (p[0] - first) / span;
            let y = h * 0.5 - (h * 0.74) * (p[3] - (lo + hi) * 0.5) / range;
            [x, y.clamp(2., h - 2.)]
        })
        .collect();
    let mut tris = Vec::with_capacity(6 * (pts.len() - 1));
    for pair in pts.windows(2) {
        let a = pair[0];
        let b = pair[1];
        tris.extend([a, [a[0], h], b, [a[0], h], [b[0], h], b]);
    }
    let ink = c(color);
    let shape = Shape::new()
        .triangles(tris, [ink.alpha(0.12)])
        .stroke(pts, 1.5, ink);
    canvas(shape.view_box(w, h)).cache().size(w, h)
}

fn fmt_dur(secs: f32) -> String {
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

fn env_kpi_keys(env: &str) -> &'static [(&'static str, &'static str)] {
    match env {
        "craftax" => &[
            ("SCORE", "env/score"),
            ("SPS", "SPS"),
            ("ACH", "env/achievement_rate"),
            ("F5", "env/floor_5_troll_mines"),
            ("F6", "env/floor_6_fire_realm"),
            ("ENT", "loss/entropy"),
        ],
        "nethack" => &[
            ("SCORE", "env/score"),
            ("DEPTH", "env/max_depth"),
            ("SPS", "SPS"),
            ("TURNS", "env/episode_length"),
            ("BUYS", "env/buys"),
            ("ENT", "loss/entropy"),
        ],
        _ => &[
            ("SCORE", "env/score"),
            ("SPS", "SPS"),
            ("EP LEN", "env/episode_length"),
            ("POLICY", "loss/policy"),
            ("VALUE", "loss/value"),
            ("ENT", "loss/entropy"),
        ],
    }
}

struct ActiveCard {
    env: String,
    title: String,
    subtitle: String,
    box_name: String,
    rep_idx: usize,
    target_sweep: Option<String>,
    target_run: Option<String>,
}

fn collect_active(s: &State) -> Vec<ActiveCard> {
    let mut out = Vec::new();
    let mut covered_runs = BTreeSet::new();
    for (sw_key, sw) in &s.index.sweep_map {
        if sw.active_count > 0 {
            let rep = sw
                .runs
                .iter()
                .copied()
                .find(|&i| s.data.runs[i]["status"] == "running")
                .or_else(|| sw.runs.first().copied());
            if let Some(ri) = rep {
                for &ti in &sw.runs {
                    covered_runs.insert(ti);
                }
                let sub = match sw.max_runs {
                    Some(m) => format!("{} live · {}/{m}", sw.active_count, sw.runs.len()),
                    None => format!("{} live · {} trials", sw.active_count, sw.runs.len()),
                };
                out.push(ActiveCard {
                    env: sw.env.clone(),
                    title: sw.label.clone(),
                    subtitle: sub,
                    box_name: sw.box_name.clone(),
                    rep_idx: ri,
                    target_sweep: Some(sw_key.clone()),
                    target_run: None,
                });
            }
        }
    }
    for &ri in &s.index.visible {
        if covered_runs.contains(&ri) {
            continue;
        }
        let r = &s.data.runs[ri];
        if r["status"] == "running" {
            out.push(ActiveCard {
                env: field(r, "env").to_owned(),
                title: field(r, "run_id").to_owned(),
                subtitle: "live".into(),
                box_name: field(r, "box").to_owned(),
                rep_idx: ri,
                target_sweep: None,
                target_run: Some(id(r).to_owned()),
            });
        }
    }
    out
}

pub fn env_strip_height(s: &State) -> f32 {
    if s.index.all_envs.is_empty() { 0. } else { 52. }
}

pub fn render_env_strip(s: &State, w: f32, h: f32) -> El {
    let envs = &s.index.all_envs;
    if envs.is_empty() || h <= 0. {
        return el().size(w, 0.);
    }
    let mut bar = rect(w, h, PANEL, 0.)
        .child(rule(w, 1.).absolute(0., h - 1.))
        .child(
            mono("ENVIRONMENTS", 10.5, MUTED)
                .font(TextStyle::new(10.5, 600.).mono())
                .absolute(16., 18.),
        );
    let mut x = 118.;
    let n = envs.len().min(5);
    let avail = (w - x - 16.).max(180.);
    let cw = ((avail - (n.saturating_sub(1) as f32 * 8.)) / n.max(1) as f32).clamp(180., 280.);
    for es in envs.iter().take(n) {
        let env_owned = es.name.clone();
        let has_live = es.active > 0;
        let sub = format!(
            "{} runs{}{}",
            es.runs,
            if has_live { format!(" · {} live", es.active) } else { String::new() },
            if es.exps > 0 { format!(" · {} exp", es.exps) } else { String::new() }
        );
        let best = es.best_score.map(num).unwrap_or_else(|| "—".into());
        let mut tile = el()
            .size(cw, h - 12.)
            .radius(3.)
            .fill(c(if has_live { 0x101A24 } else { 0x0A1016 }))
            .border(1., c(if has_live { 0x2B445C } else { 0x1A2430 }))
            .hover_fill(c(RAISED))
            .on_press(move |s: &mut State| s.enter_env(&env_owned, None));
        if has_live {
            tile = tile
                .child(el().size(cw - 2., 2.).fill(c(PRIMARY)).absolute(1., 0.))
                .child(rect(5., 5., PRIMARY, 2.5).absolute(10., 10.));
        }
        tile = tile
            .child(
                mono(es.name.to_uppercase(), 11.5, WHITE)
                    .font(TextStyle::new(11.5, 600.).mono())
                    .absolute(if has_live { 20. } else { 10. }, 5.),
            )
            .child(right(format!("best {best}"), 11., GOLD, 86.).absolute(cw - 94., 6.))
            .child(
                mono(sub, 10., MUTED)
                    .w(cw - 20.)
                    .truncate_fade()
                    .absolute(10., 22.),
            );
        bar = bar.child(tile.absolute(x, 6.));
        x += cw + 8.;
    }
    bar
}

pub fn active_fleet_height(s: &State) -> f32 {
    let n = collect_active(s).len();
    if n == 0 {
        38.
    } else if n == 1 {
        104.
    } else {
        let rows = n.min(4).div_ceil(2) as f32;
        28. + rows * 84.
    }
}

pub fn render_active_fleet(s: &State, w: f32, h: f32) -> El {
    let active = collect_active(s);
    if active.is_empty() {
        let mut sota: BTreeMap<String, (f32, String)> = BTreeMap::new();
        for &ri in &s.index.visible {
            let r = &s.data.runs[ri];
            if let Some(sc) = s.value(r, "score") {
                let env = field(r, "env").to_owned();
                let lbl = sweeps::sweep_id(r)
                    .map(|k| sweeps::display_sweep(&k))
                    .unwrap_or_else(|| field(r, "run_id").to_owned());
                sota.entry(env)
                    .and_modify(|e| {
                        if sc > e.0 {
                            *e = (sc, lbl.clone());
                        }
                    })
                    .or_insert((sc, lbl));
            }
        }
        let mut bar = rect(w, h, PANEL, 0.)
            .child(rule(w, 1.).absolute(0., h - 1.))
            .child(mono("FLEET IDLE", 10.5, MUTED).absolute(16., 12.));
        let mut x = 110.;
        for (env, (sc, lbl)) in sota {
            let txt = format!("{} best {} ({})", env.to_uppercase(), num(sc), short(&lbl, 18));
            let cw = txt.len() as f32 * 6.9 + 20.;
            if x + cw > w - 16. {
                break;
            }
            bar = bar
                .child(rule(1., 18.).absolute(x - 10., 10.))
                .child(mono(txt, 11.5, WHITE).absolute(x, 12.));
            x += cw + 12.;
        }
        return bar;
    }

    let shown = active.len().min(4);
    let cols = if shown == 1 { 1 } else { 2 };
    let hdr_h = 28.;
    let body_h = (h - hdr_h).max(72.);
    let rows = shown.div_ceil(cols);
    let row_h = body_h / rows as f32;
    let cw = w / cols as f32;

    let mut band = rect(w, h, BG, 0.)
        .child(rect(w, hdr_h, PANEL, 0.).absolute(0., 0.))
        .child(rule(w, 1.).absolute(0., hdr_h - 1.))
        .child(rule(w, 1.).absolute(0., h - 1.))
        .child(
            mono(format!("ACTIVE FLEET · {} LIVE", active.len()), 10.5, PRIMARY)
                .font(TextStyle::new(10.5, 600.).mono())
                .absolute(16., 7.),
        )
        .child(
            label("Click any live run to inspect", 11., MUTED).absolute(w - 178., 7.),
        );

    for (idx, item) in active.iter().take(shown).enumerate() {
        let r_i = idx / cols;
        let c_i = idx % cols;
        let x = c_i as f32 * cw;
        let y = hdr_h + r_i as f32 * row_h;
        let run = &s.data.runs[item.rep_idx];
        let steps_v = run["latest_steps"].as_f64().unwrap_or(0.0);
        let total_v = run["cfg"]["train.total_timesteps"]
            .as_str()
            .and_then(|v| v.parse::<f64>().ok())
            .or_else(|| run["cfg"]["train.total_timesteps"].as_f64())
            .filter(|v| *v > 0.0);
        let sps_v = s.value(run, "SPS");
        let up_s = s.value(run, "uptime").map(fmt_dur).unwrap_or_else(|| "—".into());
        let env_up = item.env.to_uppercase();
        let env_w = (env_up.len() as f32 * 6.8 + 12.).max(48.);

        let mut cell = rect(cw, row_h, PANEL, 0.).hover_fill(c(RAISED));
        if r_i > 0 {
            cell = cell.child(rule(cw, 1.).absolute(0., 0.));
        }
        if c_i > 0 {
            cell = cell.child(rule(1., row_h).absolute(0., 0.));
        }

        let meta_w = (cw * 0.36).clamp(150., 290.);
        let card_alert = s.index.run_alerts.get(id(run)).map(String::as_str);
        let title_x = 36. + env_w + if card_alert.is_some() { 16. } else { 0. };
        cell = cell
            .child(live_spinner(10.).absolute(14., 10.))
            .child(
                el().size(env_w, 17.)
                    .radius(3.)
                    .fill(c(0x1D3347))
                    .border(1., c(0x375570))
                    .center()
                    .child(mono(&env_up, 9.5, PRIMARY))
                    .absolute(30., 7.),
            );
        if let Some(sev) = card_alert {
            cell = cell.child(
                alert_icon(sev, 11.)
                    .help("Active alert on this run — open Alerts to inspect".to_owned())
                    .absolute(36. + env_w, 9.5),
            );
        }
        cell = cell
            .child(
                mono(&item.title, 12.5, WHITE)
                    .w((cw - title_x - meta_w - 16.).max(80.))
                    .truncate_fade()
                    .absolute(title_x, 8.),
            )
            .child(
                right(
                    format!("{} · {}", item.subtitle, short(&item.box_name, 20)),
                    10.5,
                    MUTED,
                    meta_w,
                )
                .absolute(cw - meta_w - 14., 9.),
            );

        let prog_w = (cw - 206.).max(100.);
        let (pct, prog_txt) = if let Some(tot) = total_v {
            let p = (steps_v / tot).clamp(0.0, 1.0) as f32;
            let eta = sps_v
                .filter(|v| *v > 1.0)
                .filter(|_| tot > steps_v)
                .map(|rate| fmt_dur(((tot - steps_v) / f64::from(rate)) as f32));
            let t = match eta {
                Some(e) => format!("{:.1}% · ~{e} · {up_s}", p * 100.0),
                None => format!("{:.1}% · {up_s}", p * 100.0),
            };
            (p, t)
        } else {
            (0.0, format!("{} steps · {up_s}", num(steps_v as f32)))
        };
        cell = cell
            .child(
                el().size(prog_w, 2.5)
                    .radius(1.25)
                    .fill(c(HIGHEST))
                    .absolute(14., 31.),
            )
            .child(
                el().size((prog_w * pct).max(if pct > 0.0 { 3.0 } else { 0.0 }), 2.5)
                    .radius(1.25)
                    .fill(c(PRIMARY))
                    .absolute(14., 31.),
            )
            .child(right(prog_txt, 10.5, MUTED, 178.).absolute(cw - 192., 26.));

        let spark_w = 94.;
        let kpis = env_kpi_keys(&item.env);
        let kpi_avail = (cw - spark_w - 34.).max(160.);
        let max_kpis = ((kpi_avail / 66.).floor() as usize).clamp(3, kpis.len());
        let kw = kpi_avail / max_kpis as f32;
        for (ki, &(lbl, key)) in kpis.iter().take(max_kpis).enumerate() {
            let val_s = if key == "env/score" {
                s.score(run)
            } else {
                s.value(run, key).map(num).unwrap_or_else(|| "—".into())
            };
            let vcol = if ki == 0 {
                WHITE
            } else if key == "SPS" {
                PRIMARY
            } else {
                0xC7D4E3
            };
            let kx = 14. + ki as f32 * kw;
            cell = cell
                .child(mono(lbl, 9.5, MUTED).absolute(kx, 44.))
                .child(mono(val_s, 13.5, vcol).absolute(kx, 58.));
        }
        let spark_line = s
            .data
            .series
            .get("env/score")
            .or_else(|| s.data.series.get("score"))
            .and_then(|m| m.get(id(run)))
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        cell = cell.child(
            mini_area_spark(spark_line, spark_w, 24., PRIMARY).absolute(cw - spark_w - 14., 49.),
        );

        let sw_t = item.target_sweep.clone();
        let rn_t = item.target_run.clone();
        band = band.child(
            cell.key(format!("active-{idx}"))
                .on_press(move |s: &mut State| {
                    if let Some(ref sw) = sw_t {
                        s.open_sweep(sw);
                    } else if let Some(ref rh) = rn_t {
                        s.select_single_run(rh, true);
                    }
                })
                .absolute(x, y),
        );
    }
    band
}

pub fn render_experiment_dag(s: &State, w: f32, h: f32) -> El {
    let hdr_h = 36.;
    let effective_env = s
        .active_env
        .clone()
        .unwrap_or_else(|| s.dag_env.clone());
    let dag_key = DagKey {
        runs_gen: s.runs_gen,
        visible_sig: s.index.visible_sig,
        dag_env: effective_env,
        all_lineage: s.dag_all_lineage,
        exp_len: s.data.experiments.len(),
    };
    let mut plots_ref = s.plots.borrow_mut();
    let plots = &mut *plots_ref;
    let graph = plots.dag.get(dag_key.clone(), || build_dag(s));
    let nodes = &graph.nodes;
    let edges = &graph.edges;
    let envs = &graph.envs;

    let selected_node = s
        .dag_selected
        .as_deref()
        .and_then(|sid| nodes.iter().find(|n| n.id == sid))
        .cloned();
    let drawer_expanded = selected_node.is_some()
        && (s.dag_drawer_hover || s.dag_drawer_pinned || s.dag_editing);
    let drawer_h = if selected_node.is_some() {
        if drawer_expanded {
            (h * 0.54).clamp(240., 360.)
        } else {
            98.
        }
    } else {
        0.
    };
    let body_h = (h - hdr_h - drawer_h).max(120.);

    let mut panel = rect(w, h, SURFACE_LOWEST, 0.)
        .child(rect(w, hdr_h, PANEL, 0.).absolute(0., 0.))
        .child(rule(w, 1.).absolute(0., hdr_h - 1.))
        .child(
            display("Experiment DAG", 14.5, WHITE)
                .absolute(16., 8.),
        )
        .child(
            mono(
                format!("{} nodes · {} branches", nodes.len(), edges.len()),
                11.,
                MUTED,
            )
            .absolute(140., 11.),
        );

    let mut px = w - 12.;
    if s.dag_zoom != 1.0 || s.dag_pan != [0., 0.] {
        px -= 78.;
        panel = panel.child(
            pill("Reset view", 74., true)
                .on_press(|s: &mut State| {
                    s.dag_zoom = 1.0;
                    s.dag_pan = [0., 0.];
                })
                .absolute(px, 6.),
        );
        px -= 6.;
    }
    if graph.has_experiments {
        px -= 98.;
        panel = panel.child(
            pill(
                if s.dag_all_lineage {
                    "All Lineage"
                } else {
                    "Experiments"
                },
                94.,
                !s.dag_all_lineage,
            )
            .help("Toggle between curated research experiments (`puffertel exp`) and all checkpoint lineage".to_owned())
            .on_press(|s: &mut State| {
                s.dag_all_lineage = !s.dag_all_lineage;
                s.dag_pan = [0., 0.];
            })
            .absolute(px, 6.),
        );
        px -= 10.;
    }
    // Only show DAG env filter pills on Home; inside an environment the DAG is already env-scoped!
    if s.active_env.is_none() {
        let mut pills: Vec<(String, String)> = vec![("All".into(), String::new())];
        for e in envs {
            pills.push((e.clone(), e.clone()));
        }
        for (lbl, val) in pills.into_iter().rev() {
            let pw = (lbl.len() as f32 * 7.0 + 16.).max(40.);
            px -= pw + 4.;
            if px < 280. {
                break;
            }
            let active = s.dag_env == val;
            let v_clone = val.clone();
            panel = panel.child(
                pill(&lbl, pw, active)
                    .on_press(move |s: &mut State| {
                        s.dag_env = v_clone.clone();
                        s.dag_pan = [0., 0.];
                    })
                    .absolute(px, 6.),
            );
        }
    }

    if nodes.is_empty() {
        return panel.child(
            el().size(w, body_h)
                .center()
                .child(label(
                    "No experiments yet — define one with `puffertel exp add <id> --env <env> --set key=val`",
                    13.,
                    MUTED,
                ))
                .absolute(0., hdr_h),
        );
    }

    let zoom = s.dag_zoom.clamp(0.18, 1.75);
    let node_w = 248. * zoom;
    let node_h = 74. * zoom;
    let col_gap = 128. * zoom;
    let row_gap = 12. * zoom;
    let pad_x = 20. + s.dag_pan[0];
    let pad_y = 14. + s.dag_pan[1];
    let pos = |n: &DagNode| -> (f32, f32) {
        (
            pad_x + n.col as f32 * (node_w + col_gap),
            pad_y + n.row as f32 * (node_h + row_gap),
        )
    };

    let edge_key = DagEdgeKey {
        dag_key,
        zoom_bits: zoom.to_bits(),
        pan_x_bits: s.dag_pan[0].to_bits(),
        pan_y_bits: s.dag_pan[1].to_bits(),
        w,
        h: body_h,
    };
    let (edges_canvas, edge_labels) = {
        let (el_ref, lbls_ref) = plots.dag_edges.get(edge_key, || {
            let mut shape = Shape::new();
            let mut edge_labels: Vec<(f32, f32, String)> = Vec::new();
            for e in edges {
                let (ax, ay) = pos(&nodes[e.from]);
                let (bx, by) = pos(&nodes[e.to]);
                let p0 = [ax + node_w, ay + node_h * 0.5];
                let p3 = [bx, by + node_h * 0.5];
                if p0[0].max(p3[0]) < -20.
                    || p0[0].min(p3[0]) > w + 20.
                    || p0[1].max(p3[1]) < -20.
                    || p0[1].min(p3[1]) > body_h + 20.
                {
                    continue;
                }
                let mid_x = (p0[0] + p3[0]) * 0.5;
                let col = if nodes[e.to].active {
                    c(MINT).alpha(0.70)
                } else if nodes[e.to].is_best {
                    c(GOLD).alpha(0.68)
                } else {
                    c(0x3B495C).alpha(0.55)
                };
                let stroke = if nodes[e.to].active || nodes[e.to].is_best {
                    (1.5 * zoom.sqrt()).clamp(0.85, 1.8)
                } else {
                    (1.2 * zoom.sqrt()).clamp(0.7, 1.4)
                };
                let mut prev = p0;
                for si in 1..=12 {
                    let t = si as f32 / 12.0;
                    let mt = 1.0 - t;
                    let x = mt * mt * mt * p0[0]
                        + 3.0 * mt * mt * t * mid_x
                        + 3.0 * mt * t * t * mid_x
                        + t * t * t * p3[0];
                    let y = mt * mt * mt * p0[1]
                        + 3.0 * mt * mt * t * p0[1]
                        + 3.0 * mt * t * t * p3[1]
                        + t * t * t * p3[1];
                    let cur = [x, y];
                    shape = shape.segment(prev, cur, stroke, rune::LineCap::Round, col);
                    prev = cur;
                }
                let aw = 5.0 * zoom.clamp(0.35, 1.15);
                let ah = 3.0 * zoom.clamp(0.35, 1.15);
                shape = shape
                    .segment(p3, [p3[0] - aw, p3[1] - ah], stroke, rune::LineCap::Round, col)
                    .segment(p3, [p3[0] - aw, p3[1] + ah], stroke, rune::LineCap::Round, col);
                if !e.tag.is_empty() && zoom >= 0.72 {
                    let t = 0.56_f32;
                    let mt = 1.0 - t;
                    let lx = mt * mt * mt * p0[0]
                        + 3.0 * mt * mt * t * mid_x
                        + 3.0 * mt * t * t * mid_x
                        + t * t * t * p3[0];
                    let ly = mt * mt * mt * p0[1]
                        + 3.0 * mt * mt * t * p0[1]
                        + 3.0 * mt * t * t * p3[1]
                        + t * t * t * p3[1];
                    edge_labels.push((lx, ly - 8.5, e.tag.clone()));
                }
            }
            (
                canvas(shape.view_box(w, body_h)).cache().size(w, body_h),
                edge_labels,
            )
        });
        (el_ref.clone(), lbls_ref.clone())
    };

    let mut stage = el()
        .key("dag-stage")
        .size(w, body_h)
        .clip_rounded(0.)
        .child(edges_canvas)
        .on_wheel(|s: &mut State, ev, tx| {
            if let Some(dx) = wheel_hpan_px(s, &ev) {
                s.dag_pan[0] += dx * 0.8;
                tx.instant();
                return true;
            }
            let delta = wheel_zoom_steps(s, &ev);
            if delta == 0.0 {
                return false;
            }
            let old_z = s.dag_zoom.clamp(0.18, 1.75);
            let new_z = (old_z * 1.18_f32.powf(delta)).clamp(0.18, 1.75);
            let ratio = new_z / old_z;
            s.dag_pan[0] = (ev.x - 20.) - ((ev.x - 20.) - s.dag_pan[0]) * ratio;
            s.dag_pan[1] = (ev.y - 14.) - ((ev.y - 14.) - s.dag_pan[1]) * ratio;
            s.dag_zoom = new_z;
            tx.instant();
            true
        })
        .on_drag(|s: &mut State, d, tx| {
            if d.phase == rune::Phase::Down {
                s.dag_drag_start = Some(s.dag_pan);
                return;
            }
            if d.phase == rune::Phase::Up || d.cancelled {
                s.dag_drag_start = None;
                return;
            }
            if let Some(orig) = s.dag_drag_start {
                s.dag_pan = [orig[0] + (d.x - d.start_x), orig[1] + (d.y - d.start_y)];
                tx.instant();
            }
        })
        .on_double_press(|s: &mut State| {
            s.dag_zoom = 1.0;
            s.dag_pan = [0., 0.];
        });

    for (lx, ly, tag) in edge_labels {
        if lx < -60. || lx > w + 60. || ly < -20. || ly > body_h + 20. {
            continue;
        }
        let tw = (tag.len() as f32 * 5.8 + 14.).min(col_gap + 28.);
        stage = stage.child(
            el().size(tw, 17.)
                .radius(3.)
                .fill(c(BG).alpha(0.95))
                .border(1., c(EDGE))
                .center()
                .child(mono(short(&tag, 22), 9.5, MUTED))
                .absolute(lx - tw * 0.5, ly),
        );
    }

    for (i, n) in nodes.iter().enumerate() {
        let (nx, ny) = pos(n);
        if nx + node_w < -20. || nx > w + 20. || ny + node_h < -20. || ny > body_h + 20. {
            continue;
        }
        let is_sel = s.dag_selected.as_deref() == Some(n.id.as_str());
        let border_col = if is_sel {
            PRIMARY
        } else if n.active {
            0x375570
        } else if n.is_best {
            0x6E562E
        } else if n.is_external {
            0x151E28
        } else {
            0x1B2633
        };
        let bg_col = if is_sel {
            0x162230
        } else if n.active {
            0x111C28
        } else if n.is_best {
            0x121922
        } else if n.is_external {
            0x080D13
        } else {
            0x0B1219
        };
        let accent_bar = if n.active {
            Some(PRIMARY)
        } else if n.is_best {
            Some(GOLD)
        } else if is_sel {
            Some(PRIMARY)
        } else {
            None
        };
        let right_txt = n
            .score
            .map(num)
            .unwrap_or_else(|| n.status.to_uppercase());
        let right_col = if n.is_best {
            GOLD
        } else if n.active {
            PRIMARY
        } else if n.score.is_some() {
            WHITE
        } else {
            MUTED
        };

        let badge_w = (right_txt.len() as f32 * 6.5 + 8.).clamp(42., 72.);

        // Line 2: hypothesis or sub-info
        let mid_txt = if !n.hypothesis.is_empty() {
            n.hypothesis.as_str()
        } else {
            n.sub.as_str()
        };

        // Line 3: toggle chips (diff overrides first, else toggles, else env/sub)
        let chips_src = if !n.diff.is_empty() {
            &n.diff
        } else {
            &n.toggles
        };
        let chips_line = if !chips_src.is_empty() {
            chips_src
                .iter()
                .take(3)
                .map(|(k, v)| short_kv(k, v))
                .collect::<Vec<_>>()
                .join("  ·  ")
        } else if !n.hypothesis.is_empty() {
            n.sub.clone()
        } else {
            n.env.clone()
        };

        let mut box_el = el()
            .key(format!("dag-n-{i}"))
            .size(node_w, node_h)
            .radius((4. * zoom).clamp(2., 5.))
            .fill(c(bg_col))
            .border(if is_sel { 1.5 } else { 1. }, c(border_col))
            .hover_fill(c(RAISED))
            .help(format!("{} ({}) — double-click to inspect", n.label, n.status));
        if zoom >= 0.28 {
            let tx = if n.active && zoom >= 0.40 {
                24. * zoom.min(1.0)
            } else {
                (11. * zoom).max(5.)
            };
            let bw = if zoom >= 0.42 {
                (badge_w * zoom.min(1.0)).clamp(24., 72.)
            } else {
                0.
            };
            let tw = (node_w - tx - bw - (10. * zoom).max(4.)).max(16.);
            box_el = box_el.child(
                mono(
                    &n.label,
                    (11.5 * zoom).clamp(7.5, 13.5),
                    if n.is_external { MUTED } else { WHITE },
                )
                .w(tw)
                .truncate_fade()
                .absolute(tx, (8. * zoom).max(3.)),
            );
            if zoom >= 0.42 {
                box_el = box_el.child(
                    right(
                        right_txt,
                        (10.5 * zoom).clamp(7.5, 12.5),
                        right_col,
                        bw,
                    )
                    .absolute(node_w - bw - (10. * zoom).max(4.), (9. * zoom).max(3.)),
                );
            }
        }
        if zoom >= 0.46 {
            box_el = box_el.child(
                label(mid_txt, (10. * zoom).clamp(8., 11.5), MUTED)
                    .w((node_w - 22. * zoom.min(1.0)).max(24.))
                    .truncate_fade()
                    .absolute(11. * zoom.min(1.0), 28. * zoom),
            );
        }
        if zoom >= 0.54 {
            box_el = box_el.child(
                mono(
                    chips_line,
                    (9.5 * zoom).clamp(7.5, 11.),
                    if !chips_src.is_empty() { ICE } else { MUTED },
                )
                .w((node_w - 22. * zoom.min(1.0)).max(24.))
                .truncate_fade()
                .absolute(11. * zoom.min(1.0), 49. * zoom),
            );
        }
        if let Some(bar_col) = accent_bar {
            box_el = box_el.child(
                el().size((2.5 * zoom.sqrt()).max(1.8), (node_h - (8. * zoom).max(2.)).max(4.))
                    .radius(1.)
                    .fill(c(bar_col))
                    .absolute(1., (4. * zoom).max(1.)),
            );
        }
        if n.active && zoom >= 0.40 {
            box_el = box_el.child(live_spinner((10. * zoom).clamp(7., 12.)).absolute(8. * zoom.min(1.0), 10. * zoom));
        }

        let nid = n.id.clone();
        let sw_t = n.target_sweep.clone();
        let rn_t = n.target_run.clone();
        box_el = box_el
            .on_press(move |s: &mut State| {
                if s.dag_selected.as_deref() != Some(nid.as_str()) {
                    s.dag_editing = false;
                    s.dag_edit_msg.clear();
                }
                s.dag_selected = Some(nid.clone());
            })
            .on_double_press(move |s: &mut State| {
                if let Some(ref sw) = sw_t {
                    s.open_sweep(sw);
                } else if let Some(ref rh) = rn_t {
                    s.select_single_run(rh, true);
                }
            });
        stage = stage.child(box_el.absolute(nx, ny));
    }

    panel = panel.child(stage.absolute(0., hdr_h));

    // Experiment Journal Detail Drawer (auto-expands on hover or Edit/Pin; supports Copy, Edit, and Add Note)
    if let Some(sel) = selected_node {
        let dy = hdr_h + body_h;
        let can_edit = !sel.is_external && !sel.id.starts_with("run:") && !sel.id.starts_with("sweep:");
        let mut drawer = rect(w, drawer_h, PANEL, 0.)
            .key("dag-drawer")
            .on_hover_change(|s: &mut State, on, tx| {
                if s.dag_drawer_hover != on {
                    s.dag_drawer_hover = on;
                    tx.instant();
                }
            })
            .child(rule(w, 1.).absolute(0., 0.))
            .child(
                mono(&sel.label, 13., WHITE)
                    .font(TextStyle::new(13., 600.).mono())
                    .w((w - 490.).max(140.))
                    .truncate_fade()
                    .absolute(16., 10.),
            )
            .child(
                mono(
                    format!(
                        "{}  ·  {}  ·  {}{}",
                        sel.env.to_uppercase(),
                        sel.status,
                        if sel.budget.is_empty() {
                            sel.sub.as_str()
                        } else {
                            sel.budget.as_str()
                        },
                        if sel.metric.is_empty() {
                            String::new()
                        } else {
                            format!("  ·  target {}", sel.metric)
                        }
                    ),
                    11.,
                    MUTED,
                )
                .w((w - 490.).max(140.))
                .truncate_fade()
                .absolute(16., 28.),
            );

        // Right-side action buttons
        let mut ax = w - 14.;
        ax -= 54.;
        drawer = drawer.child(
            pill("Close", 54., false)
                .on_press(|s: &mut State| {
                    s.dag_selected = None;
                    s.dag_drawer_hover = false;
                    s.dag_drawer_pinned = false;
                    s.dag_editing = false;
                })
                .absolute(ax, 10.),
        );
        ax -= 6.;
        ax -= 58.;
        drawer = drawer.child(
            pill(if s.dag_drawer_pinned { "Pinned" } else { "Pin" }, 58., s.dag_drawer_pinned)
                .help("Keep journal drawer expanded while scrolling".to_owned())
                .on_press(|s: &mut State| s.dag_drawer_pinned = !s.dag_drawer_pinned)
                .absolute(ax, 10.),
        );
        ax -= 6.;
        let branch_cmd = format!(
            "puffertel exp branch <new_id> --from {} --set key=val --hypothesis \"...\"",
            sel.id
        );
        ax -= 96.;
        drawer = drawer.child(
            pill("Copy Branch", 96., false)
                .help(branch_cmd.clone())
                .on_press(move |s: &mut State, tx: &mut rune::Tx| {
                    tx.copy(branch_cmd.clone());
                    s.notice = "Copied branch CLI command".into();
                })
                .absolute(ax, 10.),
        );
        ax -= 6.;
        let mut full_md = format!("# {} ({})\nStatus: {}\n", sel.label, sel.env, sel.status);
        if !sel.hypothesis.is_empty() {
            full_md.push_str(&format!("Hypothesis: {}\n", sel.hypothesis));
        }
        if !sel.result.is_empty() {
            full_md.push_str(&format!("Result: {}\n", sel.result));
        }
        if !sel.toggles.is_empty() {
            let t_s = sel
                .toggles
                .iter()
                .map(|(k, v)| format!("{k}={v}"))
                .collect::<Vec<_>>()
                .join(", ");
            full_md.push_str(&format!("Toggles: {t_s}\n"));
        }
        for note in &sel.notes {
            full_md.push_str(&format!("- {note}\n"));
        }
        ax -= 60.;
        drawer = drawer.child(
            pill("Copy", 60., false)
                .help("Copy full journal text (hypothesis, result, toggles, notes)".to_owned())
                .on_press(move |s: &mut State, tx: &mut rune::Tx| {
                    tx.copy(full_md.clone());
                    s.notice = "Copied experiment journal".into();
                })
                .absolute(ax, 10.),
        );
        if can_edit {
            ax -= 6.;
            let e_id = sel.id.clone();
            let e_hyp = sel.hypothesis.clone();
            let e_res = sel.result.clone();
            let e_st = sel.status.clone();
            ax -= 86.;
            drawer = drawer.child(
                pill(if s.dag_editing { "Cancel Edit" } else { "Edit / Note" }, 86., s.dag_editing)
                    .on_press(move |s: &mut State| {
                        if s.dag_editing {
                            s.dag_editing = false;
                            s.dag_edit_msg.clear();
                        } else {
                            s.dag_editing = true;
                            s.dag_drawer_pinned = true;
                            s.dag_edit_id = e_id.clone();
                            s.dag_edit_hyp = TextEdit::new(&e_hyp);
                            s.dag_edit_res = TextEdit::new(&e_res);
                            s.dag_edit_status = e_st.clone();
                            s.dag_edit_note = TextEdit::new("");
                            s.dag_edit_msg.clear();
                        }
                    })
                    .absolute(ax, 10.),
            );
        }
        if let Some(ref rh) = sel.target_run {
            ax -= 6.;
            let rh_c = rh.clone();
            ax -= 92.;
            drawer = drawer.child(
                pill("Inspect →", 92., true)
                    .on_press(move |s: &mut State| {
                        s.select_single_run(&rh_c, true);
                    })
                    .absolute(ax, 10.),
            );
        }
        if let Some(ref sw) = sel.target_sweep {
            ax -= 6.;
            let sw_c = sw.clone();
            let lbl = if sel.target_run.is_some() { "Sweep →" } else { "Inspect →" };
            let bw = if sel.target_run.is_some() { 82. } else { 92. };
            ax -= bw;
            drawer = drawer.child(
                pill(lbl, bw, sel.target_run.is_none())
                    .on_press(move |s: &mut State| {
                        s.open_sweep(&sw_c);
                    })
                    .absolute(ax, 10.),
            );
        }

        if !drawer_expanded {
            // Compact preview (hover drawer to auto-expand full journal)
            let hyp_line = if !sel.hypothesis.is_empty() {
                sel.hypothesis.clone()
            } else if !sel.result.is_empty() {
                sel.result.clone()
            } else {
                "No hypothesis recorded yet — hover to expand or click Edit / Note".into()
            };
            drawer = drawer.child(
                label(hyp_line, 12., 0xc4cfde)
                    .w(w - 132.)
                    .truncate_fade()
                    .absolute(16., 49.),
            );
            let tog_line = if !sel.toggles.is_empty() {
                sel.toggles
                    .iter()
                    .map(|(k, v)| format!("{k}={v}"))
                    .collect::<Vec<_>>()
                    .join("   ")
            } else if !sel.notes.is_empty() {
                format!("{} note(s) · {}", sel.notes.len(), sel.notes.last().cloned().unwrap_or_default())
            } else {
                String::new()
            };
            if !tog_line.is_empty() {
                drawer = drawer.child(
                    mono(tog_line, 11., ICE)
                        .w(w - 140.)
                        .truncate_fade()
                        .absolute(16., 71.),
                );
            }
            drawer = drawer.child(
                right("Hover to expand ▴", 10., MUTED, 118.).absolute(w - 132., 72.),
            );
        } else if s.dag_editing {
            // Inline Editor for Hypothesis, Result, Status, and New Journal Note
            let field_w = (w - 136.).max(240.);
            let dag_input = |val: &TextEdit,
                             key: &str,
                             ph: &str,
                             get: fn(&mut State) -> &mut TextEdit| {
                text_input(val, TextStyle::new(12., 400.))
                    .key(key)
                    .size(field_w, 26.)
                    .padding(6.)
                    .radius(4.)
                    .fill(c(SURFACE_LOWEST))
                    .border(1., c(EDGE))
                    .color(c(WHITE))
                    .placeholder(ph, c(MUTED))
                    .on_edit(get)
            };
            let mut body = el().size(w, drawer_h - 48.);
            body = body
                .child(mono("STATUS", 10., MUTED).absolute(16., 6.))
                .child(mono("HYPOTHESIS", 10., MUTED).absolute(16., 38.))
                .child(
                    dag_input(&s.dag_edit_hyp, "dag-hyp", "What are you testing and why?", |s| &mut s.dag_edit_hyp)
                        .absolute(114., 30.),
                )
                .child(mono("RESULT", 10., MUTED).absolute(16., 76.))
                .child(
                    dag_input(&s.dag_edit_res, "dag-res", "Outcome / peak score / verdict...", |s| &mut s.dag_edit_res)
                        .absolute(114., 68.),
                )
                .child(mono("ADD NOTE", 10., MUTED).absolute(16., 114.))
                .child(
                    dag_input(&s.dag_edit_note, "dag-note", "Append a journal observation...", |s| &mut s.dag_edit_note)
                        .absolute(114., 106.),
                );
            for (si, st_opt) in ["planned", "active", "done", "abandoned"].into_iter().enumerate() {
                let st_s = st_opt.to_owned();
                body = body.child(
                    pill(st_opt, 78., s.dag_edit_status == st_opt)
                        .on_press(move |s: &mut State| s.dag_edit_status = st_s.clone())
                        .absolute(114. + si as f32 * 84., 0.),
                );
            }
            body = body.child(
                pill("Save Journal", 108., true)
                    .on_press(|s: &mut State| s.save_dag_edit())
                    .absolute(114., 148.),
            );
            if !s.dag_edit_msg.is_empty() {
                body = body.child(
                    mono(&s.dag_edit_msg, 11.5, PRIMARY).absolute(234., 153.),
                );
            }
            drawer = drawer.child(body.absolute(0., 46.));
        } else {
            // Expanded Read-Only Full Scrollable Journal View (true word-wrapping, zero offscreen clipping)
            let scroll_h = (drawer_h - 50.).max(80.);
            let content_w = (w - 44.).max(260.);
            let mut jscroll = scroll("dag-journal-scroll", w, scroll_h);
            let push_section = |mut sc: El, heading: &str, body_txt: &str, col: u32, is_mono: bool| -> El {
                if body_txt.is_empty() {
                    return sc;
                }
                let fsize: f32 = if is_mono { 11.5 } else { 12.5 };
                let lh = (fsize * 1.45).round();
                let char_w = if is_mono { 7.2 } else { 6.9 };
                let max_chars = ((content_w / char_w).floor() as usize).max(28);
                let est_lines = wrap_lines(body_txt, max_chars);
                let block_h = 20. + (est_lines as f32 + 0.5) * lh + 10.;
                let txt_el = if is_mono {
                    mono_wrap(body_txt, fsize, col, content_w)
                } else {
                    prose(body_txt, fsize, col, content_w)
                };
                sc = sc.child(
                    el().size(w, block_h)
                        .child(mono(heading, 9.5, MUTED).absolute(16., 2.))
                        .child(txt_el.absolute(16., 18.)),
                );
                sc
            };
            jscroll = push_section(
                jscroll,
                "HYPOTHESIS",
                if sel.hypothesis.is_empty() { "No hypothesis recorded yet." } else { sel.hypothesis.as_str() },
                WHITE,
                false,
            );
            jscroll = push_section(jscroll, "RESULT", &sel.result, MINT, false);
            if !sel.toggles.is_empty() {
                let t_str = sel
                    .toggles
                    .iter()
                    .map(|(k, v)| format!("{k}={v}"))
                    .collect::<Vec<_>>()
                    .join("   ·   ");
                jscroll = push_section(jscroll, "CONFIG TOGGLES", &t_str, PRIMARY, true);
            }
            if !sel.notes.is_empty() {
                jscroll = jscroll.child(
                    el().size(w, 18.)
                        .child(mono(format!("JOURNAL NOTES ({})", sel.notes.len()), 9.5, MUTED).absolute(16., 2.)),
                );
                let max_chars = ((content_w / 6.9).floor() as usize).max(28);
                for (ni, note) in sel.notes.iter().enumerate() {
                    let bullet = format!("{}. {note}", ni + 1);
                    let est = wrap_lines(&bullet, max_chars);
                    let row_h = (est as f32 + 0.35) * 18.0 + 8.0;
                    jscroll = jscroll.child(
                        el().size(w, row_h)
                            .child(prose(bullet, 12.5, 0xd4dfec, content_w).absolute(16., 2.)),
                    );
                }
            }
            drawer = drawer.child(jscroll.absolute(0., 48.));
        }
        panel = panel.child(drawer.absolute(0., dy));
    }
    panel
}
