use super::*;

pub struct Launch {
    binary: TextEdit,
    checkpoint: Option<u64>,
    status: Status,
    generation: u64,
    pub view_mode: usize, // 0 = Structured Report, 1 = Raw Report, 2 = Live Frame
}
enum Status {
    Idle,
    Pending,
    Finished(Result<String>),
}
impl Default for Launch {
    fn default() -> Self {
        Self {
            binary: TextEdit::new(""),
            checkpoint: None,
            status: Status::Idle,
            generation: 0,
            view_mode: 0,
        }
    }
}
impl Launch {
    pub fn reset(&mut self) {
        self.generation += 1;
        self.checkpoint = None;
        self.status = Status::Idle;
    }
    pub fn select(&mut self, v: &str) {
        self.checkpoint = v.parse().ok();
    }
}

fn current(s: &State) -> Option<&Value> {
    s.data
        .checkpoints
        .iter()
        .find(|cp| s.eval.checkpoint.is_some() && cp["id"].as_u64() == s.eval.checkpoint)
        .or(s.data.checkpoints.last())
}

fn start(s: &mut State) {
    if matches!(s.eval.status, Status::Pending) {
        return;
    }
    let Some(id) = current(s).and_then(|cp| cp["id"].as_u64()) else {
        s.eval.status = Status::Finished(Err("Select a run with a checkpoint".into()));
        return;
    };
    let bin = s.eval.binary.text.trim().to_owned();
    if bin.is_empty() {
        s.eval.status = Status::Finished(Err("Enter an eval binary path".into()));
        return;
    }
    let (hub, handle, run, generation) = (
        s.hub(),
        s.handle.clone(),
        s.data.focus.clone(),
        s.eval.generation,
    );
    s.eval.status = Status::Pending;
    spawn(async move {
        let result = hub.launch(run, bin, id).await;
        handle.update(move |s, _| {
            if generation == s.eval.generation {
                s.eval.status = Status::Finished(result);
            }
        });
    });
}

fn controls(s: &State, layer: &mut Vec<El>, width: f32) -> El {
    let describe = |cp: &Value| {
        format!(
            "{} · {} · {}",
            cp["id"],
            field(cp, "tag"),
            num(cp["agent_steps"].as_f64().unwrap_or_default() as f32)
        )
    };
    let opts = s
        .data
        .checkpoints
        .iter()
        .rev()
        .map(|cp| rune_kit::SelectOption::new(cp["id"].to_string(), describe(cp)));
    let id = current(s).map(|cp| cp["id"].to_string());
    let picker = rune_kit::Select::options("checkpoint", opts)
        .current(id.as_deref())
        .placeholder("No checkpoint");
    let (status, color) = match &s.eval.status {
        Status::Idle => ("", MUTED),
        Status::Pending => ("Launching…", GOLD),
        Status::Finished(Ok(v)) => (v.as_str(), MINT),
        Status::Finished(Err(e)) => (e.as_str(), GOLD),
    };
    let bin_w = (width - 420.).clamp(180., 380.);
    let mut bar = el()
        .size(width, 46.)
        .child(mono("CKPT", 10., MUTED).absolute(16., 15.))
        .child(select(s, layer, Menu::Checkpoint, 174., picker).absolute(56., 7.))
        .child(mono("BIN", 10., MUTED).absolute(242., 15.))
        .child(
            text_input(&s.eval.binary, TextStyle::new(12.5, 400.))
                .size(bin_w, 26.)
                .padding(5.)
                .radius(4.)
                .fill(c(SURFACE_LOWEST))
                .border(1., c(EDGE))
                .color(c(WHITE))
                .placeholder("/path/to/eval_bin", c(MUTED))
                .on_edit(|s: &mut State| &mut s.eval.binary)
                .key("binary")
                .absolute(272., 9.),
        )
        .child(
            pill("Start Eval", 92., true)
                .on_press(start)
                .key("start-eval")
                .absolute(282. + bin_w, 10.),
        );
    if !status.is_empty() {
        bar = bar.child(
            label(status, 11.5, color)
                .w((width - (386. + bin_w)).max(80.))
                .truncate_fade()
                .help(status.to_owned())
                .absolute(384. + bin_w, 14.),
        );
    }
    bar
}

struct BarItem {
    label: String,
    pct: f32,
    detail: String,
}

enum ReportBlock {
    Heading(String),
    Subheading(String),
    Kpis(Vec<(String, String)>),
    Bars { items: Vec<BarItem>, cols: usize },
    Text(String, bool), // (text, is_mono)
}

fn parse_pct_bar(line: &str) -> Option<BarItem> {
    let trimmed = line.trim();
    let colon = trimmed.find(':')?;
    let lhs = trimmed[..colon].trim();
    let rhs = trimmed[colon + 1..].trim();
    if lhs.is_empty() || rhs.is_empty() || lhs.len() > 54 {
        return None;
    }
    let pct_idx = rhs.find('%')?;
    let num_part = rhs[..pct_idx].trim();
    // Require the percentage to be at the start of RHS (e.g. `82.04% (avg ...)` or `99.41%`)
    let pct = num_part.parse::<f32>().ok()?;
    if !(0.0..=100.5).contains(&pct) {
        return None;
    }
    let detail = rhs[pct_idx + 1..].trim().to_owned();
    Some(BarItem {
        label: lhs.to_owned(),
        pct: pct.clamp(0.0, 100.0),
        detail,
    })
}

fn parse_structured_report(raw: &str) -> Vec<ReportBlock> {
    // 1. Native JSON report support (extensible per-env structured hook)
    if let Ok(v) = serde_json::from_str::<Value>(raw.trim()) {
        if v.is_object() {
            let mut out = Vec::new();
            if let Some(t) = v["title"].as_str().filter(|s| !s.is_empty()) {
                out.push(ReportBlock::Heading(t.to_owned()));
            }
            if let Some(sum) = v["summary"].as_object() {
                let kpis: Vec<(String, String)> = sum
                    .iter()
                    .map(|(k, val)| {
                        let s = val
                            .as_str()
                            .map(str::to_owned)
                            .unwrap_or_else(|| val.to_string());
                        (k.clone(), s)
                    })
                    .collect();
                if !kpis.is_empty() {
                    out.push(ReportBlock::Kpis(kpis));
                }
            }
            if let Some(bars) = v["bars"].as_array() {
                let items: Vec<BarItem> = bars
                    .iter()
                    .filter_map(|b| {
                        let lbl = b["label"].as_str()?.to_owned();
                        let pct = b["pct"].as_f64()? as f32;
                        let detail = b["detail"].as_str().unwrap_or("").to_owned();
                        Some(BarItem {
                            label: lbl,
                            pct: pct.clamp(0.0, 100.0),
                            detail,
                        })
                    })
                    .collect();
                if !items.is_empty() {
                    let cols = if items.len() > 14 { 2 } else { 1 };
                    out.push(ReportBlock::Bars { items, cols });
                }
            }
            if let Some(secs) = v["sections"].as_array() {
                for sec in secs {
                    if let Some(h) = sec["heading"].as_str() {
                        out.push(ReportBlock::Subheading(h.to_owned()));
                    }
                    if let Some(body) = sec["body"].as_str() {
                        out.push(ReportBlock::Text(body.to_owned(), false));
                    }
                }
            }
            if !out.is_empty() {
                return out;
            }
        }
    }

    // 2. Smart Markdown / Autopsy text parser (handles Craftax autopsy, NetHack, generic MD)
    let mut blocks: Vec<ReportBlock> = Vec::new();
    let mut kpis: Vec<(String, String)> = Vec::new();
    let mut bars: Vec<BarItem> = Vec::new();
    let mut para_lines: Vec<String> = Vec::new();
    let mut in_summary = false;
    let mut seen_structured = false;

    let flush_para = |para: &mut Vec<String>, out: &mut Vec<ReportBlock>| {
        if !para.is_empty() {
            let joined = para.join("\n");
            let is_mono = para.iter().any(|l| l.contains('|') || l.contains(':'));
            out.push(ReportBlock::Text(joined, is_mono));
            para.clear();
        }
    };
    let flush_bars = |b: &mut Vec<BarItem>, out: &mut Vec<ReportBlock>| {
        if !b.is_empty() {
            let items = std::mem::take(b);
            let cols = if items.len() > 12 { 2 } else { 1 };
            out.push(ReportBlock::Bars { items, cols });
        }
    };
    let flush_kpis = |k: &mut Vec<(String, String)>, out: &mut Vec<ReportBlock>| {
        if !k.is_empty() {
            out.push(ReportBlock::Kpis(std::mem::take(k)));
        }
    };

    for line in raw.lines() {
        let t = line.trim();
        // Skip noisy live rollout progress spam before the first structured section
        if !seen_structured
            && (t.starts_with('[')
                || t.starts_with("craftax:")
                || t.starts_with("train.")
                || t.starts_with("Loaded "))
        {
            continue;
        }
        if t.is_empty() {
            flush_para(&mut para_lines, &mut blocks);
            flush_bars(&mut bars, &mut blocks);
            continue;
        }
        if (t.starts_with("===") && t.ends_with("===")) || t.starts_with("# ") || t.starts_with("## ") {
            seen_structured = true;
            flush_para(&mut para_lines, &mut blocks);
            flush_bars(&mut bars, &mut blocks);
            flush_kpis(&mut kpis, &mut blocks);
            let clean = t.trim_matches(|ch: char| ch == '=' || ch == '#' || ch == ' ').to_owned();
            in_summary = clean.to_ascii_uppercase().contains("SUMMARY");
            blocks.push(ReportBlock::Heading(clean));
            continue;
        }
        if (t.starts_with("---") && t.ends_with("---")) || t.starts_with("### ") {
            seen_structured = true;
            flush_para(&mut para_lines, &mut blocks);
            flush_bars(&mut bars, &mut blocks);
            flush_kpis(&mut kpis, &mut blocks);
            in_summary = false;
            let clean = t.trim_matches(|ch: char| ch == '-' || ch == '#' || ch == ' ').to_owned();
            blocks.push(ReportBlock::Subheading(clean));
            continue;
        }
        if in_summary {
            if let Some(colon) = t.find(':') {
                let k = t[..colon].trim();
                let v = t[colon + 1..].trim();
                if !k.is_empty() && !v.is_empty() && k.len() <= 28 && !v.contains('|') {
                    kpis.push((k.to_owned(), v.to_owned()));
                    continue;
                }
            }
        }
        if let Some(bar) = parse_pct_bar(t) {
            flush_para(&mut para_lines, &mut blocks);
            flush_kpis(&mut kpis, &mut blocks);
            bars.push(bar);
            continue;
        }
        flush_bars(&mut bars, &mut blocks);
        flush_kpis(&mut kpis, &mut blocks);
        para_lines.push(t.to_owned());
    }
    flush_para(&mut para_lines, &mut blocks);
    flush_bars(&mut bars, &mut blocks);
    flush_kpis(&mut kpis, &mut blocks);

    if blocks.is_empty() && !raw.trim().is_empty() {
        blocks.push(ReportBlock::Text(raw.trim().to_owned(), true));
    }
    blocks
}

fn bar_color(pct: f32) -> u32 {
    if pct >= 75.0 {
        MINT
    } else if pct >= 35.0 {
        PRIMARY
    } else if pct > 0.0 {
        GOLD
    } else {
        MUTED
    }
}

fn render_structured_report(raw: &str, width: f32, height: f32) -> El {
    let blocks = parse_structured_report(raw);
    let inner_w = (width - 40.).max(320.);
    let mut sc = scroll("eval-structured-report", width, height);

    for (bi, blk) in blocks.into_iter().enumerate() {
        match blk {
            ReportBlock::Heading(h) => {
                sc = sc.child(
                    el().key(format!("rh-{bi}"))
                        .size(width, 36.)
                        .child(rule(inner_w, 1.).absolute(20., 4.))
                        .child(display(&h, 14.5, WHITE).w(inner_w).truncate_fade().absolute(20., 13.)),
                );
            }
            ReportBlock::Subheading(h) => {
                sc = sc.child(
                    el().key(format!("rs-{bi}"))
                        .size(width, 28.)
                        .child(mono(&h, 11.5, PRIMARY).w(inner_w).truncate_fade().absolute(20., 8.)),
                );
            }
            ReportBlock::Kpis(items) => {
                let cols = items.len().clamp(1, 5);
                let rows = (items.len() + cols - 1) / cols;
                let cw = (inner_w - (cols - 1) as f32 * 8.) / cols as f32;
                let rh = 52.;
                let total_h = rows as f32 * (rh + 6.) + 6.;
                let mut grid = el().key(format!("rk-{bi}")).size(width, total_h);
                for (i, (k, v)) in items.into_iter().enumerate() {
                    let r_i = i / cols;
                    let c_i = i % cols;
                    let x = 20. + c_i as f32 * (cw + 8.);
                    let y = 4. + r_i as f32 * (rh + 6.);
                    grid = grid.child(
                        el().size(cw, rh)
                            .radius(6.)
                            .fill(c(PANEL))
                            .border(1., c(EDGE))
                            .child(mono(&k, 10., MUTED).w(cw - 16.).truncate_fade().absolute(10., 7.))
                            .child(display(&v, 15.5, WHITE).w(cw - 16.).truncate_fade().absolute(10., 23.))
                            .absolute(x, y),
                    );
                }
                sc = sc.child(grid);
            }
            ReportBlock::Bars { items, cols } => {
                let rows = (items.len() + cols - 1) / cols;
                let cw = (inner_w - (cols - 1) as f32 * 16.) / cols as f32;
                let rh = 22.;
                let total_h = rows as f32 * rh + 8.;
                let mut box_el = el().key(format!("rb-{bi}")).size(width, total_h);
                let lbl_w = (cw * 0.44).clamp(110., 220.);
                let pct_w = 54.;
                let det_w = if cols == 1 { (cw * 0.16).min(110.) } else { 0. };
                let bar_w = (cw - lbl_w - pct_w - det_w - 18.).max(56.);
                for (i, item) in items.into_iter().enumerate() {
                    let (r_i, c_i) = if cols == 2 {
                        let half = (rows).max(1);
                        (i % half, i / half)
                    } else {
                        (i, 0)
                    };
                    let x = 20. + c_i as f32 * (cw + 16.);
                    let y = 3. + r_i as f32 * rh;
                    let col = bar_color(item.pct);
                    let fill_w = (bar_w * (item.pct / 100.0)).max(if item.pct > 0.0 { 2.0 } else { 0.0 });
                    let bx = x + lbl_w + 6.;
                    box_el = box_el
                        .child(
                            mono(&item.label, 11., 0xCBD6E5)
                                .w(lbl_w)
                                .truncate_fade()
                                .help(format!("{}: {:.2}% {}", item.label, item.pct, item.detail))
                                .absolute(x, y + 3.),
                        )
                        .child(
                            el().size(bar_w, 5.)
                                .radius(2.5)
                                .fill(c(HIGHEST))
                                .absolute(bx, y + 8.),
                        )
                        .child(
                            el().size(fill_w, 5.)
                                .radius(2.5)
                                .fill(c(col))
                                .absolute(bx, y + 8.),
                        )
                        .child(
                            right(format!("{:.1}%", item.pct), 11., col, pct_w)
                                .absolute(bx + bar_w + 6., y + 3.),
                        );
                    if det_w > 0. && !item.detail.is_empty() {
                        box_el = box_el.child(
                            mono(&item.detail, 10., MUTED)
                                .w(det_w)
                                .truncate_fade()
                                .absolute(bx + bar_w + pct_w + 12., y + 4.),
                        );
                    }
                }
                sc = sc.child(box_el);
            }
            ReportBlock::Text(txt, is_mono) => {
                let fsize: f32 = if is_mono { 11.5 } else { 12.5 };
                let lh = (fsize * 1.46).round();
                let char_w = if is_mono { 7.2 } else { 6.8 };
                let max_chars = ((inner_w / char_w).floor() as usize).max(32);
                let lines = wrap_lines(&txt, max_chars);
                let bh = (lines as f32 + 0.4) * lh + 10.;
                let el_txt = if is_mono {
                    mono_wrap(&txt, fsize, 0xB9C7DC, inner_w)
                } else {
                    prose(&txt, fsize, 0xCBD6E5, inner_w)
                };
                sc = sc.child(
                    el().key(format!("rt-{bi}"))
                        .size(width, bh)
                        .child(el_txt.absolute(20., 4.)),
                );
            }
        }
    }
    sc
}

fn render_raw_report(raw: &str, width: f32, height: f32) -> El {
    let inner_w = (width - 40.).max(320.);
    let max_chars = ((inner_w / 7.2).floor() as usize).max(36);
    let mut sc = scroll("eval-raw-report", width, height);
    for (i, ln) in raw.lines().enumerate() {
        let col = if ln.starts_with("===") || ln.starts_with('#') {
            WHITE
        } else if ln.starts_with("---") {
            PRIMARY
        } else {
            0xB9C7DC
        };
        let n_lines = wrap_lines(ln, max_chars);
        let rh = (n_lines as f32) * 17. + 3.;
        sc = sc.child(
            el().key(format!("raw-{i}"))
                .size(width, rh)
                .child(mono_wrap(ln, 11.5, col, inner_w).absolute(20., 1.)),
        );
    }
    sc
}

fn render_live_frame(b: &[u8], width: f32, height: f32) -> El {
    if b.is_empty() {
        return el()
            .size(width, height)
            .center()
            .child(label("No live evaluation frame streaming for this run", 13.5, MUTED));
    }
    let bad = el()
        .size(width, height)
        .center()
        .child(label("Invalid or unsupported evaluation frame", 14., GOLD));
    if b.len() < 48 || &b[..5] != b"PUF1\x05" || word(b, 8) as usize != b.len() - 16 {
        return bad;
    }
    let (w, h, fmt) = (word(b, 28) & 65535, word(b, 28) >> 16, b[32]);
    let bytes = if fmt == 1 { 3 } else { 4 };
    if !(1..=3).contains(&fmt) || w * h == 0 || (w * h) as u64 * bytes != (b.len() - 48) as u64 {
        return bad;
    }
    let mode = ["", "RGB24", "RGBA32", "ANSI 16"][fmt as usize];
    let hud_h = 74.;
    let stage_h = (height - hud_h - 16.).max(160.);
    let stage_w = (width - 36.).max(240.);
    let mut panel = el()
        .size(width, height)
        .child(mono(format!("{mode}  {w} × {h}"), 11.5, MUTED).absolute(width - 148., 10.))
        .child(rule(width, 1.).absolute(0., height - hud_h));

    let mut screen = el().size(stage_w, stage_h);
    if fmt == 3 {
        let colors = [
            0x505e73, 0xeb646b, 0x45c282, 0xd69f57, 0x6f91ff, 0xc381de, 0x59b6cc, 0xb9c7dc,
            0x8596ad, 0xff7979, 0x80ed99, 0xffd673, 0x91b6ff, 0xf7a7e1, 0x65ecf4, 0xfafcff,
        ];
        let dx = 11.0_f32.min((stage_w - 16.) / w as f32);
        let dy = 17.0_f32.min((stage_h - 16.) / h as f32);
        for (i, p) in b[48..].chunks_exact(4).enumerate() {
            if !p[0].is_ascii_graphic() {
                continue;
            }
            let (x, y) = (i as u32 % w, i as u32 / w);
            let color = if p[0] == b'.' && p[1] == 7 {
                0x677991
            } else {
                colors[(p[1] & 15) as usize]
            };
            let cell = mono(p[0] as char, (dx * 1.5).min(dy - 1.), color);
            screen = screen.child(cell.absolute(8. + x as f32 * dx, 8. + y as f32 * dy));
        }
    } else {
        let pixels = if fmt == 1 {
            b[48..]
                .chunks_exact(3)
                .flat_map(|p| [p[0], p[1], p[2], 255])
                .collect()
        } else {
            b[48..].to_vec()
        };
        let scale = ((stage_w - 16.) / w as f32).min((stage_h - 16.) / h as f32);
        screen = screen.center().child(
            el().size(w as f32 * scale, h as f32 * scale)
                .pixels(&rune::Pixels::from_rgba(w, h, pixels))
                .image_filter(rune::ImageFilter::Nearest),
        );
    }
    panel = panel.child(screen.absolute(18., 8.));

    let hud = [
        ("EPISODE", wide(b, 16).to_string()),
        ("STEP", word(b, 24).to_string()),
        ("REWARD", format!("{:+.2}", f32::from_bits(word(b, 36)))),
        ("RETURN", format!("{:.2}", f32::from_bits(word(b, 40)))),
        ("ACTION", word(b, 44).to_string()),
        ("SEQ", word(b, 12).to_string()),
    ];
    for (i, (k, v)) in hud.iter().enumerate() {
        let x = 20. + i as f32 * (width - 40.) / 6.;
        panel = panel
            .child(mono(k, 10., MUTED).absolute(x, height - hud_h + 14.))
            .child(
                display(v, 16., if i == 2 || i == 3 { MINT } else { WHITE })
                    .absolute(x, height - hud_h + 30.),
            );
    }
    panel
}

pub fn evaluation(s: &State, layer: &mut Vec<El>, width: f32, height: f32) -> El {
    let has_frame = !s.data.frame.is_empty();
    let has_report = !s.data.report.is_empty();
    let eff_mode = match s.eval.view_mode {
        0 if has_report => 0,
        1 if has_report => 1,
        2 if has_frame => 2,
        _ if has_report => 0,
        _ if has_frame => 2,
        _ => 0,
    };

    let hdr_h = 40.;
    let ctrl_h = 46.;
    let top_h = hdr_h + ctrl_h;
    let body_h = (height - top_h).max(120.);

    let mut panel = rect(width, height, BG, 0.)
        .child(rect(width, hdr_h, PANEL, 0.).absolute(0., 0.))
        .child(rule(width, 1.).absolute(0., hdr_h - 1.))
        .child(rect(width, ctrl_h, BG, 0.).absolute(0., hdr_h))
        .child(rule(width, 1.).absolute(0., top_h - 1.))
        .child(display("Eval & Autopsy", 15., WHITE).absolute(16., 10.))
        .child(
            mono(short(focused(s), 36), 12., PRIMARY)
                .w((width - 520.).max(100.))
                .truncate_fade()
                .absolute(146., 13.),
        )
        .child(controls(s, layer, width).absolute(0., hdr_h));

    // Top-right view mode pills + Copy Report button
    let mut rx = width - 14.;
    if has_report {
        rx -= 88.;
        let rep_copy = s.data.report.clone();
        panel = panel.child(
            pill("Copy Report", 88., false)
                .on_press(move |s: &mut State, tx: &mut rune::Tx| {
                    tx.copy(rep_copy.clone());
                    s.notice = "Copied autopsy report".into();
                })
                .absolute(rx, 8.),
        );
        rx -= 8.;
    }
    for (mode_idx, lbl, mw, enabled) in [
        (2usize, "Live Frame", 84., has_frame),
        (1, "Raw Log", 72., has_report),
        (0, "Structured", 84., has_report),
    ] {
        rx -= mw + 4.;
        let on = eff_mode == mode_idx && enabled;
        panel = panel.child(
            pill(lbl, mw, on)
                .on_press(move |s: &mut State| {
                    s.eval.view_mode = mode_idx;
                })
                .absolute(rx, 8.),
        );
    }

    let body = if !has_report && !has_frame {
        el().size(width, body_h)
            .center()
            .child(
                prose(
                    "No autopsy report or live eval frame attached for this run yet.\nAttach any Markdown, text, or JSON report via `puffertel report attach <run_id> <file.md|json>` or start an eval above.",
                    13.,
                    MUTED,
                    (width - 120.).clamp(280., 560.),
                ),
            )
    } else {
        match eff_mode {
            0 => render_structured_report(&s.data.report, width, body_h),
            1 => render_raw_report(&s.data.report, width, body_h),
            _ => render_live_frame(&s.data.frame, width, body_h),
        }
    };
    panel.child(body.absolute(0., top_h))
}
