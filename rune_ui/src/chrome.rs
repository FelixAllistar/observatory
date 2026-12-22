use super::*;

fn logo_pixels() -> &'static rune::Pixels {
    static LOGO: std::sync::OnceLock<rune::Pixels> = std::sync::OnceLock::new();
    LOGO.get_or_init(|| {
        const RAW: &[u8] = include_bytes!("logo.rgba");
        rune::Pixels::from_rgba(64, 64, RAW.to_vec())
    })
}

pub fn header(s: &State, w: f32, cx: &Cx<State>) -> El {
    let mut bar = el()
        .size(w, 44.)
        .window_drag()
        .child(rule(w, 1.).absolute(0., 43.))
        .child(
            el().size(32., 32.)
                .pixels(logo_pixels())
                .absolute(14., 6.),
        )
        .child(label("Observatory", 18., WHITE).absolute(54., 9.));
    if !s.auth {
        let mut x = w / 2. - 274.;
        for (i, width) in [96., 80., 126., 92., 154.].into_iter().enumerate() {
            let active = i == s.tab;
            let tab = el()
                .size(width, 42.)
                .center()
                .no_window_drag()
                .key(format!("tab{i}"))
                .role("button")
                .focusable(true)
                .label(TABS[i])
                .hover_brightness(1.65)
                .child(label(TABS[i], 14., if active { WHITE } else { 0x7c879a }))
                .on_press(move |s: &mut State| {
                    s.tab = i;
                    s.hover = None;
                    s.menu = None;
                    s.refresh()
                });
            bar = bar.child(tab.absolute(x, 0.));
            if active {
                let mid = x + width / 2.;
                bar = bar
                    .child(
                        el().size(34., 4.)
                            .fill(c(WHITE).alpha(0.06))
                            .absolute(mid - 17., 40.),
                    )
                    .child(rect(28., 2., WHITE, 1.).absolute(mid - 14., 42.));
            }
            x += width;
        }
        let starting = !s.error.is_empty() && hub::hub_starting();
        let status = if !s.live {
            "Paused"
        } else if s.error.is_empty() {
            "Live"
        } else if starting {
            "Starting hub…"
        } else {
            "Offline"
        };
        let indicator = if starting {
            live_spinner(10.).absolute(0., 16.)
        } else {
            rect(7., 7., if status == "Live" { 0x6cc7a5 } else { MUTED }, 4.).absolute(0., 18.)
        };
        bar = bar.child(
            el().size(214., 42.)
                .no_window_drag()
                .hover_brightness(1.4)
                .child(indicator)
                .child(
                    label(
                        if starting {
                            status.to_owned()
                        } else {
                            format!("{status} · {}", s.host)
                        },
                        13.,
                        if starting { MINT } else { MUTED },
                    )
                    .w(194.)
                    .truncate_fade()
                    .absolute(16., 12.),
                )
                .on_press(|s: &mut State| {
                    s.live = !s.live;
                    if s.live {
                        s.refresh()
                    }
                })
                .absolute(
                    w - if cfg!(target_arch = "wasm32") {
                        214.
                    } else {
                        314.
                    },
                    0.,
                ),
        );
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let zoom = if cx.is_maximized() {
            ("❐", "Restore")
        } else {
            ("□", "Maximize")
        };
        for (i, (glyph, name)) in [("−", "Minimize"), zoom, ("×", "Close")]
            .into_iter()
            .enumerate()
        {
            let button = rune_kit::Button::new(glyph)
                .variant(rune_kit::ButtonVariant::Ghost)
                .label_with(move |_, _| label(glyph, 17., MUTED))
                .help(name)
                .on_press(move |_: &mut State, tx: &mut rune::Tx| match i {
                    0 => tx.minimize(),
                    1 => tx.toggle_maximized(),
                    _ => tx.close_window(),
                })
                .build(kit())
                .size(32., 32.)
                .no_window_drag()
                .key(format!("window-{i}"))
                .label(name);
            bar = bar.child(button.absolute(w - 104. + 32. * i as f32, 6.));
        }
    }
    #[cfg(target_arch = "wasm32")]
    let _ = cx;
    bar
}
#[cfg(not(target_arch = "wasm32"))]
pub fn edges(mut root: El, w: f32, h: f32) -> El {
    use rune::ResizeEdge::*;
    for (edge, x, y, width, height) in [
        (North, 9., 0., w - 18., 5.),
        (South, 9., h - 5., w - 18., 5.),
        (East, w - 5., 9., 5., h - 18.),
        (West, 0., 9., 5., h - 18.),
        (NorthWest, 0., 0., 9., 9.),
        (NorthEast, w - 9., 0., 9., 9.),
        (SouthWest, 0., h - 9., 9., 9.),
        (SouthEast, w - 9., h - 9., 9., 9.),
    ] {
        root = root.child(el().size(width, height).window_resize(edge).absolute(x, y))
    }
    root
}
