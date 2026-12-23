use super::*;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug)]
struct DagNode {
    label: String,
    sub: String,
    env: String,
    score: Option<f32>,
    active: bool,
    is_sweep: bool,
    is_external: bool,
    is_best: bool,
    target_sweep: Option<String>,
    target_run: Option<String>,
    rep_run_idx: Option<usize>,
    hypothesis: String,
    col: usize,
    row: usize,
}

#[derive(Clone, Debug)]
struct DagEdge {
    from: usize,
    to: usize,
    tag: String,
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
    // Pattern 1: .../checkpoints/<env>/<run_id>/<steps>.bin (numeric step filename)
    if parts.len() >= 2 && !stem.is_empty() && stem.bytes().all(|b| b.is_ascii_digit()) {
        let parent_dir = parts[parts.len() - 2];
        if !parent_dir.is_empty() {
            return Some((parent_dir.to_owned(), Some(stem.to_owned())));
        }
    }
    // Pattern 2: external seed checkpoint like /workspace/craftax_v4/parent_s2_5b.bin
    Some((stem.to_owned(), None))
}

fn short_edge_diff(parent: &Value, child: &Value) -> String {
    const KEYS: [(&str, &str); 10] = [
        ("train.learning_rate", "lr"),
        ("train.ent_coef", "ent"),
        ("train.gamma", "γ"),
        ("policy.hidden_size", "h"),
        ("policy.num_layers", "L"),
        ("train.rnd", "rnd"),
        ("train.rnd_scale", "rnd"),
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
            tags.push(format!("{alias} {v}"));
            if tags.len() >= 2 {
                break;
            }
        }
    }
    tags.join(" · ")
}

fn build_dag(s: &State) -> (Vec<DagNode>, Vec<DagEdge>) {
    let mut nodes: Vec<DagNode> = Vec::new();
    let mut id_to_idx: BTreeMap<String, usize> = BTreeMap::new();
    let mut run_id_to_node: BTreeMap<String, usize> = BTreeMap::new();
    let mut run_hash_to_node: BTreeMap<String, usize> = BTreeMap::new();
    let env_filter = s.dag_env.as_str();

    // 1. Add Sweep nodes
    let mut best_by_env: BTreeMap<String, f32> = BTreeMap::new();
    for (sw_key, sw) in &s.index.sweep_map {
        if !env_filter.is_empty() && sw.env != env_filter {
            continue;
        }
        if let Some(sc) = sw.best_score {
            best_by_env
                .entry(sw.env.clone())
                .and_modify(|v| *v = v.max(sc))
                .or_insert(sc);
        }
        let nid = format!("sweep:{sw_key}");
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
            label: sw.label.clone(),
            sub,
            env: sw.env.clone(),
            score: sw.best_score,
            active: sw.active_count > 0,
            is_sweep: true,
            is_external: false,
            is_best: false,
            target_sweep: Some(sw_key.clone()),
            target_run: None,
            rep_run_idx: rep,
            hypothesis: String::new(),
            col: 0,
            row: 0,
        });
        id_to_idx.insert(nid, idx);
        id_to_idx.insert(sw_key.clone(), idx);
        id_to_idx.insert(sw.label.clone(), idx);
        for &ri in &sw.runs {
            let r = &s.data.runs[ri];
            run_id_to_node.insert(field(r, "run_id").to_owned(), idx);
            run_hash_to_node.insert(id(r).to_owned(), idx);
        }
    }

    // 2. Add non-sweep visible runs (skip <1M smoke tests unless smoke shown)
    for &ri in &s.index.visible {
        let r = &s.data.runs[ri];
        if sweeps::sweep_id(r).is_some() {
            continue;
        }
        let env = field(r, "env");
        if !env_filter.is_empty() && env != env_filter {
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
        let hash = id(r).to_owned();
        let rid = field(r, "run_id").to_owned();
        let nid = format!("run:{hash}");
        let idx = nodes.len();
        nodes.push(DagNode {
            label: rid.clone(),
            sub: format!(
                "{} · {}",
                num(steps as f32),
                if active { "live" } else { field(r, "status") }
            ),
            env: env.to_owned(),
            score: sc,
            active,
            is_sweep: false,
            is_external: false,
            is_best: false,
            target_sweep: None,
            target_run: Some(hash.clone()),
            rep_run_idx: Some(ri),
            hypothesis: String::new(),
            col: 0,
            row: 0,
        });
        id_to_idx.insert(nid, idx);
        run_id_to_node.insert(rid, idx);
        run_hash_to_node.insert(hash, idx);
    }

    // Mark per-env SOTA node(s)
    for n in &mut nodes {
        if let (Some(sc), Some(&best)) = (n.score, best_by_env.get(&n.env)) {
            if (sc - best).abs() < 1e-4 && best > 0.0 {
                n.is_best = true;
            }
        }
    }

    // 3. Merge explicit `puffertel exp` annotations & branches from /api/experiments
    let mut explicit_edges: Vec<(String, String, String)> = Vec::new();
    for exp in &s.data.experiments {
        let eid = field(exp, "id");
        let env = field(exp, "env");
        if eid.is_empty() || (!env_filter.is_empty() && env != env_filter) {
            continue;
        }
        let run_ref = field(exp, "run");
        let hyp = field(exp, "hypothesis");
        let par = field(exp, "parent");
        let target_idx = run_hash_to_node
            .get(run_ref)
            .or_else(|| run_id_to_node.get(run_ref))
            .or_else(|| id_to_idx.get(eid))
            .copied();
        if let Some(ti) = target_idx {
            if !hyp.is_empty() {
                nodes[ti].hypothesis = hyp.to_owned();
            }
            id_to_idx.insert(eid.to_owned(), ti);
        } else {
            let idx = nodes.len();
            nodes.push(DagNode {
                label: eid.to_owned(),
                sub: field(exp, "status").to_owned(),
                env: env.to_owned(),
                score: None,
                active: field(exp, "status") == "active",
                is_sweep: false,
                is_external: true,
                is_best: false,
                target_sweep: None,
                target_run: None,
                rep_run_idx: None,
                hypothesis: hyp.to_owned(),
                col: 0,
                row: 0,
            });
            id_to_idx.insert(eid.to_owned(), idx);
        }
        if !par.is_empty() {
            explicit_edges.push((par.to_owned(), eid.to_owned(), short(hyp, 18)));
        }
    }

    // 4. Derive automatic lineage edges from cfg["base.load_model_path"]
    let mut edges: Vec<DagEdge> = Vec::new();
    let mut seen_edges: BTreeSet<(usize, usize)> = BTreeSet::new();
    let initial_n = nodes.len();
    for ci in 0..initial_n {
        let Some(ri) = nodes[ci].rep_run_idx else {
            continue;
        };
        let child_run = &s.data.runs[ri];
        let lmp = field(&child_run["cfg"], "base.load_model_path");
        let Some((parent_token, _step_opt)) = parse_ckpt_parent(lmp) else {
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
            // Create a muted seed node so sibling branches share a visible root!
            let ext_key = format!("ext:{parent_token}");
            if let Some(&pi) = id_to_idx.get(&ext_key) {
                pi
            } else {
                let pi = nodes.len();
                let child_env = nodes[ci].env.clone();
                nodes.push(DagNode {
                    label: parent_token.clone(),
                    sub: "checkpoint seed".into(),
                    env: child_env,
                    score: None,
                    active: false,
                    is_sweep: false,
                    is_external: true,
                    is_best: false,
                    target_sweep: None,
                    target_run: None,
                    rep_run_idx: None,
                    hypothesis: String::new(),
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
            let diff = short_edge_diff(&s.data.runs[pri], child_run);
            if !diff.is_empty() {
                tag_parts.push(diff);
            }
        }
        edges.push(DagEdge {
            from: parent_idx,
            to: ci,
            tag: tag_parts.join(" · "),
        });
    }
    for (p_id, c_id, tag) in explicit_edges {
        if let (Some(&pi), Some(&ci)) = (id_to_idx.get(&p_id), id_to_idx.get(&c_id)) {
            if pi != ci && seen_edges.insert((pi, ci)) {
                edges.push(DagEdge { from: pi, to: ci, tag });
            }
        }
    }

    // 5. Assign topological depth (columns) and keep connected lineage chains first,
    //    followed by top standalone ablations/sweeps so the canvas stays high-signal.
    let mut in_deg = vec![0usize; nodes.len()];
    let mut out_adj: Vec<Vec<usize>> = vec![vec![]; nodes.len()];
    for e in &edges {
        in_deg[e.to] += 1;
        out_adj[e.from].push(e.to);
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
    // Order column 0 (roots): connected lineage first, active first, sweeps first, then score.
    // Then order each deeper column by the mean parent row (barycenter) to minimize crossings!
    let mut by_col: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for i in 0..nodes.len() {
        nodes[i].col = depth[i];
        by_col.entry(depth[i]).or_default().push(i);
    }
    let mut in_adj: Vec<Vec<usize>> = vec![vec![]; nodes.len()];
    for e in &edges {
        in_adj[e.to].push(e.from);
    }
    let cols_sorted: Vec<usize> = by_col.keys().copied().collect();
    for c in cols_sorted {
        if let Some(col_nodes) = by_col.get_mut(&c) {
            if c == 0 {
                // Sort roots by max subtree depth (longest chains at top!), then active, then score
                let chain_len = |root: usize| -> usize {
                    let mut best = 0usize;
                    let mut stack = vec![(root, 0usize)];
                    let mut vis = BTreeSet::new();
                    while let Some((u, d)) = stack.pop() {
                        if !vis.insert(u) { continue; }
                        best = best.max(d);
                        for &v in &out_adj[u] {
                            stack.push((v, d + 1));
                        }
                    }
                    best
                };
                col_nodes.sort_by(|&a, &b| {
                    let la = chain_len(a);
                    let lb = chain_len(b);
                    lb.cmp(&la)
                        .then_with(|| nodes[b].active.cmp(&nodes[a].active))
                        .then_with(|| nodes[b].is_sweep.cmp(&nodes[a].is_sweep))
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
                        .then_with(|| nodes[b].active.cmp(&nodes[a].active))
                        .then_with(|| {
                            nodes[b]
                                .score
                                .unwrap_or(f32::NEG_INFINITY)
                                .total_cmp(&nodes[a].score.unwrap_or(f32::NEG_INFINITY))
                        })
                });
            }
            for (r_idx, &ni) in col_nodes.iter().enumerate() {
                nodes[ni].row = r_idx;
            }
        }
    }
    (nodes, edges)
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
        let ab = [a[0], h];
        let bb = [b[0], h];
        tris.extend([a, ab, b, ab, bb, b]);
    }
    let ink = c(color);
    let shape = Shape::new()
        .triangles(tris, [ink.alpha(0.14)])
        .stroke(pts, 1.5, ink);
    canvas(shape.view_box(w, h)).size(w, h)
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
            // Pick best live trial as representative for KPIs/progress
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
                    Some(m) => format!("Sweep · {} live · {}/{m}", sw.active_count, sw.runs.len()),
                    None => format!("Sweep · {} live · {} trials", sw.active_count, sw.runs.len()),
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
                subtitle: "Live run".into(),
                box_name: field(r, "box").to_owned(),
                rep_idx: ri,
                target_sweep: None,
                target_run: Some(id(r).to_owned()),
            });
        }
    }
    out
}

fn render_active_band(s: &State, w: f32) -> (El, f32) {
    let active = collect_active(s);
    if active.is_empty() {
        // Ultra-compact SOTA ribbon when idle so Experiment DAG owns the viewport.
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
        let h = 44.;
        let mut bar = rect(w, h, PANEL, 0.)
            .child(rule(w, 1.).absolute(0., h - 1.))
            .child(mono("IDLE · NO LIVE RUNS", 11., MUTED).absolute(18., 15.));
        let mut x = 186.;
        for (env, (sc, lbl)) in sota {
            let txt = format!("{} BEST {} ({})", env.to_uppercase(), num(sc), short(&lbl, 18));
            let cw = txt.len() as f32 * 7.0 + 20.;
            if x + cw > w - 16. {
                break;
            }
            bar = bar
                .child(rule(1., 20.).absolute(x - 10., 12.))
                .child(mono(txt, 11.5, GOLD).absolute(x, 15.));
            x += cw + 12.;
        }
        return (bar, h);
    }

    let shown = active.len().min(3);
    let cols = if shown == 1 { 1 } else { shown.min(2) };
    let rows = shown.div_ceil(cols);
    let hdr_h = 30.;
    let card_h = 104.;
    let total_h = hdr_h + rows as f32 * card_h;
    let mut band = rect(w, total_h, BG, 0.)
        .child(rect(w, hdr_h, PANEL, 0.).absolute(0., 0.))
        .child(rule(w, 1.).absolute(0., hdr_h - 1.))
        .child(
            mono(
                format!("ACTIVE NOW ({})", active.len()),
                11.,
                MINT,
            )
            .font(TextStyle::new(11., 600.).mono())
            .absolute(18., 8.),
        )
        .child(
            label("Click any active run or sweep to inspect", 11.5, MUTED)
                .absolute(w - 252., 8.),
        );

    let cw = w / cols as f32;
    for (idx, item) in active.iter().take(shown).enumerate() {
        let r_i = idx / cols;
        let c_i = idx % cols;
        let x = c_i as f32 * cw;
        let y = hdr_h + r_i as f32 * card_h;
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
        let env_w = (env_up.len() as f32 * 7.2 + 14.).max(52.);

        let mut card = rect(cw, card_h, PANEL, 0.)
            .hover_fill(c(RAISED))
            .child(rule(cw, 1.).absolute(0., card_h - 1.));
        if c_i > 0 {
            card = card.child(rule(1., card_h).absolute(0., 0.));
        }

        // Row 1: spinner + env tag + title + subtitle + box
        let meta_w = (cw * 0.42).clamp(180., 340.);
        card = card
            .child(live_spinner(11.).absolute(16., 13.))
            .child(
                el().size(env_w, 18.)
                    .radius(3.)
                    .fill(c(0x132b26))
                    .border(1., c(0x215247))
                    .child(mono(&env_up, 10., MINT).absolute(7., 3.))
                    .absolute(33., 10.),
            )
            .child(
                mono(&item.title, 13., WHITE)
                    .w((cw - env_w - meta_w - 58.).max(90.))
                    .truncate_fade()
                    .absolute(39. + env_w, 11.),
            )
            .child(
                right(
                    format!("{} · {}", item.subtitle, short(&item.box_name, 22)),
                    11.,
                    MUTED,
                    meta_w,
                )
                .absolute(cw - meta_w - 16., 12.),
            );

        // Row 2: Progress bar + % + ETA + Uptime
        let prog_w = (cw - 220.).max(120.);
        let (pct, prog_txt) = if let Some(tot) = total_v {
            let p = (steps_v / tot).clamp(0.0, 1.0) as f32;
            let eta = sps_v
                .filter(|v| *v > 1.0)
                .filter(|_| tot > steps_v)
                .map(|rate| fmt_dur(((tot - steps_v) / f64::from(rate)) as f32));
            let t = match eta {
                Some(e) => format!("{:.1}% · ~{e} · {up_s} up", p * 100.0),
                None => format!("{:.1}% · {up_s} up", p * 100.0),
            };
            (p, t)
        } else {
            (0.0, format!("{} steps · {up_s} up", num(steps_v as f32)))
        };
        card = card
            .child(
                el().size(prog_w, 4.)
                    .radius(2.)
                    .fill(c(0xffffff).alpha(0.09))
                    .absolute(16., 38.),
            )
            .child(
                el().size((prog_w * pct).max(if pct > 0.0 { 3.0 } else { 0.0 }), 4.)
                    .radius(2.)
                    .fill(c(MINT))
                    .absolute(16., 38.),
            )
            .child(
                right(prog_txt, 11., MINT, 188.).absolute(cw - 204., 33.),
            );

        // Row 3: Compact LABEL (top) / VALUE (bottom) env-specific KPI strip + right mini sparkline
        let spark_w = 104.;
        let kpis = env_kpi_keys(&item.env);
        let kpi_avail = (cw - spark_w - 36.).max(180.);
        let max_kpis = ((kpi_avail / 70.).floor() as usize).clamp(3, kpis.len());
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
                ICE
            } else {
                0xd4dde9
            };
            let kx = 16. + ki as f32 * kw;
            card = card
                .child(mono(lbl, 10., MUTED).absolute(kx, 55.))
                .child(mono(val_s, 14.5, vcol).absolute(kx, 70.));
        }
        let spark_line = s
            .data
            .series
            .get("env/score")
            .or_else(|| s.data.series.get("score"))
            .and_then(|m| m.get(id(run)))
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        card = card.child(
            mini_area_spark(spark_line, spark_w, 30., MINT).absolute(cw - spark_w - 16., 58.),
        );

        let sw_t = item.target_sweep.clone();
        let rn_t = item.target_run.clone();
        band = band.child(
            card.key(format!("active-{idx}"))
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
    (band, total_h)
}

fn render_dag_panel(s: &State, w: f32, h: f32) -> El {
    let hdr_h = 38.;
    let body_h = (h - hdr_h).max(120.);
    let (nodes, edges) = build_dag(s);

    // Collect distinct envs for quick filter pills
    let mut envs: BTreeSet<String> = BTreeSet::new();
    for r in &s.data.runs {
        let e = field(r, "env");
        if !e.is_empty() {
            envs.insert(e.to_owned());
        }
    }

    let mut panel = el()
        .size(w, h)
        .fill(c(BG))
        .child(rect(w, hdr_h, PANEL, 0.).absolute(0., 0.))
        .child(rule(w, 1.).absolute(0., hdr_h - 1.))
        .child(
            label("Experiment DAG", 14., WHITE)
                .font(TextStyle::new(14., 600.))
                .absolute(16., 10.),
        )
        .child(
            mono(
                format!("{} nodes · {} links", nodes.len(), edges.len()),
                11.,
                MUTED,
            )
            .absolute(136., 12.),
        );

    // Env filter pills + Reset view
    let mut px = (w - 92.).max(260.);
    if s.dag_zoom != 1.0 || s.dag_pan != [0., 0.] {
        panel = panel.child(
            link("Reset view", 78., true)
                .on_press(|s: &mut State| {
                    s.dag_zoom = 1.0;
                    s.dag_pan = [0., 0.];
                })
                .absolute(px, 6.),
        );
        px -= 82.;
    }
    let mut pills: Vec<(String, String)> = vec![("All".into(), String::new())];
    for e in envs {
        pills.push((e.clone(), e));
    }
    for (lbl, val) in pills.into_iter().rev() {
        let pw = (lbl.len() as f32 * 7.2 + 16.).max(40.);
        px -= pw + 4.;
        if px < 250. {
            break;
        }
        let active = s.dag_env == val;
        let v_clone = val.clone();
        panel = panel.child(
            el().size(pw, 22.)
                .radius(3.)
                .fill(c(if active { 0x162436 } else { BG }))
                .border(1., c(if active { ICE } else { EDGE }))
                .hover_fill(c(RAISED))
                .center()
                .child(mono(lbl, 11., if active { WHITE } else { MUTED }))
                .on_press(move |s: &mut State| {
                    s.dag_env = v_clone.clone();
                    s.dag_pan = [0., 0.];
                })
                .absolute(px, 8.),
        );
    }

    if nodes.is_empty() {
        return panel.child(
            el().size(w, body_h)
                .center()
                .child(label("No experiment lineage yet — run a sweep or `puffertel exp add`", 13., MUTED))
                .absolute(0., hdr_h),
        );
    }

    // Layered coordinate math with zoom & pan
    let zoom = s.dag_zoom.clamp(0.55, 1.75);
    let node_w = 176. * zoom;
    let node_h = 56. * zoom;
    let col_gap = 78. * zoom;
    let row_gap = 18. * zoom;
    let pad_x = 22. + s.dag_pan[0];
    let pad_y = 20. + s.dag_pan[1];
    let pos = |n: &DagNode| -> (f32, f32) {
        (
            pad_x + n.col as f32 * (node_w + col_gap),
            pad_y + n.row as f32 * (node_h + row_gap),
        )
    };

    // Draw crisp bezier/elbow edges + arrowheads on one GPU Shape
    let mut shape = Shape::new();
    let mut edge_labels: Vec<(f32, f32, String)> = Vec::new();
    for e in &edges {
        let (ax, ay) = pos(&nodes[e.from]);
        let (bx, by) = pos(&nodes[e.to]);
        let p0 = [ax + node_w, ay + node_h * 0.5];
        let p3 = [bx, by + node_h * 0.5];
        let mid_x = (p0[0] + p3[0]) * 0.5;
        let is_live_edge = nodes[e.to].active;
        let col = if is_live_edge {
            c(MINT).alpha(0.75)
        } else if nodes[e.to].is_best {
            c(GOLD).alpha(0.75)
        } else {
            c(ICE).alpha(0.45)
        };
        let stroke = if is_live_edge || nodes[e.to].is_best {
            1.6
        } else {
            1.2
        };
        // Smooth cubic-sampled curve between right-center of parent and left-center of child
        let mut prev = p0;
        let steps = 16;
        for si in 1..=steps {
            let t = si as f32 / steps as f32;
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
        // Arrowhead at p3 pointing right
        let aw = 5.5 * zoom.min(1.2);
        let ah = 3.2 * zoom.min(1.2);
        shape = shape
            .segment(p3, [p3[0] - aw, p3[1] - ah], stroke, rune::LineCap::Round, col)
            .segment(p3, [p3[0] - aw, p3[1] + ah], stroke, rune::LineCap::Round, col);
        if !e.tag.is_empty() && zoom >= 0.72 {
            edge_labels.push((mid_x, (p0[1] + p3[1]) * 0.5 - 8., e.tag.clone()));
        }
    }

    let mut stage = el()
        .key("dag-stage")
        .size(w, body_h)
        .clip_rounded(0.)
        .child(canvas(shape.view_box(w, body_h)).size(w, body_h))
        .on_wheel(|s: &mut State, ev, tx| {
            if ev.dx.abs() > ev.dy.abs() && ev.dx != 0.0 {
                s.dag_pan[0] -= ev.dx * 0.8;
                tx.instant();
                return true;
            }
            if ev.mods.shift {
                s.dag_pan[0] -= ev.dy * 0.8;
                tx.instant();
                return true;
            }
            let delta = ev
                .ticks
                .filter(|t| *t != 0.0)
                .unwrap_or(ev.dy / 40.0)
                .clamp(-4.0, 4.0);
            if delta == 0.0 {
                return false;
            }
            s.dag_zoom = (s.dag_zoom * 0.90_f32.powf(delta)).clamp(0.55, 1.75);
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
        let tw = (tag.len() as f32 * 6.0 + 10.).min(col_gap + 20.);
        stage = stage.child(
            el().size(tw, 16.)
                .radius(3.)
                .fill(c(BG).alpha(0.92))
                .border(1., c(EDGE))
                .center()
                .child(mono(short(&tag, 14), 9.5, GOLD))
                .absolute(lx - tw * 0.5, ly),
        );
    }

    for (i, n) in nodes.iter().enumerate() {
        let (nx, ny) = pos(n);
        if nx + node_w < -20. || nx > w + 20. || ny + node_h < -20. || ny > body_h + 20. {
            continue;
        }
        let border_col = if n.active {
            MINT
        } else if n.is_best {
            GOLD
        } else if n.is_sweep {
            0x2d4a66
        } else if n.is_external {
            0x232833
        } else {
            EDGE
        };
        let bg_col = if n.active {
            0x0f1a1c
        } else if n.is_external {
            BG
        } else {
            PANEL
        };
        let score_txt = n.score.map(num).unwrap_or_default();
        let score_col = if n.is_best {
            GOLD
        } else if n.active {
            MINT
        } else {
            WHITE
        };
        let title_x = if n.active { 24. } else { 10. };
        let title_w = (node_w - title_x - if score_txt.is_empty() { 10. } else { 48. }).max(40.);
        let mut tip = format!("{} ({})", n.label, n.sub);
        if !n.hypothesis.is_empty() {
            tip.push_str(&format!("\nHypothesis: {}", n.hypothesis));
        }
        let mut box_el = el()
            .key(format!("dag-n-{i}"))
            .size(node_w, node_h)
            .radius(5.)
            .fill(c(bg_col))
            .border(if n.active || n.is_best { 1.25 } else { 1. }, c(border_col))
            .hover_fill(c(RAISED))
            .help(tip)
            .child(
                mono(&n.label, (11.5 * zoom).clamp(9.5, 13.5), if n.is_external { MUTED } else { WHITE })
                    .w(title_w)
                    .truncate_fade()
                    .absolute(title_x, 8. * zoom),
            )
            .child(
                mono(
                    if n.is_best {
                        format!("★ {}", n.sub)
                    } else {
                        n.sub.clone()
                    },
                    (10. * zoom).clamp(8.5, 11.5),
                    if n.is_best {
                        GOLD
                    } else if n.active {
                        MINT
                    } else {
                        MUTED
                    },
                )
                .w(node_w - 20.)
                .truncate_fade()
                .absolute(10., 30. * zoom),
            );
        if n.active {
            box_el = box_el.child(live_spinner((10. * zoom).clamp(8., 12.)).absolute(8., 10. * zoom));
        }
        if !score_txt.is_empty() {
            box_el = box_el.child(
                right(score_txt, (12. * zoom).clamp(10., 14.), score_col, 44.)
                    .absolute(node_w - 52., 8. * zoom),
            );
        }
        let sw_t = n.target_sweep.clone();
        let rn_t = n.target_run.clone();
        if sw_t.is_some() || rn_t.is_some() {
            box_el = box_el.on_press(move |s: &mut State| {
                if let Some(ref sw) = sw_t {
                    s.open_sweep(sw);
                } else if let Some(ref rh) = rn_t {
                    s.select_single_run(rh, true);
                }
            });
        }
        stage = stage.child(box_el.absolute(nx, ny));
    }

    panel.child(stage.absolute(0., hdr_h))
}

fn render_recent_panel(s: &State, w: f32, h: f32) -> El {
    let hdr_h = 38.;
    let body_h = (h - hdr_h).max(80.);
    let mut panel = el()
        .size(w, h)
        .fill(c(BG))
        .child(rule(1., h).absolute(0., 0.))
        .child(rect(w, hdr_h, PANEL, 0.).absolute(0., 0.))
        .child(rule(w, 1.).absolute(0., hdr_h - 1.))
        .child(
            label("Recently Finished & Sweeps", 13.5, WHITE)
                .font(TextStyle::new(13.5, 600.))
                .absolute(16., 10.),
        );

    struct RecentRow {
        title: String,
        sub: String,
        score: Option<f32>,
        steps: u64,
        ts: u64,
        is_sweep: bool,
        target_sweep: Option<String>,
        target_run: Option<String>,
    }
    let mut rows: Vec<RecentRow> = Vec::new();
    let mut covered = BTreeSet::new();
    for (sw_key, sw) in &s.index.sweep_map {
        for &ri in &sw.runs {
            covered.insert(ri);
        }
        let max_ts = sw
            .runs
            .iter()
            .map(|&i| s.data.runs[i]["start_unix_ns"].as_u64().unwrap_or(0))
            .max()
            .unwrap_or(0);
        rows.push(RecentRow {
            title: sw.label.clone(),
            sub: format!(
                "{} · {} trials",
                sw.env,
                sw.runs.len()
            ),
            score: sw.best_score,
            steps: sw.max_steps,
            ts: max_ts,
            is_sweep: true,
            target_sweep: Some(sw_key.clone()),
            target_run: sw.runs.first().map(|&i| id(&s.data.runs[i]).to_owned()),
        });
    }
    for &ri in &s.index.visible {
        if covered.contains(&ri) {
            continue;
        }
        let r = &s.data.runs[ri];
        let steps = r["latest_steps"].as_u64().unwrap_or(0);
        if r["status"] == "running" || steps < 1_000_000 {
            continue;
        }
        rows.push(RecentRow {
            title: field(r, "run_id").to_owned(),
            sub: format!("{} · {}", field(r, "env"), field(r, "box")),
            score: s.value(r, "score"),
            steps,
            ts: r["start_unix_ns"].as_u64().unwrap_or(0),
            is_sweep: false,
            target_sweep: None,
            target_run: Some(id(r).to_owned()),
        });
    }
    rows.sort_by(|a, b| b.ts.cmp(&a.ts).then_with(|| b.steps.cmp(&a.steps)));

    let mut list = scroll("recent-list", w, body_h);
    let row_h = 46.;
    for (idx, item) in rows.into_iter().take(40).enumerate() {
        let sc_s = item.score.map(num).unwrap_or_else(|| "—".into());
        let sw_t = item.target_sweep.clone();
        let rn_t = item.target_run.clone();
        let eval_rn = item.target_run.clone();
        let cfg_rn = item.target_run.clone();
        let mut row = rect(w, row_h, BG, 0.)
            .hover_fill(c(PANEL))
            .child(rule(w, 1.).absolute(0., row_h - 1.))
            .child(
                mono(&item.title, 12., WHITE)
                    .w((w - 178.).max(70.))
                    .truncate_fade()
                    .absolute(16., 7.),
            )
            .child(
                mono(&item.sub, 10.5, MUTED)
                    .w((w - 178.).max(70.))
                    .truncate_fade()
                    .absolute(16., 25.),
            )
            .child(
                right(sc_s, 13., if item.is_sweep { GOLD } else { MINT }, 50.)
                    .absolute(w - 160., 7.),
            )
            .child(
                right(num(item.steps as f32), 10.5, MUTED, 50.)
                    .absolute(w - 160., 25.),
            )
            .on_press(move |s: &mut State| {
                if let Some(ref sw) = sw_t {
                    s.open_sweep(sw);
                } else if let Some(ref rh) = rn_t {
                    s.select_single_run(rh, true);
                }
            });

        if let Some(rh) = eval_rn {
            row = row.child(
                el().size(44., 22.)
                    .radius(3.)
                    .fill(c(PANEL))
                    .border(1., c(EDGE))
                    .hover_fill(c(RAISED))
                    .center()
                    .child(mono("Eval", 10.5, ICE))
                    .on_press(move |s: &mut State| {
                        s.select_single_run(&rh, false);
                        s.navigate(3, Some(rh.clone()), None);
                    })
                    .absolute(w - 102., 12.),
            );
        }
        if let Some(rh) = cfg_rn {
            row = row.child(
                el().size(44., 22.)
                    .radius(3.)
                    .fill(c(PANEL))
                    .border(1., c(EDGE))
                    .hover_fill(c(RAISED))
                    .center()
                    .child(mono("Cfg", 10.5, MUTED))
                    .on_press(move |s: &mut State| {
                        s.select_single_run(&rh, false);
                        s.navigate(4, Some(rh.clone()), None);
                    })
                    .absolute(w - 54., 12.),
            );
        }
        list = list.child(row.key(format!("rec-{idx}")));
    }
    panel = panel.child(list.absolute(0., hdr_h));
    panel
}

pub fn home(s: &State, w: f32, h: f32) -> El {
    let (active_el, active_h) = render_active_band(s, w);
    let lower_h = (h - active_h).max(160.);
    let dag_w = (w * 0.65).round();
    let rec_w = (w - dag_w).max(240.);
    el().size(w, h)
        .child(active_el.absolute(0., 0.))
        .child(render_dag_panel(s, dag_w, lower_h).absolute(0., active_h))
        .child(render_recent_panel(s, rec_w, lower_h).absolute(dag_w, active_h))
}
