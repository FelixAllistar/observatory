use super::*;

fn logo_pixels() -> &'static rune::Pixels {
    static LOGO: std::sync::OnceLock<rune::Pixels> = std::sync::OnceLock::new();
    LOGO.get_or_init(|| {
        const RAW: &[u8] = include_bytes!("logo.rgba");
        rune::Pixels::from_rgba(64, 64, RAW.to_vec())
    })
}

pub fn header(s: &State, w: f32, cx: &Cx<State>) -> El {
    let brand = el()
        .size(134., 34.)
        .no_window_drag()
        .radius(4.)
        .hover_fill(c(RAISED))
        .key("brand-home")
        .role("button")
        .label("Observatory Home")
        .focusable(true)
        .help("Return to Home".to_owned())
        .child(
            el().size(24., 24.)
                .pixels(logo_pixels())
                .absolute(6., 5.),
        )
        .child(display("Observatory", 16., WHITE).absolute(36., 6.))
        .on_press(|s: &mut State| s.enter_home());
    let mut bar = el()
        .size(w, 42.)
        .fill(c(BG))
        .window_drag()
        .child(rule(w, 1.).absolute(0., 41.))
        .child(brand.absolute(6., 4.));

    if !s.auth {
        // Spatial breadcrumb + environment switcher
        let mut x = 144.;
        if let Some(ref cur_env) = s.active_env {
            bar = bar
                .child(
                    el().size(48., 24.)
                        .no_window_drag()
                        .radius(4.)
                        .hover_fill(c(RAISED))
                        .center()
                        .key("env-home")
                        .role("button")
                        .focusable(true)
                        .child(label("Home", 12., MUTED))
                        .on_press(|s: &mut State| s.enter_home())
                        .absolute(x, 9.),
                )
                .child(mono("›", 12., 0x4C5B6E).absolute(x + 51., 13.));
            x += 64.;
            for es in s.index.all_envs.iter().take(4) {
                let active = cur_env == &es.name;
                let has_live = es.active > 0;
                let ew = (es.name.len() as f32 * 7.2 + if has_live { 26. } else { 18. }).max(58.);
                let env_owned = es.name.clone();
                let mut btn = el()
                    .size(ew, 24.)
                    .no_window_drag()
                    .radius(4.)
                    .fill(c(if active { 0x1A2E42 } else { BG }))
                    .border(1., c(if active { 0x375570 } else { BG }))
                    .hover_fill(c(RAISED))
                    .key(format!("env-{}", es.name))
                    .role("button")
                    .focusable(true)
                    .help(format!(
                        "{} · {} runs · {} live{}",
                        es.name,
                        es.runs,
                        es.active,
                        es.best_score.map(|v| format!(" · best {}", num(v))).unwrap_or_default()
                    ))
                    .on_press(move |s: &mut State| s.enter_env(&env_owned, None));
                if has_live {
                    btn = btn
                        .child(rect(5., 5., PRIMARY, 2.5).absolute(8., 9.5))
                        .child(mono(&es.name, 11.5, if active { WHITE } else { MUTED }).absolute(17., 5.));
                } else {
                    btn = btn.center().child(mono(&es.name, 11.5, if active { WHITE } else { MUTED }));
                }
                bar = bar.child(btn.absolute(x, 9.));
                x += ew + 3.;
            }
        } else {
            let home_w = 52.;
            bar = bar.child(
                el().size(home_w, 24.)
                    .no_window_drag()
                    .radius(4.)
                    .fill(c(HIGHEST))
                    .border(1., c(0x375570))
                    .hover_fill(c(RAISED))
                    .center()
                    .key("env-home")
                    .role("button")
                    .focusable(true)
                    .child(label("Home", 12., WHITE))
                    .on_press(|s: &mut State| s.enter_home())
                    .absolute(x, 9.),
            );
            x += home_w + 6.;
            for es in s.index.all_envs.iter().take(4) {
                let has_live = es.active > 0;
                let ew = (es.name.len() as f32 * 7.2 + if has_live { 26. } else { 18. }).max(58.);
                let env_owned = es.name.clone();
                let mut btn = el()
                    .size(ew, 24.)
                    .no_window_drag()
                    .radius(4.)
                    .fill(c(BG))
                    .hover_fill(c(RAISED))
                    .key(format!("env-{}", es.name))
                    .role("button")
                    .focusable(true)
                    .help(format!(
                        "Enter {} · {} runs · {} live{}",
                        es.name,
                        es.runs,
                        es.active,
                        es.best_score.map(|v| format!(" · best {}", num(v))).unwrap_or_default()
                    ))
                    .on_press(move |s: &mut State| s.enter_env(&env_owned, None));
                if has_live {
                    btn = btn
                        .child(rect(5., 5., PRIMARY, 2.5).absolute(8., 9.5))
                        .child(mono(&es.name, 11.5, MUTED).absolute(17., 5.));
                } else {
                    btn = btn.center().child(mono(&es.name, 11.5, MUTED));
                }
                bar = bar.child(btn.absolute(x, 9.));
                x += ew + 3.;
            }
        }

        // Scoped sub-tabs appear ONLY when inside an environment!
        if s.active_env.is_some() {
            x += 6.;
            bar = bar.child(rule(1., 18.).absolute(x, 12.));
            x += 10.;
            for (i, width) in [72., 60., 58., 94., 72., 90.].into_iter().enumerate() {
                let active = i == s.tab;
                let tab = el()
                    .size(width, 40.)
                    .center()
                    .no_window_drag()
                    .key(format!("tab{i}"))
                    .role("button")
                    .focusable(true)
                    .label(TABS[i])
                    .hover_brightness(1.35)
                    .child(label(
                        TABS[i],
                        13.,
                        if active { WHITE } else { MUTED },
                    ))
                    .on_press(move |s: &mut State| {
                        s.navigate(i, None, None);
                    });
                bar = bar.child(tab.absolute(x, 0.));
                if active {
                    bar = bar.child(
                        el().size(width - 12., 2.)
                            .fill(c(PRIMARY))
                            .absolute(x + 6., 40.),
                    );
                }
                x += width;
            }
        }

        // Right status cluster
        let right_edge = {
            #[cfg(not(target_arch = "wasm32"))]
            {
                w - 106.
            }
            #[cfg(target_arch = "wasm32")]
            {
                w - 12.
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
        let live_w = (live_txt.len() as f32 * 6.8 + 26.).max(92.);
        let live_x = right_edge - live_w;
        let live_col = if live_word == "Live" || starting {
            PRIMARY
        } else {
            MUTED
        };
        let live_dot = if starting {
            live_spinner(10.).absolute(8., 7.)
        } else {
            rect(6., 6., live_col, 3.).absolute(9., 9.)
        };
        bar = bar.child(
            el().size(live_w, 24.)
                .no_window_drag()
                .radius(4.)
                .fill(c(PANEL))
                .border(1., c(EDGE))
                .hover_fill(c(RAISED))
                .help(format!(
                    "Hub {} · Click to manage SSH boxes & global input controls (right-click to pause/resume)",
                    s.host
                ))
                .child(live_dot)
                .child(mono(live_txt, 11.5, live_col).absolute(20., 5.))
                .on_press(|s: &mut State| {
                    s.boxes_open = !s.boxes_open;
                    s.alerts_open = false;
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
                .absolute(live_x, 9.),
        );

        let mut cursor_x = live_x - 8.;
        let active_n = s.index.active_alerts;
        let has_err = s.index.active_error_alerts > 0;
        let (badge_txt, fill_col, border_col, hover_col, txt_col, sev_str, show_icon) =
            if active_n > 0 {
                if has_err {
                    (
                        format!("{active_n} alert{}", if active_n == 1 { "" } else { "s" }),
                        0x3B1B1E,
                        0x6B3035,
                        0x4E2327,
                        ROSE,
                        "error",
                        true,
                    )
                } else {
                    (
                        format!("{active_n} alert{}", if active_n == 1 { "" } else { "s" }),
                        0x2B2112,
                        0x5A4320,
                        0x3B2D18,
                        GOLD,
                        "warn",
                        true,
                    )
                }
            } else {
                (
                    "Alerts".to_owned(),
                    PANEL,
                    EDGE,
                    RAISED,
                    MUTED,
                    "info",
                    false,
                )
            };
        let drop_w = (badge_txt.len() as f32 * 6.8 + if show_icon { 30. } else { 18. }).max(58.);
        cursor_x -= drop_w;
        let mut alert_btn = el()
            .size(drop_w, 24.)
            .no_window_drag()
            .radius(4.)
            .fill(c(fill_col))
            .border(1., c(border_col))
            .hover_fill(c(hover_col))
            .help("View, inspect, or clear ViewSpec IR alerts & drops".to_owned())
            .on_press(|s: &mut State| {
                s.alerts_open = !s.alerts_open;
                s.boxes_open = false;
            });
        if show_icon {
            alert_btn = alert_btn
                .child(alert_icon(sev_str, 12.).absolute(8., 6.))
                .child(mono(badge_txt, 11.5, txt_col).absolute(24., 5.));
        } else {
            alert_btn = alert_btn.center().child(mono(badge_txt, 11., txt_col));
        }
        bar = bar.child(alert_btn.absolute(cursor_x, 9.));
        cursor_x -= 10.;

        let summary = if !s.error.is_empty() && !starting {
            short(&s.error, 30)
        } else {
            format!(
                "{} runs · {} active · {} sel",
                s.index.visible.len(),
                s.index.active,
                s.index.selected.len()
            )
        };
        let sum_w = summary.len() as f32 * 6.7 + 4.;
        if cursor_x - sum_w > x + 10. {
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
                .absolute(cursor_x - sum_w, 14.),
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
                .label_with(move |_, _| label(glyph, 15., MUTED))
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
            bar = bar.child(button.absolute(w - 98. + 32. * i as f32, 5.));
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
