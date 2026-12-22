use super::*;
use rune_kit::{Cell, Table, TableColumn, TableStyle};

fn download(cp: &Value, name: String) -> Cell {
    let path = field(cp, "download_url").to_owned();
    let size = cp["file_bytes"].as_u64();
    if !path.starts_with("/api/checkpoints/download?") {
        return Cell::text("—");
    }
    Cell::el(
        action("Download", 98., true).on_press(move |s: &mut State| {
            let (h, hub, path, name) = (s.handle.clone(), s.hub(), path.clone(), name.clone());
            s.notice = "Downloading…".into();
            spawn(async move {
                let message = hub.download(path, name, size).await.unwrap_or_else(|e| e);
                h.update(move |s, _| s.notice = message);
            })
        }),
    )
}
fn files(s: &State, w: f32) -> El {
    if s.data.checkpoints.is_empty() {
        return label("No checkpoints for this run", 14., MUTED);
    }
    let mut table = Table::new_static(
        |s: &State| s.data.checkpoints.len(),
        |_: &State, i| i.to_string().into(),
    )
    .key("checkpoints");
    for (key, width) in [
        ("File", w - 660.),
        ("Tag", 122.),
        ("Steps", 122.),
        ("Epoch", 108.),
        ("Size", 130.),
        ("Download", 130.),
    ] {
        table = table.column(TableColumn::new(key, key).width(width));
    }
    let mut style = TableStyle::from_kit(kit());
    style.row_height = 46.;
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
            Cell::text(match col {
                "File" => name,
                "Tag" => return Cell::el(label(field(cp, "tag"), 13., WHITE)),
                "Steps" => num(cp["agent_steps"].as_f64().unwrap_or_default() as f32),
                "Epoch" => cp["epoch"].to_string(),
                "Size" if bytes < 1048576. => format!("{:.1} KiB", bytes / 1024.),
                "Size" => format!("{:.1} MiB", bytes / 1048576.),
                _ => return download(cp, name),
            })
            .mono()
        })
        .build(s, kit())
        .size(w - 48., 176.)
}
fn diff(s: &State, runs: &[&Value], page: usize, w: f32, h: f32) -> El {
    let keys = runs
        .iter()
        .flat_map(|r| r["cfg"].as_object().into_iter().flat_map(|o| o.keys()))
        .collect::<BTreeSet<_>>();
    let shown = runs.iter().skip(page * 4).take(4);
    let rows: Vec<_> = keys
        .into_iter()
        .map(|k| {
            let changed = runs
                .iter()
                .any(|r| r["cfg"].get(k) != runs[0]["cfg"].get(k));
            let mut row = vec![k.clone()];
            for r in shown.clone() {
                let v = &r["cfg"][k];
                row.push(if v.is_null() {
                    "—".into()
                } else {
                    v.as_str()
                        .map(str::to_owned)
                        .unwrap_or_else(|| v.to_string())
                });
            }
            (row, changed)
        })
        .collect();
    let count = rows.len();
    let mut table = Table::new_static(move |_: &State| count, |_: &State, i| i.to_string().into())
        .key(format!("config-{page}"))
        .column(TableColumn::new("0", "Parameter").width(220.));
    for (i, r) in shown.enumerate() {
        table = table.column(TableColumn::new((i + 1).to_string(), field(r, "run_id")).flex(1.));
    }
    let mut style = TableStyle::from_kit(kit());
    style.row_height = 38.;
    style.cell_pad = 0.;
    table
        .style(style)
        .cell(move |_, i, col| {
            let (row, changed) = &rows[i];
            let value = &row[col.parse::<usize>().unwrap()];
            Cell::el(
                el().w_full()
                    .h(38.)
                    .child(
                        el().w_full()
                            .h(1.)
                            .fill(c(0xffffff).alpha(0.06))
                            .absolute(0., 37.),
                    )
                    .child(
                        mono(
                            value,
                            13.,
                            if *changed && col != "0" {
                                0xd4b985
                            } else {
                                WHITE
                            },
                        )
                        .help(value.clone())
                        .w_full()
                        .truncate_fade()
                        .absolute(0., 10.),
                    ),
            )
        })
        .build(s, kit())
        .size(w - 48., h - 348.)
}
pub fn checkpoints(s: &State, runs: &[&Value], w: f32, h: f32) -> El {
    let pages = runs.len().div_ceil(4).max(1);
    let page = s.page.min(pages - 1);
    el().size(w, h)
        .child(title("Checkpoints").absolute(24., 19.))
        .child(label(short(focused(s), 24), 14., MUTED).absolute(190., 25.))
        .child(label(short(&s.notice, 48), 12., GOLD).absolute(535., 26.))
        .child(files(s, w).absolute(24., 68.))
        .child(rule(w, 1.).absolute(0., 264.))
        .child(title("Config diff").absolute(24., 282.))
        .child(label("Different across selected runs", 13., GOLD).absolute(175., 287.))
        .child(
            action("‹", 35., false)
                .on_press(move |s: &mut State| s.page = (page + pages - 1) % pages)
                .absolute(w - 166., 283.),
        )
        .child(mono(format!("{} / {}", page + 1, pages), 12., MUTED).absolute(w - 114., 290.))
        .child(
            action("›", 35., false)
                .on_press(move |s: &mut State| s.page = (page + 1) % pages)
                .absolute(w - 60., 283.),
        )
        .child(diff(s, runs, page, w, h).absolute(24., 340.))
}
