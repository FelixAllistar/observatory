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
        .fill(c(BG))
        .window_drag()
        .child(rule(w, 1.).absolute(0., 43.))
        .child(
            el().size(28., 28.)
                .pixels(logo_pixels())
                .absolute(14., 8.),
        )
        .child(
            label("Observatory", 16.5, WHITE)
                .font(TextStyle::new(16.5, 600.))
                .absolute(48., 11.),
        );
    if !s.auth {
        let mut x = 166.;
        for (i, width) in [78., 68., 104., 82., 144.].into_iter().enumerate() {
            let active = i == s.tab;
            let tab = el()
                .size(width, 42.)
                .center()
                .no_window_drag()
                .key(format!("tab{i}"))
                .role("button")
                .focusable(true)
                .label(TABS[i])
                .hover_brightness(1.55)
                .child(label(
                    TABS[i],
                    13.5,
                    if active { WHITE } else { 0x7e8a9e },
                ))
                .on_press(move |s: &mut State| {
                    s.navigate(i, None, None);
                });
            bar = bar.child(tab.absolute(x, 0.));
            if active {
                let mid = x + width / 2.;
                bar = bar
                    .child(
                        el().size(width - 14., 2.)
                            .radius(1.)
                            .fill(c(ICE))
                            .absolute(mid - (width - 14.) / 2., 42.),
                    );
            }
            x += width;
        }

        // Right-aligned merged status cluster (reclaims the old 32px second bar!)
        let right_edge = {
            #[cfg(not(target_arch = "wasm32"))]
            {
                w - 110.
            }
            #[cfg(target_arch = "wasm32")]
            {
                w - 14.
            }
        };
        let starting = !s.error.is_empty() && hub::hub_starting();
        let live_word = if !s.live {
            "Paused"
        } else if s.error.is_empty() {
            "Live"
        } else if starting {
            "Starting…"
        } else {
            "Offline"
        };
        let box_word = if s.data.boxes == 1 { "box" } else { "boxes" };
        let live_txt = format!("{live_word} · {} {box_word}", s.data.boxes);
        let live_w = (live_txt.len() as f32 * 6.9 + 28.).max(96.);
        let live_x = right_edge - live_w;
        let live_col = if live_word == "Live" || starting {
            MINT
        } else {
            MUTED
        };
        let live_dot = if starting {
            live_spinner(10.).absolute(8., 7.)
        } else {
            rect(6., 6., live_col, 3.).absolute(10., 9.)
        };
        bar = bar.child(
            el().size(live_w, 24.)
                .no_window_drag()
                .radius(4.)
                .fill(c(PANEL))
                .border(1., c(EDGE))
                .hover_fill(c(RAISED))
                .help(format!(
                    "Hub {} · Click to manage SSH boxes & hub (right-click to pause/resume)",
                    s.host
                ))
                .child(live_dot)
                .child(mono(live_txt, 11.5, live_col).absolute(22., 5.))
                .on_press(|s: &mut State| {
                    s.boxes_open = !s.boxes_open;
                    s.box_msg.clear();
                    if s.boxes_open {
                        s.refresh();
                    }
                })
                .on_secondary_press(|s: &mut State, _, _| {
                    s.live = !s.live;
                    if s.live {
                        s.refresh();
                    }
                })
                .absolute(live_x, 10.),
        );

        let mut cursor_x = live_x - 8.;
        if s.index.drops > 0 {
            let drop_txt = format!("⚠ {} drops", s.index.drops);
            let drop_w = drop_txt.len() as f32 * 6.9 + 16.;
            cursor_x -= drop_w;
            bar = bar.child(
                el().size(drop_w, 24.)
                    .no_window_drag()
                    .radius(4.)
                    .fill(c(0x3a1820))
                    .border(1., c(0x6b2a36))
                    .help("Telemetry frames dropped due to backpressure".to_owned())
                    .child(mono(drop_txt, 11.5, 0xf28b96).absolute(8., 5.))
                    .absolute(cursor_x, 10.),
            );
            cursor_x -= 10.;
        }

        let summary = if !s.error.is_empty() && !starting {
            short(&s.error, 34)
        } else {
            format!(
                "{} runs · {} active · {} sel",
                s.data.runs.len(),
                s.index.active,
                s.index.selected.len()
            )
        };
        let sum_w = summary.len() as f32 * 6.8 + 4.;
        if cursor_x - sum_w > x + 8. {
            bar = bar.child(
                mono(
                    summary,
                    11.5,
                    if !s.error.is_empty() && !starting {
                        GOLD
                    } else {
                        MUTED
                    },
                )
                .absolute(cursor_x - sum_w, 15.),
            );
        }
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
                .label_with(move |_, _| label(glyph, 16., MUTED))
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
            bar = bar.child(button.absolute(w - 102. + 32. * i as f32, 6.));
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
