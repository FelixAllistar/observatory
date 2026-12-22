use super::*;

const ROW: f32 = 50.;
fn window(count: usize, scroll: f32, height: f32) -> std::ops::Range<usize> {
    let offset = scroll.clamp(0., (count as f32 * ROW - height).max(0.));
    (offset.div_euclid(ROW) as usize).saturating_sub(4)
        ..count.min(((offset + height) / ROW).ceil() as usize + 4)
}
fn search_icon() -> El {
    let lens = Shape::new()
        .stroke(
            (0..=24)
                .map(|i| {
                    let t = i as f32 * std::f32::consts::TAU / 24.;
                    [6. + 5. * t.cos(), 6. + 5. * t.sin()]
                })
                .collect::<Vec<_>>(),
            1.,
            c(MUTED),
        )
        .stroke(vec![[10., 10.], [14., 14.]], 1., c(MUTED))
        .view_box(15., 15.);
    canvas(lens).size(15., 15.).absolute(15., 18.)
}
pub fn sidebar(layer: &mut Vec<El>, s: &State, height: f32) -> El {
    thread_local! {static ICON:El=search_icon();}
    let runs = &s.index.visible;
    let mut side = el()
        .size(220., height)
        .child(rule(1., height).absolute(219., 0.))
        .child(ICON.with(Clone::clone))
        .child(
            text_input(&s.search, TextStyle::new(14., 400.))
                .size(164., 30.)
                .color(c(WHITE))
                .placeholder("Search runs…", c(MUTED))
                .on_edit(|s: &mut State| &mut s.search)
                .on_input_change(|s: &mut State, tx| {
                    s.selection.search = s.search.text.to_lowercase();
                    tx.scroll_to_y("runs", 0.);
                    s.selection_changed();
                })
                .key("search")
                .absolute(37., 15.),
        )
        .child(rule(190., 1.).absolute(15., 45.))
        .child(rule(219., 1.).absolute(0., 83.));
    for i in 0..FILTERS.len() {
        if i == 3 && s.selection.filters[i].is_empty() && !s.index.sweeps {
            continue;
        }
        let (x, y, w) = [
            (8., 54., 72.),
            (79., 54., 79.),
            (76., height - 30., 66.),
            (5., height - 30., 73.),
        ][i];
        // Closed selects need no overlay. Reuse the trigger even for hubs
        // with a different sweep or box name for every run.
        let slot = Menu::Filter(i);
        let mut build = || pick(s, layer, slot, w, s.index.filters[i].clone());
        let trigger = if s.menu == Some(slot) {
            build()
        } else {
            s.index.triggers[i].get_or_init(build).clone()
        };
        side = side.child(trigger.absolute(x, y));
    }
    let has_hidden = !s.selection.hidden.is_empty();
    let h = height - if has_hidden { 153. } else { 127. };
    let total = runs.len() as f32 * ROW;
    let mut content = el().size(219., total).shrink_by(0.);
    for idx in window(runs.len(), s.sidebar_scroll, h) {
        let r = &s.data.runs[runs[idx]];
        let hash = id(r).to_string();
        let on = !s.selection.excluded.contains(&hash);
        let dot = el()
            .size(31., 50.)
            .role("checkbox")
            .label(field(r, "run_id").to_owned())
            .help(
                if on {
                    "Plotted on chart — click to exclude"
                } else {
                    "Excluded from chart — click to include"
                }
                .to_owned(),
            )
            .focusable(true)
            .center()
            .child(
                el().size(9., 9.)
                    .radius(5.)
                    .fill(c(s.color(r)).alpha(if on { 1. } else { 0.12 }))
                    .border(1., c(s.color(r))),
            )
            .on_press(move |s: &mut State| {
                if !s.selection.excluded.remove(&hash) {
                    s.selection.excluded.insert(hash.clone());
                }
                s.selection_changed();
            });
        let hash = id(r).to_string();
        let focused = hash == s.data.focus;
        let running = r["status"] == "running";
        let box_name = field(r, "box");
        let sub = if !box_name.is_empty() {
            box_name
        } else {
            field(r, "env")
        };
        let ink = if on { WHITE } else { MUTED };
        let name_w = if running { 104. } else { 116. };
        let mut info = el()
            .size(185., 50.)
            .child(
                mono(field(r, "run_id"), 12.5, ink)
                    .w(name_w)
                    .truncate_fade()
                    .help(field(r, "run_id").to_owned())
                    .absolute(0., 7.),
            )
            .child(
                right(s.score(r), 13., ink, 55.)
                    .absolute(name_w, 6.),
            )
            .child(
                right(
                    num(s.value(r, "steps").unwrap_or_default()),
                    12.,
                    MUTED,
                    55.,
                )
                .absolute(name_w, 25.),
            )
            .on_press({
                let hash = hash.clone();
                move |s: &mut State| s.focus(&hash)
            });
        info = info.child(
            mono(sub, 11., if running { 0x9fb0c7 } else { MUTED })
                .w(name_w)
                .truncate_fade()
                .absolute(0., 26.),
        );
        let ctx_hash = hash.clone();
        let mut line = rect(219., 50., if focused { RAISED } else { BG }, 0.)
            .hover_fill(c(PANEL))
            .on_secondary_press(move |s: &mut State, p, _| {
                s.menu = None;
                s.ctx_menu = Some(ContextMenu {
                    x: p.x,
                    y: p.y,
                    target: ContextTarget::Run(ctx_hash.clone()),
                });
            })
            .child(dot.absolute(3., 0.))
            .child(info.absolute(34., 0.));
        if focused {
            line = line.child(
                rect(2., 50., s.color(r), 0.)
                    .help("Focused run (vitals & metrics wall)".to_owned())
                    .absolute(0., 0.),
            );
        }
        if running {
            line = line.child(
                live_spinner(12.)
                    .help("Actively streaming".to_owned())
                    .absolute(199., 19.),
            );
        }
        content = content.child(
            line.key(format!("run-{idx}"))
                .absolute(0., idx as f32 * ROW),
        );
    }
    if !s.index.sweeps && s.selection.filters[3].is_empty() {
        side = side.child(
            link(
                if s.selection.hide_smoke {
                    "<1M off"
                } else {
                    "Hide <1M"
                },
                68.,
                s.selection.hide_smoke,
            )
            .help("Hide stopped/finished smoke tests under 1M steps".to_owned())
            .on_press(|s: &mut State| {
                s.selection.hide_smoke = !s.selection.hide_smoke;
                s.save_prefs();
                s.selection_changed();
            })
            .absolute(4., height - 35.),
        );
    }
    for (i, t) in ["All", "None", "Running"].iter().enumerate() {
        side = side.child(
            action(t, [34., 42., 65.][i], false)
                .on_press(move |s: &mut State| {
                    let ids: Vec<_> = s
                        .index
                        .visible
                        .iter()
                        .map(|&i| {
                            let r = &s.data.runs[i];
                            (id(r).to_string(), r["status"] == "running")
                        })
                        .collect();
                    for (key, active) in ids {
                        if i == 0 || i == 2 && active {
                            s.selection.excluded.remove(&key);
                        } else {
                            s.selection.excluded.insert(key);
                        }
                    }
                    s.selection_changed();
                })
                .absolute(
                    [144., 176., 154.][i],
                    if i == 2 { 50. } else { height - 35. },
                ),
        );
    }
    if has_hidden {
        let hidden_n = s.selection.hidden.len();
        side = side
            .child(rule(219., 1.).absolute(0., height - 63.))
            .child(
                el().size(219., 26.)
                    .hover_fill(c(PANEL))
                    .child(
                        label(format!("{hidden_n} hidden"), 12., MUTED)
                            .absolute(14., 5.),
                    )
                    .child(
                        label("Restore", 12., ICE)
                            .absolute(158., 5.),
                    )
                    .on_press(|s: &mut State| {
                        s.restore_hidden_runs();
                    })
                    .absolute(0., height - 62.),
            );
    }
    if runs.is_empty() {
        let mut empty = col().size(219., h).center().gap(10.);
        if has_hidden {
            empty = empty
                .child(label(format!("{} runs hidden", s.selection.hidden.len()), 13., MUTED))
                .child(
                    action("Restore hidden", 124., true).on_press(|s: &mut State| {
                        s.restore_hidden_runs();
                    }),
                );
        } else if !s.data.runs.is_empty() {
            empty = empty
                .child(label("No matching runs", 13., MUTED))
                .child(
                    action("Clear filters", 112., false).on_press(|s: &mut State| {
                        s.search = TextEdit::new("");
                        s.selection.search.clear();
                        s.selection.filters = Default::default();
                        s.selection_changed();
                    }),
                );
        } else {
            empty = empty.child(label("No runs yet", 13., MUTED));
        }
        side = side.child(empty.absolute(0., 90.));
    } else {
        let list = scroll("runs", 219., h)
            .child(content)
            .on_scroll_offset_state(|s: &mut State, pos, tx| {
                s.sidebar_scroll = pos.offset[1];
                tx.instant();
            });
        side = side.child(list.absolute(0., 90.));
    }
    if total > h {
        let max = total - h;
        let thumb = (h * h / total).max(24.);
        let travel = h - thumb;
        let y = s.sidebar_scroll.clamp(0., max) * travel / max;
        side = side.child(
            el().key("runs-track")
                .size(10., h)
                .wheel_scrolls("runs")
                .child(
                    el().size(3., thumb)
                        .radius(1.5)
                        .fill(c(MUTED).alpha(0.46))
                        .absolute(4., y),
                )
                .on_drag_any(move |d, tx| {
                    if d.phase == rune::Phase::Down {
                        d.data = if (y..=y + thumb).contains(&d.y) {
                            d.y - y
                        } else {
                            thumb / 2.
                        };
                    }
                    tx.scroll_to_y("runs", (d.y - d.data).clamp(0., travel) * max / travel);
                    tx.instant();
                })
                .absolute(209., 90.),
        );
    }
    side
}

#[test]
fn virtual_window_clamps_and_overscans() {
    assert_eq!(window(0, 0., 597.), 0..0);
    assert_eq!(window(500, 0., 597.), 0..16);
    assert_eq!(window(500, 10010., 597.), 196..217);
    assert_eq!(window(500, 30000., 597.), 484..500);
    assert_eq!(window(3, 30000., 597.), 0..3);
    assert_eq!(window(10000, 10010., 597.), 196..217);
}
