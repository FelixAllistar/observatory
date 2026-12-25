use super::*;
use rune_kit::{Cell, Table, TableColumn, TableStyle};

fn actions_cell(cp: &Value, name: String) -> Cell {
    let raw_path = field(cp, "path").to_owned();
    let dl_path = field(cp, "download_url").to_owned();
    let size = cp["file_bytes"].as_u64();
    let mut row = el().size(182., 34.);
    let cp_path = raw_path.clone();
    row = row.child(
        el().size(86., 26.)
            .radius(4.)
            .fill(c(0x162436))
            .border(1., c(0x2d4a66))
            .hover_fill(c(0x1e324a))
            .center()
            .help(format!("Copy checkpoint path: {raw_path}"))
            .child(mono("Copy Path", 11., ICE))
            .on_press(move |s: &mut State, tx: &mut rune::Tx| {
                tx.copy(cp_path.clone());
                s.notice = format!("Copied {cp_path}");
            })
            .absolute(0., 4.),
    );
    if dl_path.starts_with("/api/checkpoints/download?") {
        row = row.child(
            el().size(84., 26.)
                .radius(4.)
                .fill(c(PANEL))
                .border(1., c(EDGE))
                .hover_fill(c(RAISED))
                .center()
                .child(mono("Download", 11., MUTED))
                .on_press(move |s: &mut State| {
                    let (h, hub, path, name) =
                        (s.handle.clone(), s.hub(), dl_path.clone(), name.clone());
                    s.notice = "Downloading…".into();
                    spawn(async move {
                        let message = hub.download(path, name, size).await.unwrap_or_else(|e| e);
                        h.update(move |s, _| s.notice = message);
                    })
                })
                .absolute(92., 4.),
        );
    }
    Cell::el(row)
}

fn hyper_ribbon(s: &State, w: f32) -> El {
    let Some(r) = s.data.runs.iter().find(|r| id(r) == s.data.focus) else {
        return el().size(w, 26.);
    };
    let mut bar = rect(w, 26., PANEL, 0.).child(rule(w, 1.).absolute(0., 25.));
    let items = [
        ("lr", "train.learning_rate"),
        ("batch", "train.minibatch_size"),
        ("hidden", "policy.hidden_size"),
        ("layers", "policy.num_layers"),
        ("gamma", "train.gamma"),
        ("ent", "train.ent_coef"),
        ("ckpt_int", "base.checkpoint_interval"),
    ];
    let mut x = 24.;
    for (lbl, key) in items {
        let raw = field(&r["cfg"], key);
        if raw.is_empty() {
            continue;
        }
        let val = raw
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite())
            .map(|v| {
                let a = v.abs();
                if a == 0.0 {
                    "0".into()
                } else if a < 0.001 || a >= 1e6 {
                    format!("{v:.2e}")
                } else if a < 1.0 {
                    format!("{v:.4}")
                } else {
                    num(v as f32)
                }
            })
            .unwrap_or_else(|| short(raw, 14));
        let span = (lbl.len() + val.len() + 2) as f32 * 7.2 + 16.;
        if x + span > w - 16. {
            break;
        }
        bar = bar
            .child(mono(lbl, 11., MUTED).absolute(x, 6.))
            .child(mono(val, 11.5, WHITE).absolute(x + (lbl.len() + 1) as f32 * 7.0, 6.));
        x += span;
    }
    bar
}

fn files(s: &State, w: f32) -> El {
    if s.data.checkpoints.is_empty() {
        return label("No checkpoints saved for this run yet", 13.5, MUTED);
    }
    let mut table = Table::new_static(
        |s: &State| s.data.checkpoints.len(),
        |_: &State, i| i.to_string().into(),
    )
    .key("checkpoints");
    for (key, width) in [
        ("File", (w - 670.).max(180.)),
        ("Tag", 104.),
        ("Steps", 110.),
        ("Epoch", 94.),
        ("Size", 110.),
        ("Action", 196.),
    ] {
        table = table.column(TableColumn::new(key, key).width(width));
    }
    let mut style = TableStyle::from_kit(kit());
    style.row_height = 42.;
    table
        .style(style)
        .cell(|s, i, col| {
            let cp = &s.data.checkpoints[s.data.checkpoints.len() - 1 - i];
            let name = field(cp, "path")
                .rsplit('/')
                .next()
                .unwrap_or_default()
                .to_owned();
            let bytes = cp["file_bytes"].as_f64().unwrap_or_default();
            let tag = field(cp, "tag");
            match col {
                "File" => Cell::text(name).mono(),
                "Tag" => {
                    let is_best = tag.eq_ignore_ascii_case("best") || tag.eq_ignore_ascii_case("final");
                    Cell::el(
                        el().size(76., 22.)
                            .radius(3.)
                            .fill(c(if is_best { 0x132b26 } else { PANEL }))
                            .border(1., c(if is_best { 0x215247 } else { EDGE }))
                            .center()
                            .child(mono(tag, 11., if is_best { MINT } else { MUTED })),
                    )
                }
                "Steps" => Cell::text(num(cp["agent_steps"].as_f64().unwrap_or_default() as f32)).mono(),
                "Epoch" => Cell::text(cp["epoch"].to_string()).mono(),
                "Size" if bytes < 1048576. => Cell::text(format!("{:.1} KiB", bytes / 1024.)).mono(),
                "Size" => Cell::text(format!("{:.1} MiB", bytes / 1048576.)).mono(),
                _ => actions_cell(cp, name),
            }
        })
        .build(s, kit())
        .size(w - 48., 162.)
}

fn diff(s: &State, runs: &[&Value], page: usize, w: f32, h: f32) -> El {
    let q = s.cfg_search.text.trim().to_lowercase();
    let keys = runs
        .iter()
        .flat_map(|r| r["cfg"].as_object().into_iter().flat_map(|o| o.keys()))
        .filter(|k| q.is_empty() || k.to_lowercase().contains(&q))
        .collect::<BTreeSet<_>>();
    let shown: Vec<&Value> = runs.iter().copied().skip(page * 4).take(4).collect();
    let mut rows: Vec<(Vec<String>, bool)> = keys
        .into_iter()
        .filter_map(|k| {
            let changed = shown.len() > 1
                && shown
                    .iter()
                    .any(|r| r["cfg"].get(k) != shown[0]["cfg"].get(k));
            if s.cfg_diffs_only && shown.len() > 1 && !changed {
                return None;
            }
            let mut row = vec![k.clone()];
            for r in &shown {
                let v = &r["cfg"][k];
                row.push(if v.is_null() {
                    "—".into()
                } else {
                    v.as_str()
                        .map(str::to_owned)
                        .unwrap_or_else(|| v.to_string())
                });
            }
            Some((row, changed))
        })
        .collect();
    // Always float changed parameters to the top!
    rows.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0[0].cmp(&b.0[0])));
    let count = rows.len();
    if count == 0 {
        return el()
            .size(w - 48., (h - 356.).max(80.))
            .center()
            .child(label(
                if s.cfg_diffs_only && runs.len() > 1 {
                    "All matching parameters are identical across selected runs"
                } else {
                    "No matching parameters"
                },
                13.5,
                MUTED,
            ));
    }
    let mut table = Table::new_static(move |_: &State| count, |_: &State, i| i.to_string().into())
        .key(format!(
            "config-{page}-{}-{}",
            s.cfg_diffs_only,
            s.cfg_search.text.len()
        ))
        .column(TableColumn::new("0", "Parameter").width(220.));
    for (i, r) in shown.iter().enumerate() {
        table = table.column(
            TableColumn::new((i + 1).to_string(), sweeps::run_display(r)).flex(1.),
        );
    }
    let mut style = TableStyle::from_kit(kit());
    style.row_height = 34.;
    style.cell_pad = 0.;
    table
        .style(style)
        .cell(move |_, i, col| {
            let (row, changed) = &rows[i];
            let ci = col.parse::<usize>().unwrap();
            let value = &row[ci];
            Cell::el(
                el().w_full()
                    .h(34.)
                    .fill(if *changed {
                        c(0x121926)
                    } else {
                        c(BG)
                    })
                    .child(
                        el().w_full()
                            .h(1.)
                            .fill(c(0xffffff).alpha(0.06))
                            .absolute(0., 33.),
                    )
                    .child(
                        mono(
                            value,
                            12.5,
                            if *changed && ci > 0 {
                                GOLD
                            } else if *changed {
                                ICE
                            } else {
                                WHITE
                            },
                        )
                        .help(value.clone())
                        .w_full()
                        .truncate_fade()
                        .absolute(4., 8.),
                    ),
            )
        })
        .build(s, kit())
        .size(w - 48., (h - 356.).max(120.))
}

pub fn checkpoints(s: &State, runs: &[&Value], w: f32, h: f32) -> El {
    let top_h = 244.;
    let bot_h = (h - top_h).max(200.);
    let pages = runs.len().div_ceil(4).max(1);
    let page = s.page.min(pages - 1);
    let total_bytes: u64 = s
        .data
        .checkpoints
        .iter()
        .filter_map(|cp| cp["file_bytes"].as_u64())
        .sum();
    let snap_meta = format!(
        "{} snapshots · {:.1} MiB total",
        s.data.checkpoints.len(),
        total_bytes as f64 / 1048576.0
    );
    let top_panel = rect(w, top_h, BG, 0.)
        .child(rect(w, 42., PANEL, 0.).absolute(0., 0.))
        .child(rule(w, 1.).absolute(0., 41.))
        .child(rule(w, 1.).absolute(0., top_h - 1.))
        .child(
            label("Checkpoints", 15., WHITE)
                .font(TextStyle::new(15., 600.))
                .absolute(18., 11.),
        )
        .child(
            el().size(240., 22.)
                .radius(4.)
                .fill(c(SURFACE_LOWEST))
                .border(1., c(EDGE))
                .child(
                    mono(short(focused(s), 30), 11.5, PRIMARY)
                        .w(224.)
                        .truncate_fade()
                        .absolute(8., 3.),
                )
                .absolute(126., 10.),
        )
        .child(label(short(&s.notice, 48), 11.5, MINT).absolute(380., 14.))
        .child(right(snap_meta, 11.5, MUTED, 220.).absolute(w - 238., 14.))
        .child(hyper_ribbon(s, w).absolute(0., 42.))
        .child(files(s, w).absolute(16., 74.));

    let bot_panel = rect(w, bot_h, BG, 0.)
        .child(rect(w, 42., PANEL, 0.).absolute(0., 0.))
        .child(rule(w, 1.).absolute(0., 41.))
        .child(
            label("Config diff", 15., WHITE)
                .font(TextStyle::new(15., 600.))
                .absolute(18., 11.),
        )
        .child(
            label(
                format!("Comparing {} selected runs", runs.len()),
                11.5,
                MUTED,
            )
            .absolute(118., 15.),
        )
        .child(
            text_input(&s.cfg_search, TextStyle::new(12., 400.))
                .key("cfg-search")
                .size(176., 24.)
                .padding(5.)
                .radius(4.)
                .fill(c(SURFACE_LOWEST))
                .border(1., c(EDGE))
                .color(c(WHITE))
                .placeholder("Filter parameters…", c(MUTED))
                .on_edit(|s: &mut State| &mut s.cfg_search)
                .absolute(w - 434., 9.),
        )
        .child(
            pill("Diffs only", 88., s.cfg_diffs_only)
                .on_press(|s: &mut State| s.cfg_diffs_only = !s.cfg_diffs_only)
                .absolute(w - 248., 9.),
        )
        .child(
            action("‹", 32., false)
                .on_press(move |s: &mut State| s.page = (page + pages - 1) % pages)
                .absolute(w - 148., 6.),
        )
        .child(mono(format!("{} / {}", page + 1, pages), 11.5, MUTED).absolute(w - 106., 14.))
        .child(
            action("›", 32., false)
                .on_press(move |s: &mut State| s.page = (page + 1) % pages)
                .absolute(w - 52., 6.),
        )
        .child(diff(s, runs, page, w, bot_h + 308.).absolute(16., 48.));

    el().size(w, h)
        .child(top_panel.absolute(0., 0.))
        .child(bot_panel.absolute(0., top_h))
}
