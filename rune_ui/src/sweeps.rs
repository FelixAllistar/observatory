use super::*;
use std::collections::BTreeSet;

fn clean_opt(raw: &str) -> Option<&str> {
    let t = raw.trim();
    if t.is_empty() || t.eq_ignore_ascii_case("none") || t.eq_ignore_ascii_case("null") {
        None
    } else {
        Some(t)
    }
}

/// Extract the trailing trial number if `run_id` looks like `sweep_<timestamp>_<num>`.
pub fn sweep_trial_num(run_id: &str) -> Option<&str> {
    let rest = run_id.strip_prefix("sweep_")?;
    let (ts, num) = rest.split_once('_')?;
    if ts.len() >= 6
        && ts.bytes().all(|b| b.is_ascii_digit())
        && !num.is_empty()
        && num.bytes().all(|b| b.is_ascii_digit())
    {
        Some(num)
    } else {
        None
    }
}

/// Derive a stable, human-readable sweep identifier purely from run metadata/cfg.
pub fn sweep_id(r: &Value) -> Option<String> {
    for k in ["sweep", "sweep_id", "sweep_name"] {
        if let Some(v) = clean_opt(field(&r["cfg"], k)) {
            return Some(v.to_owned());
        }
    }
    if let Some(hp) = clean_opt(field(&r["cfg"], "sweep.history_path")) {
        let file = hp.rsplit(['/', '\\']).next().unwrap_or(hp);
        let stem = file.strip_suffix(".history").unwrap_or(file);
        if !stem.is_empty() {
            return Some(stem.to_owned());
        }
    }
    if sweep_trial_num(field(r, "run_id")).is_some() {
        let env = field(r, "env");
        let b = field(r, "box");
        let base = if env.is_empty() { "sweep" } else { env };
        if !b.is_empty() && b != "local" && !b.starts_with("unix-") {
            return Some(format!("{base}_sweep_{b}"));
        }
        return Some(format!("{base}_sweep"));
    }
    None
}

/// Group key used for `Group by sweep`, sweep filter dropdown, and Constellation coloring.
pub fn group_key(r: &Value) -> String {
    sweep_id(r).unwrap_or_else(|| field(r, "env").to_owned())
}

/// Short human label for a sweep (strips redundant trailing `_sweep`).
pub fn display_sweep(name: &str) -> String {
    name.strip_suffix("_sweep")
        .filter(|s| !s.is_empty())
        .unwrap_or(name)
        .to_owned()
}

/// Clean trial label (`#0005` for auto-generated `sweep_<ts>_0005`, otherwise `run_id`).
pub fn trial_label(r: &Value) -> String {
    let rid = field(r, "run_id");
    if let Some(num) = sweep_trial_num(rid) {
        format!("#{num}")
    } else {
        rid.to_owned()
    }
}

/// Concise label for individual curves in global charts/legends.
pub fn run_display(r: &Value) -> String {
    let rid = field(r, "run_id");
    if let Some(num) = sweep_trial_num(rid) {
        if let Some(sw) = sweep_id(r) {
            return format!("{} #{num}", short(&display_sweep(&sw), 11));
        }
        return format!("#{num}");
    }
    rid.to_owned()
}

/// Strip common config prefixes for compact table column headers.
pub fn short_param(k: &str) -> &str {
    for p in ["train.", "env.", "policy.", "vec.", "base."] {
        if let Some(rest) = k.strip_prefix(p) {
            return rest;
        }
    }
    k
}

fn cfg_val_str(r: &Value, k: &str) -> String {
    let v = &r["cfg"][k];
    if v.is_null() {
        return "—".into();
    }
    if let Some(s) = v.as_str() {
        if let Ok(n) = s.parse::<f64>() {
            if n.is_finite() {
                return fmt_hp(n as f32);
            }
        }
        return s.to_owned();
    }
    if let Some(n) = v.as_f64() {
        return fmt_hp(n as f32);
    }
    v.to_string()
}

fn fmt_hp(v: f32) -> String {
    let a = v.abs();
    if a == 0.0 {
        "0".into()
    } else if a < 0.001 || a >= 1e5 {
        format!("{v:.2e}")
    } else if a < 1.0 {
        format!("{v:.3}")
    } else if a < 10.0 {
        format!("{v:.2}")
    } else {
        num(v)
    }
}

/// Return config keys that actually vary across trials in a sweep (ignoring boilerplate IDs).
pub fn diff_cfg_keys(runs: &[&Value]) -> Vec<String> {
    const IGNORE: [&str; 6] = [
        "base.run_id",
        "base.gpu_offset",
        "base.result_fd",
        "base.seed",
        "base.telemetry",
        "sweep.train.total_timesteps.scale",
    ];
    if runs.len() < 2 {
        return Vec::new();
    }
    let all_keys: BTreeSet<&str> = runs
        .iter()
        .filter_map(|r| r["cfg"].as_object())
        .flat_map(|o| o.keys().map(String::as_str))
        .filter(|k| !IGNORE.contains(k))
        .collect();
    let mut diffs: Vec<String> = all_keys
        .into_iter()
        .filter(|k| {
            let first = runs[0]["cfg"].get(*k);
            runs.iter().skip(1).any(|r| r["cfg"].get(*k) != first)
        })
        .map(str::to_owned)
        .collect();
    diffs.sort_by_key(|k| {
        let rank = if k.starts_with("train.learning_rate")
            || k.starts_with("train.ent_coef")
            || k.starts_with("train.gamma")
            || k.starts_with("train.replay_ratio")
        {
            0
        } else if k.starts_with("train.") || k.starts_with("policy.") {
            1
        } else if k.starts_with("env.") {
            2
        } else {
            3
        };
        (rank, k.clone())
    });
    diffs
}

#[derive(Clone, Default)]
pub struct SweepSummary {
    pub key: String,
    pub label: String,
    pub env: String,
    pub box_name: String,
    pub metric_name: String,
    pub goal: String,
    pub history_path: String,
    pub max_runs: Option<u64>,
    pub gpus: Option<u64>,
    pub runs: Vec<usize>,
    pub best_run_idx: Option<usize>,
    pub done_count: usize,
    pub active_count: usize,
    pub best_score: Option<f32>,
    pub median_score: Option<f32>,
    pub best_target: Option<f32>,
    pub max_steps: u64,
}

impl SweepSummary {
    pub fn build(s: &State, key: String, mut idxs: Vec<usize>) -> Self {
        let first = &s.data.runs[idxs[0]];
        let env = field(first, "env").to_owned();
        let box_name = field(first, "box").to_owned();
        let metric_name = field(&first["cfg"], "sweep.metric").to_owned();
        let goal = field(&first["cfg"], "sweep.goal").to_owned();
        let history_path = field(&first["cfg"], "sweep.history_path").to_owned();
        let max_runs = field(&first["cfg"], "sweep.max_runs").parse::<u64>().ok();
        let gpus = field(&first["cfg"], "sweep.gpus").parse::<u64>().ok();
        let mut done_count = 0usize;
        let mut active_count = 0usize;
        let mut scores = Vec::new();
        let mut targets = Vec::new();
        let mut max_steps = 0u64;
        for &i in &idxs {
            let r = &s.data.runs[i];
            match r["status"].as_str() {
                Some("running") => active_count += 1,
                Some("done" | "early_stop" | "nan" | "sig") => done_count += 1,
                _ => {}
            }
            if let Some(sc) = s.value(r, "score") {
                scores.push(sc);
            }
            if let Some(tg) = final_score(r) {
                targets.push(tg);
            }
            max_steps = max_steps.max(r["latest_steps"].as_u64().unwrap_or(0));
        }
        scores.sort_by(f32::total_cmp);
        targets.sort_by(f32::total_cmp);
        let best_score = scores.last().copied();
        let median_score = if scores.is_empty() {
            None
        } else {
            Some(scores[scores.len() / 2])
        };
        let min_goal = goal.eq_ignore_ascii_case("minimize");
        let best_target = if min_goal {
            targets.first().copied()
        } else {
            targets.last().copied()
        };
        let best_run_idx = idxs
            .iter()
            .copied()
            .max_by(|&a, &b| {
                let ra = &s.data.runs[a];
                let rb = &s.data.runs[b];
                let sa = s.value(ra, "score").unwrap_or(f32::NEG_INFINITY);
                let sb = s.value(rb, "score").unwrap_or(f32::NEG_INFINITY);
                sa.total_cmp(&sb).then_with(|| {
                    ra["latest_steps"]
                        .as_u64()
                        .unwrap_or(0)
                        .cmp(&rb["latest_steps"].as_u64().unwrap_or(0))
                })
            });
        // Always keep sidebar trial list in numerical trial order (0, 1, 2, 3, 4, 5...)
        idxs.sort_by(|&a, &b| {
            let ra = &s.data.runs[a];
            let rb = &s.data.runs[b];
            let ta = sweep_trial_num(field(ra, "run_id"))
                .and_then(|v| v.parse::<u32>().ok())
                .unwrap_or(u32::MAX);
            let tb = sweep_trial_num(field(rb, "run_id"))
                .and_then(|v| v.parse::<u32>().ok())
                .unwrap_or(u32::MAX);
            ta.cmp(&tb).then_with(|| field(ra, "run_id").cmp(field(rb, "run_id")))
        });
        Self {
            label: display_sweep(&key),
            key,
            env,
            box_name,
            metric_name,
            goal,
            history_path,
            max_runs,
            gpus,
            runs: idxs,
            best_run_idx,
            done_count,
            active_count,
            best_score,
            median_score,
            best_target,
            max_steps,
        }
    }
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

pub fn leaderboard(s: &State, sweep_key: &str, layer: &mut Vec<El>, w: f32, h: f32) -> El {
    let Some(sw) = s.index.sweep_map.get(sweep_key) else {
        return el()
            .size(w, h)
            .center()
            .child(label("Sweep not visible in current filters", 14., MUTED));
    };
    let mut ranked = sw.runs.clone();
    let min_goal = sw.goal.eq_ignore_ascii_case("minimize");
    let sort_col = s.sweep_sort_col.as_str();
    let sort_asc = s.sweep_sort_asc;
    let cmp_opt_f64 = |a: Option<f64>, b: Option<f64>| -> std::cmp::Ordering {
        match (a, b) {
            (Some(x), Some(y)) => {
                if sort_asc {
                    x.total_cmp(&y)
                } else {
                    y.total_cmp(&x)
                }
            }
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => std::cmp::Ordering::Equal,
        }
    };
    ranked.sort_by(|&a, &b| {
        let ra = &s.data.runs[a];
        let rb = &s.data.runs[b];
        match sort_col {
            "trial" => {
                let ta = sweep_trial_num(field(ra, "run_id"))
                    .and_then(|v| v.parse::<u32>().ok())
                    .unwrap_or(u32::MAX);
                let tb = sweep_trial_num(field(rb, "run_id"))
                    .and_then(|v| v.parse::<u32>().ok())
                    .unwrap_or(u32::MAX);
                if sort_asc { ta.cmp(&tb) } else { tb.cmp(&ta) }
            }
            "status" => {
                let rank_st = |r: &Value| match r["status"].as_str() {
                    Some("running") => 0u8,
                    Some("done") => 1,
                    Some("early_stop") => 2,
                    _ => 3,
                };
                let oa = (rank_st(ra), field(ra, "status"));
                let ob = (rank_st(rb), field(rb, "status"));
                if sort_asc { oa.cmp(&ob) } else { ob.cmp(&oa) }
            }
            "target" => {
                let ta = final_score(ra).map(f64::from);
                let tb = final_score(rb).map(f64::from);
                match (ta, tb) {
                    (Some(x), Some(y)) => {
                        let natural = if min_goal { x.total_cmp(&y) } else { y.total_cmp(&x) };
                        if sort_asc { natural.reverse() } else { natural }
                    }
                    (Some(_), None) => std::cmp::Ordering::Less,
                    (None, Some(_)) => std::cmp::Ordering::Greater,
                    (None, None) => std::cmp::Ordering::Equal,
                }
            }
            "steps" => {
                let sa = ra["latest_steps"].as_u64().unwrap_or(0);
                let sb = rb["latest_steps"].as_u64().unwrap_or(0);
                if sort_asc { sa.cmp(&sb) } else { sb.cmp(&sa) }
            }
            "uptime" => {
                let ua = s.value(ra, "uptime").map(f64::from);
                let ub = s.value(rb, "uptime").map(f64::from);
                cmp_opt_f64(ua, ub)
            }
            k if k.starts_with("cfg:") => {
                let ck = &k[4..];
                let va = cfg_val_str(ra, ck);
                let vb = cfg_val_str(rb, ck);
                match (va.parse::<f64>(), vb.parse::<f64>()) {
                    (Ok(x), Ok(y)) if x.is_finite() && y.is_finite() => {
                        if sort_asc { x.total_cmp(&y) } else { y.total_cmp(&x) }
                    }
                    _ => {
                        if sort_asc { va.cmp(&vb) } else { vb.cmp(&va) }
                    }
                }
            }
            _ => {
                let sa = s.value(ra, "score").map(f64::from);
                let sb = s.value(rb, "score").map(f64::from);
                cmp_opt_f64(sa, sb)
            }
        }
    });

    // Header / vitals bar
    let mut bar = rect(w, 44., PANEL, 0.).child(rule(w, 1.).absolute(0., 43.));
    let mut x = 18.;
    if sw.active_count > 0 {
        bar = bar.child(live_spinner(12.).absolute(x, 16.));
        x += 18.;
    }
    bar = bar.child(
        label("SWEEP", 11., if sw.active_count > 0 { MINT } else { GOLD })
            .font(TextStyle::new(11., 600.))
            .absolute(x, 15.),
    );
    x += 50.;
    let name_w = (w - x - 560.).max(100.);
    let tip = if sw.history_path.is_empty() {
        sw.key.clone()
    } else {
        format!("{} ({})", sw.key, sw.history_path)
    };
    bar = bar.child(
        mono(&sw.label, 13.5, WHITE)
            .w(name_w)
            .truncate_fade()
            .help(tip)
            .absolute(x, 13.),
    );
    let mut sx = (w - 540.).max(x + name_w + 10.);
    let trials_txt = match sw.max_runs {
        Some(m) => format!("{}/{}", sw.runs.len(), m),
        None => format!("{}", sw.runs.len()),
    };
    let best_txt = sw.best_score.map(num).unwrap_or_else(|| "—".into());
    let med_txt = sw.median_score.map(num).unwrap_or_else(|| "—".into());
    let target_lbl = if sw.metric_name.is_empty() {
        "TARGET".to_owned()
    } else {
        sw.metric_name.to_uppercase()
    };
    let target_txt = sw.best_target.map(num).unwrap_or_else(|| "—".into());
    for (k, v, col, adv) in [
        ("TRIALS", trials_txt, WHITE, 68.),
        ("ACTIVE", sw.active_count.to_string(), if sw.active_count > 0 { MINT } else { MUTED }, 58.),
        ("BEST", best_txt, MINT, 64.),
        ("MED", med_txt, ICE, 60.),
        (target_lbl.as_str(), target_txt, GOLD, 74.),
    ] {
        bar = bar
            .child(mono(k, 10., MUTED).absolute(sx, 8.))
            .child(mono(v, 13., col).absolute(sx, 21.));
        sx += adv;
    }
    let sw_filter = sw.key.clone();
    bar = bar
        .child(
            action("Filter", 56., s.selection.filters[3] == sw.key)
                .help("Filter sidebar and Curves to this sweep only".to_owned())
                .on_press(move |s: &mut State| {
                    if s.selection.filters[3] == sw_filter {
                        s.selection.filters[3].clear();
                    } else {
                        s.selection.filters[3] = sw_filter.clone();
                    }
                    s.selection_changed();
                })
                .absolute(w - 196., 7.),
        )
        .child(
            action("2×3 Grid", 68., false)
                .on_press(|s: &mut State| s.navigate(2, None, None))
                .absolute(w - 138., 7.),
        )
        .child(
            action("Overview", 68., false)
                .on_press(|s: &mut State| s.navigate(0, None, None))
                .absolute(w - 66., 7.),
        );

    let chart_h = (h * 0.43).clamp(190., 340.);
    let chart_el = plots::curves_scoped(s, &ranked, layer, w, chart_h, Some(sweep_key));

    // Leaderboard table
    let tbl_y = 44. + chart_h;
    let tbl_h = (h - tbl_y).max(120.);
    let run_refs: Vec<&Value> = ranked.iter().map(|&i| &s.data.runs[i]).collect();
    let hp_keys = diff_cfg_keys(&run_refs);
    let fixed_cols_w = 84. + 82. + 74. + 84. + 74. + 72. + 36.;
    let max_hps = ((w - fixed_cols_w).max(0.) / 96.).floor() as usize;
    let shown_hps = &hp_keys[..hp_keys.len().min(max_hps.min(5))];
    let hp_w = if shown_hps.is_empty() {
        0.
    } else {
        ((w - fixed_cols_w) / shown_hps.len() as f32).clamp(80., 130.)
    };

    let mut tbl = el()
        .size(w, tbl_h)
        .child(rect(w, 40., PANEL, 0.).absolute(0., 0.))
        .child(rule(w, 1.).absolute(0., 0.))
        .child(label("Leaderboard", 14.5, WHITE).absolute(18., 11.))
        .child(
            mono(
                format!(
                    "{} trials · {} done{}{}{}",
                    sw.runs.len(),
                    sw.done_count,
                    sw.gpus.map(|g| format!(" · {g} GPU{}", if g == 1 { "" } else { "s" })).unwrap_or_default(),
                    if sw.box_name.is_empty() { "" } else { " · " },
                    sw.box_name
                ),
                11.5,
                MUTED,
            )
            .w((w - 420.).max(80.))
            .truncate_fade()
            .absolute(114., 13.),
        );
    for (i, (t, key, def_asc)) in [
        ("Trial", "trial", true),
        ("Score", "score", false),
        ("Target", "target", false),
        ("Steps", "steps", false),
    ]
    .into_iter()
    .enumerate()
    {
        let active = s.sweep_sort_col == key;
        let k_s = key.to_owned();
        tbl = tbl.child(
            link(t, 56., active)
                .on_press(move |s: &mut State| {
                    if s.sweep_sort_col == k_s {
                        s.sweep_sort_asc = !s.sweep_sort_asc;
                    } else {
                        s.sweep_sort_col = k_s.clone();
                        s.sweep_sort_asc = def_asc;
                    }
                })
                .absolute(w - 248. + i as f32 * 58., 5.),
        );
    }

    // Clickable sortable column header row
    let hdr_y = 40.;
    let mut hdr = rect(w, 26., BG, 0.).child(rule(w, 1.).absolute(0., 25.));
    let mut cx = 18.;
    let cols: &[(&str, &str, f32)] = &[
        ("TRIAL", "trial", 84.),
        ("STATUS", "status", 82.),
        ("SCORE", "score", 74.),
        (
            if sw.metric_name.is_empty() {
                "TARGET"
            } else {
                sw.metric_name.as_str()
            },
            "target",
            84.,
        ),
        ("STEPS", "steps", 74.),
        ("UPTIME", "uptime", 72.),
    ];
    for &(name, sort_k, cw) in cols {
        let active = !sort_k.is_empty() && s.sweep_sort_col == sort_k;
        let arrow = if active {
            if s.sweep_sort_asc { " ▴" } else { " ▾" }
        } else {
            ""
        };
        let txt = format!("{}{arrow}", name.to_uppercase());
        if sort_k.is_empty() {
            hdr = hdr.child(mono(txt, 10.5, MUTED).w(cw - 6.).truncate_fade().absolute(cx, 6.));
        } else {
            let sk = sort_k.to_owned();
            hdr = hdr.child(
                el().size(cw - 4., 22.)
                    .radius(3.)
                    .hover_fill(c(RAISED))
                    .child(
                        mono(txt, 10.5, if active { PRIMARY } else { MUTED })
                            .w(cw - 8.)
                            .truncate_fade()
                            .absolute(2., 4.),
                    )
                    .help(format!("Sort by {name}"))
                    .on_press(move |s: &mut State| {
                        if s.sweep_sort_col == sk {
                            s.sweep_sort_asc = !s.sweep_sort_asc;
                        } else {
                            s.sweep_sort_col = sk.clone();
                            s.sweep_sort_asc = matches!(sk.as_str(), "trial" | "status");
                        }
                    })
                    .absolute(cx - 2., 2.),
            );
        }
        cx += cw;
    }
    for k in shown_hps {
        let sk = format!("cfg:{k}");
        let active = s.sweep_sort_col == sk;
        let arrow = if active {
            if s.sweep_sort_asc { " ▴" } else { " ▾" }
        } else {
            ""
        };
        let txt = format!("{}{arrow}", short_param(k));
        hdr = hdr.child(
            el().size(hp_w - 4., 22.)
                .radius(3.)
                .hover_fill(c(RAISED))
                .child(
                    mono(txt, 10.5, if active { PRIMARY } else { MUTED })
                        .w(hp_w - 10.)
                        .truncate_fade()
                        .absolute(2., 4.),
                )
                .help(format!("Sort by {k}"))
                .on_press(move |s: &mut State| {
                    if s.sweep_sort_col == sk {
                        s.sweep_sort_asc = !s.sweep_sort_asc;
                    } else {
                        s.sweep_sort_col = sk.clone();
                        s.sweep_sort_asc = false;
                    }
                })
                .absolute(cx - 2., 2.),
        );
        cx += hp_w;
    }
    tbl = tbl.child(hdr.absolute(0., hdr_y));

    let body_y = hdr_y + 26.;
    let body_h = (tbl_h - body_y).max(40.);
    let row_h = 34.;
    let mut rows = scroll("sweep-board", w, body_h);
    let best_sc = sw.best_score;
    for &idx in &ranked {
        let r = &s.data.runs[idx];
        let hash = id(r).to_owned();
        let running = r["status"] == "running";
        let score_v = s.value(r, "score");
        let target_v = final_score(r);
        let steps_v = r["latest_steps"].as_u64().unwrap_or(0) as f32;
        let uptime_v = s.value(r, "uptime").unwrap_or(0.);
        let is_best = score_v.is_some()
            && best_sc.is_some_and(|b| (score_v.unwrap() - b).abs() < 1e-4);
        let mut row = rect(w, row_h, if is_best { 0x111722 } else { BG }, 0.)
            .hover_fill(c(RAISED))
            .child(rule(w, 1.).absolute(0., row_h - 1.));
        let mut rx = 18.;
        let t_lbl = trial_label(r);
        row = row.child(
            mono(t_lbl, 12.5, if is_best { GOLD } else { 0xd0d9e6 })
                .w(78.)
                .truncate_fade()
                .help(format!("{} — click to inspect run", field(r, "run_id")))
                .absolute(rx, 9.),
        );
        rx += 84.;
        if running {
            row = row
                .child(live_spinner(10.).absolute(rx, 12.))
                .child(mono("live", 11.5, MINT).absolute(rx + 15., 9.));
        } else {
            let st = field(r, "status");
            let scol = if st == "done" { MUTED } else { GOLD };
            row = row.child(mono(st, 11.5, scol).absolute(rx, 9.));
        }
        rx += 82.;
        let score_s = score_v.map(num).unwrap_or_else(|| "—".into());
        row = row.child(
            mono(score_s, 12.5, if is_best { MINT } else { WHITE })
                .w(68.)
                .truncate_fade()
                .absolute(rx, 9.),
        );
        rx += 74.;
        let target_s = target_v.map(num).unwrap_or_else(|| "—".into());
        row = row.child(
            mono(target_s, 12., if target_v.is_some() { GOLD } else { MUTED })
                .w(78.)
                .truncate_fade()
                .absolute(rx, 9.),
        );
        rx += 84.;
        row = row.child(mono(num(steps_v), 12., MUTED).absolute(rx, 9.));
        rx += 74.;
        row = row.child(mono(fmt_dur(uptime_v), 12., MUTED).absolute(rx, 9.));
        rx += 72.;
        for k in shown_hps {
            let val = cfg_val_str(r, k);
            row = row.child(
                mono(&val, 11.5, 0xb8c4d6)
                    .w(hp_w - 8.)
                    .truncate_fade()
                    .help(format!("{k} = {val}"))
                    .absolute(rx, 9.),
            );
            rx += hp_w;
        }
        rows = rows.child(row.key(format!("sw-row-{hash}")).on_press(move |s: &mut State| {
            s.select_single_run(&hash, true);
        }));
    }
    tbl = tbl.child(rows.absolute(0., body_y));

    el().size(w, h)
        .child(bar.absolute(0., 0.))
        .child(chart_el.absolute(0., 44.))
        .child(tbl.absolute(0., tbl_y))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn groups_sweeps_from_history_path_and_formats_trials() {
        let r = json!({
            "run_id": "sweep_1798009147956_0002",
            "env": "craftax",
            "box": "craftax_4x4090_ca998",
            "cfg": {"sweep.history_path": "logs/craftax/r2_t0011_ft5b_sweep.history"}
        });
        assert_eq!(sweep_id(&r).as_deref(), Some("r2_t0011_ft5b_sweep"));
        assert_eq!(display_sweep("r2_t0011_ft5b_sweep"), "r2_t0011_ft5b");
        assert_eq!(trial_label(&r), "#0002");
        assert_eq!(run_display(&r), "r2_t0011_f… #0002");

        let plain = json!({
            "run_id": "v9_rescnn_1024x4_20b",
            "env": "craftax",
            "cfg": {"sweep.history_path": "None"}
        });
        assert_eq!(sweep_id(&plain), None);
        assert_eq!(group_key(&plain), "craftax");
        assert_eq!(trial_label(&plain), "v9_rescnn_1024x4_20b");
    }

    #[test]
    fn fallback_groups_unnamed_sweep_runs() {
        let r = json!({
            "run_id": "sweep_1797877860080_0000",
            "env": "craftax",
            "box": "unix-2",
            "cfg": {"sweep.history_path": "None"}
        });
        assert_eq!(sweep_id(&r).as_deref(), Some("craftax_sweep"));
        assert_eq!(trial_label(&r), "#0000");
    }

    #[test]
    fn detects_only_differing_hyperparams() {
        let a = json!({"cfg": {"base.run_id": "a", "train.learning_rate": "1e-4", "train.gamma": "0.99"}});
        let b = json!({"cfg": {"base.run_id": "b", "train.learning_rate": "3e-4", "train.gamma": "0.99"}});
        assert_eq!(diff_cfg_keys(&[&a, &b]), vec!["train.learning_rate"]);
    }
}
