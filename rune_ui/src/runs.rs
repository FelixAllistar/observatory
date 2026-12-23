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
    let items = &s.index.sidebar_items;
    let total = items.len() as f32 * ROW;
    let mut content = el().size(219., total).shrink_by(0.);
    for pos in window(items.len(), s.sidebar_scroll, h) {
        let line = match &items[pos] {
            cache::SidebarItem::Sweep(sw_key) => {
                let Some(sw) = s.index.sweep_map.get(sw_key) else {
                    continue;
                };
                let expanded = s.expanded_sweeps.contains(sw_key);
                let focused = s.focused_sweep.as_deref() == Some(sw_key.as_str());
                let all_hashes: Vec<String> = sw
                    .runs
                    .iter()
                    .map(|&ri| id(&s.data.runs[ri]).to_owned())
                    .collect();
                let any_on = all_hashes.iter().any(|h| !s.selection.excluded.contains(h));
                let sw_color = s.colors.get(sw_key).copied().unwrap_or(GOLD);
                let exp_key = sw_key.clone();
                let tog_hashes = all_hashes.clone();
                let focus_key = sw_key.clone();
                let ctx_key = sw_key.clone();
                let chevron = el()
                    .size(22., 50.)
                    .center()
                    .help(
                        if expanded {
                            "Collapse sweep trials"
                        } else {
                            "Expand sweep trials"
                        }
                        .to_owned(),
                    )
                    .child(mono(if expanded { "▾" } else { "▸" }, 11.5, MUTED))
                    .on_press(move |s: &mut State| {
                        if !s.expanded_sweeps.remove(&exp_key) {
                            s.expanded_sweeps.insert(exp_key.clone());
                        }
                        s.index = cache::RunIndex::build(s);
                    });
                let dot = el()
                    .size(18., 50.)
                    .center()
                    .help(
                        if any_on {
                            "Sweep plotted — click to exclude all trials"
                        } else {
                            "Sweep excluded — click to include all trials"
                        }
                        .to_owned(),
                    )
                    .child(
                        el().size(9., 9.)
                            .radius(2.5)
                            .fill(c(sw_color).alpha(if any_on { 1. } else { 0.14 }))
                            .border(1., c(sw_color)),
                    )
                    .on_press(move |s: &mut State| {
                        for h in &tog_hashes {
                            if any_on {
                                s.selection.excluded.insert(h.clone());
                            } else {
                                s.selection.excluded.remove(h);
                            }
                        }
                        s.selection_changed();
                    });
                let running = sw.active_count > 0;
                let ink = if any_on { WHITE } else { MUTED };
                let name_w = if running { 98. } else { 110. };
                let sub = if running {
                    format!("{} live · {} trials", sw.active_count, sw.runs.len())
                } else if let Some(max_r) = sw.max_runs {
                    format!("{}/{max_r} done", sw.runs.len())
                } else {
                    format!("{} trials · {}", sw.runs.len(), sw.env)
                };
                let tip = if sw.history_path.is_empty() {
                    sw.key.clone()
                } else {
                    format!("Sweep: {} ({}) — click for leaderboard", sw.key, sw.history_path)
                };
                let best_s = sw.best_score.map(num).unwrap_or_else(|| "—".into());
                let info = el()
                    .size(174., 50.)
                    .child(
                        mono(&sw.label, 12.5, ink)
                            .w(name_w)
                            .truncate_fade()
                            .help(tip)
                            .absolute(0., 7.),
                    )
                    .child(right(best_s, 13., if any_on { GOLD } else { MUTED }, 52.).absolute(name_w, 6.))
                    .child(right(num(sw.max_steps as f32), 11.5, MUTED, 52.).absolute(name_w, 25.))
                    .child(
                        mono(sub, 10.5, if running { MINT } else { MUTED })
                            .w(name_w)
                            .truncate_fade()
                            .absolute(0., 26.),
                    )
                    .on_press(move |s: &mut State| s.focus_sweep(&focus_key));
                let mut row = rect(219., 50., if focused { RAISED } else { 0x0e121a }, 0.)
                    .hover_fill(c(PANEL))
                    .child(rule(219., 1.).absolute(0., 0.))
                    .on_secondary_press(move |s: &mut State, p, _| {
                        s.menu = None;
                        s.ctx_menu = Some(ContextMenu {
                            x: p.x,
                            y: p.y,
                            target: ContextTarget::Sweep(ctx_key.clone()),
                        });
                    })
                    .child(chevron.absolute(2., 0.))
                    .child(dot.absolute(22., 0.))
                    .child(info.absolute(43., 0.));
                if focused {
                    row = row.child(rect(2., 50., sw_color, 0.).absolute(0., 0.));
                }
                if running {
                    row = row.child(live_spinner(11.).absolute(200., 19.));
                }
                row.key(format!("sw-{sw_key}"))
            }
            cache::SidebarItem::Trial(ri) | cache::SidebarItem::Run(ri) => {
                let is_trial = matches!(items[pos], cache::SidebarItem::Trial(_));
                let r = &s.data.runs[*ri];
                let hash = id(r).to_string();
                let on = !s.selection.excluded.contains(&hash);
                let dot_x = if is_trial { 18. } else { 3. };
                let info_x = if is_trial { 48. } else { 34. };
                let dot = el()
                    .size(28., 50.)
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
                let focused = s.focused_sweep.is_none() && hash == s.data.focus;
                let running = r["status"] == "running";
                let box_name = field(r, "box");
                let (title_txt, sub_txt) = if is_trial {
                    let rank_txt = sweeps::sweep_id(r)
                        .and_then(|sk| s.index.sweep_map.get(&sk))
                        .and_then(|sw| sw.runs.iter().position(|&x| x == *ri))
                        .map(|idx| format!("#{} ", idx + 1))
                        .unwrap_or_default();
                    let t = format!("{rank_txt}{}", sweeps::trial_label(r));
                    let st = if running {
                        "live".into()
                    } else if let Some(tg) = final_score(r) {
                        format!("perf {}", num(tg))
                    } else {
                        field(r, "status").to_owned()
                    };
                    (t, st)
                } else {
                    let sub = if !box_name.is_empty() {
                        box_name
                    } else {
                        field(r, "env")
                    };
                    (field(r, "run_id").to_owned(), sub.to_owned())
                };
                let ink = if on { WHITE } else { MUTED };
                let avail = if is_trial { 171. } else { 185. };
                let name_w = avail - if running { 81. } else { 69. };
                let info = el()
                    .size(avail, 50.)
                    .child(
                        mono(&title_txt, 12.5, ink)
                            .w(name_w)
                            .truncate_fade()
                            .help(field(r, "run_id").to_owned())
                            .absolute(0., 7.),
                    )
                    .child(right(s.score(r), 13., ink, 55.).absolute(name_w, 6.))
                    .child(
                        right(
                            num(s.value(r, "steps").unwrap_or_default()),
                            12.,
                            MUTED,
                            55.,
                        )
                        .absolute(name_w, 25.),
                    )
                    .child(
                        mono(sub_txt, 10.5, if running { 0x9fb0c7 } else { MUTED })
                            .w(name_w)
                            .truncate_fade()
                            .absolute(0., 26.),
                    )
                    .on_press({
                        let hash = hash.clone();
                        move |s: &mut State| s.focus(&hash)
                    });
                let ctx_hash = hash.clone();
                let mut row = rect(219., 50., if focused { RAISED } else { BG }, 0.)
                    .hover_fill(c(PANEL))
                    .on_secondary_press(move |s: &mut State, p, _| {
                        s.menu = None;
                        s.ctx_menu = Some(ContextMenu {
                            x: p.x,
                            y: p.y,
                            target: ContextTarget::Run(ctx_hash.clone()),
                        });
                    })
                    .child(dot.absolute(dot_x, 0.))
                    .child(info.absolute(info_x, 0.));
                if is_trial {
                    row = row.child(
                        el().size(1., 50.)
                            .fill(c(0xffffff).alpha(0.08))
                            .absolute(11., 0.),
                    );
                }
                if focused {
                    row = row.child(
                        rect(2., 50., s.color(r), 0.)
                            .help("Focused run (vitals & metrics wall)".to_owned())
                            .absolute(0., 0.),
                    );
                }
                if running {
                    row = row.child(
                        live_spinner(12.)
                            .help("Actively streaming".to_owned())
                            .absolute(199., 19.),
                    );
                }
                row.key(format!("run-{pos}"))
            }
        };
        content = content.child(line.absolute(0., pos as f32 * ROW));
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
