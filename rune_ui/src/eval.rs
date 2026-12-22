use super::*;
pub struct Launch {
    binary: TextEdit,
    checkpoint: Option<u64>,
    status: Status,
    generation: u64,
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
fn controls(s: &State, layer: &mut Vec<El>) -> El {
    let describe = |cp: &Value| {
        format!(
            "{}  ·  {}  ·  {}",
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
    el().size(914., 70.)
        .child(label("Checkpoint", 12., MUTED).absolute(0., 8.))
        .child(select(s, layer, Menu::Checkpoint, 180., picker).absolute(84., 1.))
        .child(label("Binary", 12., MUTED).absolute(282., 8.))
        .child(
            text_input(&s.eval.binary, TextStyle::new(14., 400.))
                .size(430., 30.)
                .color(c(WHITE))
                .placeholder("/path/to/puffer", c(MUTED))
                .on_edit(|s: &mut State| &mut s.eval.binary)
                .key("binary")
                .absolute(335., 6.),
        )
        .child(rule(430., 1.).absolute(335., 31.))
        .child(
            action("Start Eval", 112., true)
                .on_press(start)
                .key("start-eval")
                .absolute(794., 0.),
        )
        .child(
            label(status, 12., color)
                .w(910.)
                .truncate_fade()
                .help(status.to_owned())
                .absolute(0., 37.),
        )
}
pub fn evaluation(s: &State, layer: &mut Vec<El>, width: f32, height: f32) -> El {
    let mut panel = el()
        .size(width, height)
        .child(rule(width, 1.).absolute(0., 120.))
        .child(rule(width, 1.).absolute(0., height - 92.))
        .child(controls(s, layer).absolute(24., 59.))
        .child(title("Live evaluation").absolute(24., 19.))
        .child(label(short(focused(s), 30), 14., MUTED).absolute(220., 26.));
    let b = &s.data.frame;
    if b.is_empty() {
        if !s.data.report.is_empty() {
            let body_h = (height - 224.).max(120.);
            let mut lines = scroll("eval-report", width - 48., body_h);
            for (i, ln) in s.data.report.lines().enumerate() {
                lines = lines.child(
                    mono(ln, 12.5, if ln.starts_with('#') { WHITE } else { 0xb9c7dc })
                        .key(format!("rep-{i}"))
                        .h(20.),
                );
            }
            return panel
                .child(label("Attached Autopsy / Eval Report", 12.5, MINT).absolute(24., 130.))
                .child(lines.absolute(24., 156.));
        }
        return panel.child(
            label("Select a run with an evaluation frame or attach a report via `puffertel report attach`", 14., MUTED).absolute(200., 320.),
        );
    }
    let bad = label("Invalid or unsupported evaluation frame", 15., GOLD).absolute(310., 320.);
    if b.len() < 48 || &b[..5] != b"PUF1\x05" || word(b, 8) as usize != b.len() - 16 {
        return panel.child(bad);
    }
    let (w, h, fmt) = (word(b, 28) & 65535, word(b, 28) >> 16, b[32]);
    let bytes = if fmt == 1 { 3 } else { 4 };
    if !(1..=3).contains(&fmt) || w * h == 0 || (w * h) as u64 * bytes != (b.len() - 48) as u64 {
        return panel.child(bad);
    }
    let mode = ["", "RGB24", "RGBA32", "ANSI 16"][fmt as usize];
    panel =
        panel.child(mono(format!("{mode}   {w} × {h}"), 12., MUTED).absolute(width - 166., 26.));
    let mut screen = el().size(914., 432.);
    if fmt == 3 {
        let colors = [
            0x505e73, 0xeb646b, 0x45c282, 0xd69f57, 0x6f91ff, 0xc381de, 0x59b6cc, 0xb9c7dc,
            0x8596ad, 0xff7979, 0x80ed99, 0xffd673, 0x91b6ff, 0xf7a7e1, 0x65ecf4, 0xfafcff,
        ];
        let dx = 11.0_f32.min(900. / w as f32);
        let dy = 17.0_f32.min(408. / h as f32);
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
            screen = screen.child(cell.absolute(17. + x as f32 * dx, 13. + y as f32 * dy))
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
        let scale = (900. / w as f32).min(422. / h as f32);
        screen = screen.center().child(
            el().size(w as f32 * scale, h as f32 * scale)
                .pixels(&rune::Pixels::from_rgba(w, h, pixels))
                .image_filter(rune::ImageFilter::Nearest),
        )
    }
    panel = panel.child(screen.absolute((width - 914.) / 2., (height - 432.) / 2. + 14.));
    let hud = [
        ("Episode ID", wide(b, 16).to_string()),
        ("Step", word(b, 24).to_string()),
        ("Reward", format!("{:+.2}", f32::from_bits(word(b, 36)))),
        (
            "Episode return",
            format!("{:.2}", f32::from_bits(word(b, 40))),
        ),
        ("Action", word(b, 44).to_string()),
        ("Sequence", word(b, 12).to_string()),
    ];
    for (i, (k, v)) in hud.iter().enumerate() {
        let x = 24. + i as f32 * width / 6.;
        panel = panel
            .child(label(k, 12., MUTED).absolute(x, height - 72.))
            .child(
                mono(v, 17., if i == 2 || i == 3 { MINT } else { WHITE }).absolute(x, height - 50.),
            )
    }
    panel
}
