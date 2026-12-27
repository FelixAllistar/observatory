use super::*;

const SIDE_W: f32 = 236.;
const ROW: f32 = 46.;

fn window(count: usize, scroll: f32, height: f32) -> std::ops::Range<usize> {
    let offset = scroll.clamp(0., (count as f32 * ROW - height).max(0.));
    (offset.div_euclid(ROW) as usize).saturating_sub(4)
        ..count.min(((offset + height) / ROW).ceil() as usize + 4)
}

fn search_icon() -> El {
    let lens = Shape::new()
        .stroke(
            (0..=20)
                .map(|i| {
                    let t = i as f32 * std::f32::consts::TAU / 20.;
                    [5.5 + 4.5 * t.cos(), 5.5 + 4.5 * t.sin()]
                })
                .collect::<Vec<_>>(),
            1.1,
            c(MUTED),
        )
        .stroke(vec![[9., 9.], [13., 13.]], 1.1, c(MUTED))
        .view_box(14., 14.);
    canvas(lens).cache().size(14., 14.).absolute(14., 15.)
}

/// Crisp vector sweep icon (3-branch parallel fan) so sweeps are immediately recognizable
/// without needing a highlighted row box.
fn sweep_icon(color: u32, filled: bool) -> El {
    let ink = c(color).alpha(if filled { 1.0 } else { 0.45 });
    let shape = Shape::new()
        .segment([2., 6.], [6., 6.], 1.2, rune::LineCap::Round, ink)
        .segment([6., 6.], [10.5, 2.2], 1.1, rune::LineCap::Round, ink)
        .segment([6., 6.], [10.5, 6.], 1.1, rune::LineCap::Round, ink)
        .segment([6., 6.], [10.5, 9.8], 1.1, rune::LineCap::Round, ink)
        .rounded_rect([0.5, 4.5, 3., 3.], 1.5, ink)
        .rounded_rect([9.5, 1., 2.5, 2.5], 1.25, ink)
        .rounded_rect([9.5, 4.75, 2.5, 2.5], 1.25, ink)
        .rounded_rect([9.5, 8.5, 2.5, 2.5], 1.25, ink)
        .view_box(13., 12.);
    canvas(shape).cache().size(13., 12.)
}

/// Selection state indicator circle:
/// - Focused + selected: solid dot with crisp outer halo ring
/// - Selected (plotted): solid dot
/// - Unselected: hollow circle outline
fn run_dot(color: u32, selected: bool, focused: bool) -> El {
    let mut box_el = el().size(18., ROW).center();
    if focused && selected {
        box_el = box_el
            .child(
                el().size(14., 14.)
                    .radius(7.)
                    .border(1.2, c(color).alpha(0.65))
                    .absolute(2., (ROW - 14.) * 0.5),
            )
            .child(
                el().size(8., 8.)
                    .radius(4.)
                    .fill(c(color))
                    .absolute(5., (ROW - 8.) * 0.5),
            );
    } else if selected {
        box_el = box_el.child(
            el().size(8., 8.)
                .radius(4.)
                .fill(c(color))
                .absolute(5., (ROW - 8.) * 0.5),
        );
    } else {
        box_el = box_el.child(
            el().size(8., 8.)
                .radius(4.)
                .fill(c(color).alpha(if focused { 0.25 } else { 0.0 }))
                .border(1.2, c(color).alpha(if focused { 0.9 } else { 0.55 }))
                .absolute(5., (ROW - 8.) * 0.5),
        );
    }
    box_el
}

pub fn sidebar(layer: &mut Vec<El>, s: &State, height: f32) -> El {
    thread_local! { static ICON: El = search_icon(); }
    let runs = &s.index.visible;
    let in_env = s.active_env.is_some();
    let mut side = el()
        .size(SIDE_W, height)
        .fill(c(PANEL))
        .child(rule(1., height).absolute(SIDE_W - 1., 0.))
        .child(ICON.with(Clone::clone))
        .child(
            text_input(&s.search, TextStyle::new(13., 400.))
                .size(SIDE_W - 44., 28.)
                .color(c(WHITE))
                .placeholder(
                    if let Some(ae) = s.active_env.as_deref() {
                        format!("Search {ae} runs…")
                    } else {
                        "Search runs…".into()
                    },
                    c(MUTED),
                )
                .on_edit(|s: &mut State| &mut s.search)
                .on_input_change(|s: &mut State, tx| {
                    s.selection.search = s.search.text.to_lowercase();
                    tx.scroll_to_y("runs", 0.);
                    s.selection_changed();
                })
                .key("search")
                .absolute(34., 9.),
        )
        .child(rule(SIDE_W - 20., 1.).absolute(10., 40.))
        .child(rule(SIDE_W - 1., 1.).absolute(0., 76.));

    for i in 0..FILTERS.len() {
        if i == 0 && in_env {
            continue;
        }
        if i == 3 && s.selection.filters[i].is_empty() && !s.index.sweeps {
            continue;
        }
        let (x, y, w) = if in_env {
            [
                (0., 0., 0.),
                (8., 47., 138.),
                (76., height - 29., 68.),
                (6., height - 29., 70.),
            ][i]
        } else {
            [
                (8., 47., 74.),
                (82., 47., 78.),
                (76., height - 29., 68.),
                (6., height - 29., 70.),
            ][i]
        };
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
    let top_y = 77.;
    let bot_h = if has_hidden { 62. } else { 36. };
    let h = (height - top_y - bot_h).max(40.);
    let items = &s.index.sidebar_items;
    let total = items.len() as f32 * ROW;
    let mut content = el().size(SIDE_W - 1., total).shrink_by(0.);

    for pos in window(items.len(), s.sidebar_scroll, h) {
        let line = match &items[pos] {
            cache::SidebarItem::Sweep(sw_key) => {
                let Some(sw) = s.index.sweep_map.get(sw_key) else {
                    continue;
                };
                let expanded = s.expanded_sweeps.contains(sw_key);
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
                    .size(18., ROW)
                    .center()
                    .help(
                        if expanded {
                            "Collapse sweep trials"
                        } else {
                            "Expand sweep trials"
                        }
                        .to_owned(),
                    )
                    .child(mono(if expanded { "▾" } else { "▸" }, 11., MUTED))
                    .on_press(move |s: &mut State| {
                        if !s.expanded_sweeps.remove(&exp_key) {
                            s.expanded_sweeps.insert(exp_key.clone());
                        }
                        s.index = cache::RunIndex::build(s);
                    });
                let icon = el()
                    .size(18., ROW)
                    .center()
                    .child(sweep_icon(sw_color, any_on));
                let running = sw.active_count > 0;
                let sw_alert: Option<&str> = sw
                    .runs
                    .iter()
                    .filter_map(|&ri| s.index.run_alerts.get(id(&s.data.runs[ri])).map(String::as_str))
                    .max_by_key(|sev| if *sev == "error" { 2u8 } else { 1u8 });
                let has_right_badge = running || sw_alert.is_some();
                let ink = if any_on { WHITE } else { MUTED };
                let avail = SIDE_W - 44.;
                let name_w = avail - if has_right_badge { 76. } else { 64. };
                let sub = if running {
                    format!("{} live · {} trials", sw.active_count, sw.runs.len())
                } else if let Some(max_r) = sw.max_runs {
                    format!("{}/{max_r} done", sw.runs.len())
                } else {
                    format!("{} trials", sw.runs.len())
                };
                let tip = if sw.history_path.is_empty() {
                    format!("Sweep: {} — click to inspect, Ctrl+click to toggle, double-click to collapse", sw.key)
                } else {
                    format!("Sweep: {} ({}) — click to inspect, Ctrl+click to toggle, double-click to collapse", sw.key, sw.history_path)
                };
                let best_s = sw.best_score.map(num).unwrap_or_else(|| "—".into());
                let dbl_key = sw_key.clone();
                let info = el()
                    .size(avail, ROW)
                    .child(
                        mono(&sw.label, 12., ink)
                            .w(name_w)
                            .truncate_fade()
                            .help(tip)
                            .absolute(0., 7.),
                    )
                    .child(right(best_s, 12.5, if any_on { GOLD } else { MUTED }, 52.).absolute(name_w, 6.))
                    .child(right(num(sw.max_steps as f32), 11., MUTED, 52.).absolute(name_w, 23.))
                    .child(
                        mono(sub, 10.5, if running { PRIMARY } else { MUTED })
                            .w(name_w)
                            .truncate_fade()
                            .absolute(0., 24.),
                    )
                    .on_press(move |s: &mut State| s.open_sweep(&focus_key))
                    .on_press_with(rune::Mods::CTRL, move |s: &mut State| {
                        for h in &tog_hashes {
                            if any_on {
                                s.selection.excluded.insert(h.clone());
                            } else {
                                s.selection.excluded.remove(h);
                            }
                        }
                        s.selection_changed();
                    })
                    .on_double_press(move |s: &mut State| {
                        s.expanded_sweeps.remove(&dbl_key);
                        s.index = cache::RunIndex::build(s);
                    });
                // Same clean flat background as normal runs — NO permanent dark highlight box!
                let mut row = rect(SIDE_W - 1., ROW, PANEL, 0.)
                    .hover_fill(c(RAISED))
                    .on_secondary_press(move |s: &mut State, p, _| {
                        s.menu = None;
                        s.ctx_menu = Some(ContextMenu {
                            x: p.x,
                            y: p.y,
                            target: ContextTarget::Sweep(ctx_key.clone()),
                        });
                    })
                    .child(chevron.absolute(3., 0.))
                    .child(icon.absolute(20., 0.))
                    .child(info.absolute(40., 0.));
                match (running, sw_alert) {
                    (true, Some(sev)) => {
                        row = row
                            .child(live_spinner(9.).absolute(SIDE_W - 19., 10.))
                            .child(
                                alert_icon(sev, 10.5)
                                    .help("Active alert in this sweep".to_owned())
                                    .absolute(SIDE_W - 19.5, 25.),
                            );
                    }
                    (true, None) => {
                        row = row.child(live_spinner(10.).absolute(SIDE_W - 19., 18.));
                    }
                    (false, Some(sev)) => {
                        row = row.child(
                            alert_icon(sev, 11.)
                                .help("Active alert in this sweep".to_owned())
                                .absolute(SIDE_W - 19.5, 17.),
                        );
                    }
                    (false, None) => {}
                }
                row.key(format!("sw-{sw_key}"))
            }
            cache::SidebarItem::Trial(ri) | cache::SidebarItem::Run(ri) => {
                let is_trial = matches!(items[pos], cache::SidebarItem::Trial(_));
                let r = &s.data.runs[*ri];
                let hash = id(r).to_string();
                let on = !s.selection.excluded.contains(&hash);
                let focused = s.focused_sweep.is_none() && hash == s.data.focus;
                let dot_x = if is_trial { 18. } else { 6. };
                let info_x = if is_trial { 40. } else { 28. };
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
                let run_alert = s.index.run_alerts.get(&hash).map(String::as_str);
                let has_right_badge = running || run_alert.is_some();
                let ink = if on { WHITE } else { MUTED };
                let avail = SIDE_W - info_x - 4.;
                let name_w = avail - if has_right_badge { 76. } else { 64. };
                let ctrl_hash = hash.clone();
                let shift_hash = hash.clone();
                let info = el()
                    .size(avail, ROW)
                    .child(
                        mono(&title_txt, 12., ink)
                            .w(name_w)
                            .truncate_fade()
                            .help(format!(
                                "{} — click: inspect · Ctrl+click: toggle · Shift+click: select range",
                                field(r, "run_id")
                            ))
                            .absolute(0., 7.),
                    )
                    .child(right(s.score(r), 12.5, ink, 54.).absolute(name_w, 6.))
                    .child(
                        right(
                            num(s.value(r, "steps").unwrap_or_default()),
                            11.,
                            MUTED,
                            54.,
                        )
                        .absolute(name_w, 23.),
                    )
                    .child(
                        mono(sub_txt, 10.5, if running { PRIMARY } else { MUTED })
                            .w(name_w)
                            .truncate_fade()
                            .absolute(0., 24.),
                    )
                    .on_press({
                        let hash = hash.clone();
                        move |s: &mut State| s.select_single_run(&hash, true)
                    })
                    .on_press_with(rune::Mods::CTRL, move |s: &mut State| {
                        s.toggle_compare_run(&ctrl_hash);
                    })
                    .on_press_with(rune::Mods::SHIFT, move |s: &mut State| {
                        s.select_range_to(&shift_hash);
                    });
                let ctx_hash = hash.clone();
                // NO permanent row highlight — circle communicates selection cleanly!
                let mut row = rect(SIDE_W - 1., ROW, PANEL, 0.)
                    .hover_fill(c(RAISED))
                    .on_secondary_press(move |s: &mut State, p, _| {
                        s.menu = None;
                        s.ctx_menu = Some(ContextMenu {
                            x: p.x,
                            y: p.y,
                            target: ContextTarget::Run(ctx_hash.clone()),
                        });
                    })
                    .child(run_dot(s.color(r), on, focused).absolute(dot_x, 0.))
                    .child(info.absolute(info_x, 0.));
                if is_trial {
                    row = row.child(
                        el().size(1., ROW)
                            .fill(c(EDGE))
                            .absolute(11., 0.),
                    );
                }
                match (running, run_alert) {
                    (true, Some(sev)) => {
                        row = row
                            .child(
                                live_spinner(9.)
                                    .help("Actively streaming".to_owned())
                                    .absolute(SIDE_W - 19., 10.),
                            )
                            .child(
                                alert_icon(sev, 10.5)
                                    .help("Active alert on this run — open Alerts to inspect".to_owned())
                                    .absolute(SIDE_W - 19.5, 25.),
                            );
                    }
                    (true, None) => {
                        row = row.child(
                            live_spinner(10.)
                                .help("Actively streaming".to_owned())
                                .absolute(SIDE_W - 19., 18.),
                        );
                    }
                    (false, Some(sev)) => {
                        row = row.child(
                            alert_icon(sev, 11.)
                                .help("Active alert on this run — open Alerts to inspect".to_owned())
                                .absolute(SIDE_W - 19.5, 17.),
                        );
                    }
                    (false, None) => {}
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
                66.,
                s.selection.hide_smoke,
            )
            .help("Hide stopped/finished smoke tests under 1M steps".to_owned())
            .on_press(|s: &mut State| {
                s.selection.hide_smoke = !s.selection.hide_smoke;
                s.save_prefs();
                s.selection_changed();
            })
            .absolute(4., height - 34.),
        );
    }

    // Running filter pill + All / None quick toggles
    let run_only = s.index.visible.iter().all(|&i| {
        let r = &s.data.runs[i];
        let on = !s.selection.excluded.contains(id(r));
        on == (r["status"] == "running")
    }) && s.index.active > 0;
    side = side
        .child(
            pill("Running", 66., run_only)
                .on_press(|s: &mut State| {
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
                        if active {
                            s.selection.excluded.remove(&key);
                        } else {
                            s.selection.excluded.insert(key);
                        }
                    }
                    s.selection_changed();
                })
                .absolute(SIDE_W - 76., 45.),
        )
        .child(rule(SIDE_W - 1., 1.).absolute(0., height - bot_h));

    for (i, t) in ["All", "None"].iter().enumerate() {
        side = side.child(
            action(t, [34., 42.][i], false)
                .on_press(move |s: &mut State| {
                    let ids: Vec<_> = s
                        .index
                        .visible
                        .iter()
                        .map(|&i| id(&s.data.runs[i]).to_string())
                        .collect();
                    for key in ids {
                        if i == 0 {
                            s.selection.excluded.remove(&key);
                        } else {
                            s.selection.excluded.insert(key);
                        }
                    }
                    s.selection_changed();
                })
                .absolute([SIDE_W - 82., SIDE_W - 46.][i], height - 34.),
        );
    }

    if has_hidden {
        let hidden_n = s.selection.hidden.len();
        side = side
            .child(rule(SIDE_W - 1., 1.).absolute(0., height - 61.))
            .child(
                el().size(SIDE_W - 1., 26.)
                    .hover_fill(c(RAISED))
                    .child(label(format!("{hidden_n} hidden"), 11.5, MUTED).absolute(12., 5.))
                    .child(label("Restore", 11.5, PRIMARY).absolute(SIDE_W - 62., 5.))
                    .on_press(|s: &mut State| s.restore_hidden_runs())
                    .absolute(0., height - 60.),
            );
    }

    if runs.is_empty() {
        let mut empty = col().size(SIDE_W - 1., h).center().gap(10.);
        if has_hidden {
            empty = empty
                .child(label(format!("{} runs hidden", s.selection.hidden.len()), 12.5, MUTED))
                .child(action("Restore hidden", 118., true).on_press(|s: &mut State| s.restore_hidden_runs()));
        } else if !s.data.runs.is_empty() {
            empty = empty
                .child(label("No matching runs", 12.5, MUTED))
                .child(action("Clear filters", 108., false).on_press(|s: &mut State| {
                    s.search = TextEdit::new("");
                    s.selection.search.clear();
                    s.selection.filters = Default::default();
                    s.selection_changed();
                }));
        } else {
            empty = empty.child(label("No runs yet", 12.5, MUTED));
        }
        side = side.child(empty.absolute(0., top_y));
    } else {
        let list = scroll("runs", SIDE_W - 1., h)
            .child(content)
            .on_scroll_offset_state(|s: &mut State, pos, tx| {
                s.sidebar_scroll = pos.offset[1];
                tx.instant();
            });
        side = side.child(list.absolute(0., top_y));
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
                        .fill(c(MUTED).alpha(0.4))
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
                .absolute(SIDE_W - 11., top_y),
        );
    }
    side
}

#[test]
fn virtual_window_clamps_and_overscans() {
    assert_eq!(window(0, 0., 597.), 0..0);
    assert_eq!(window(500, 0., 597.), 0..17);
    assert_eq!(window(500, 10010., 597.), 213..235);
    assert_eq!(window(500, 30000., 597.), 483..500);
    assert_eq!(window(3, 30000., 597.), 0..3);
    assert_eq!(window(10000, 10010., 597.), 213..235);
}
