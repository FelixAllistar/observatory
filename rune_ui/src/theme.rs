use super::*;
use rune_kit::{Kit, Select, SelectAppearance};

/// Global wheel zoom steps (+1 = zoom in, -1 = zoom out), respecting global `invert_zoom`.
pub fn wheel_zoom_steps(s: &State, ev: &rune::WheelEvent) -> f32 {
    let raw = ev
        .ticks
        .filter(|t| *t != 0.0)
        .unwrap_or(ev.dy / 40.0)
        .clamp(-4.0, 4.0);
    if s.invert_zoom { -raw } else { raw }
}

/// Global horizontal pan delta in points (+ = move content right / viewport left),
/// respecting global `invert_pan`. Handles both tilt-wheel (`ev.dx`) and `Shift+wheel`.
pub fn wheel_hpan_px(s: &State, ev: &rune::WheelEvent) -> Option<f32> {
    let raw = if ev.dx.abs() > ev.dy.abs() && ev.dx != 0.0 {
        Some(ev.dx)
    } else if ev.mods.shift && ev.dy != 0.0 {
        Some(ev.dy)
    } else {
        None
    }?;
    Some(if s.invert_pan { -raw } else { raw })
}

pub fn pill(label_txt: &str, w: f32, active: bool) -> El {
    el().size(w, 24.)
        .radius(4.)
        .fill(c(if active { 0x1D3347 } else { RAISED }))
        .border(1., c(if active { 0x375570 } else { EDGE }))
        .hover_fill(c(HIGHEST))
        .center()
        .role("button")
        .label(label_txt.to_owned())
        .focusable(true)
        .child(mono(
            label_txt,
            11.5,
            if active { PRIMARY } else { MUTED },
        ))
}

/// Crisp vector alert icon (filled triangle with `!` cutout) for error/warn/drop signals.
pub fn alert_icon(severity: &str, size: f32) -> El {
    let col = match severity {
        "error" => ROSE,
        "warn" => GOLD,
        _ => MUTED,
    };
    let ink = c(col);
    let cut = c(SURFACE_LOWEST);
    let s = size;
    let cx = s * 0.5;
    let top = [cx, s * 0.10];
    let bl = [s * 0.08, s * 0.88];
    let br = [s * 0.92, s * 0.88];
    let shape = Shape::new()
        .triangles(vec![top, br, bl], [ink.alpha(0.92)])
        .segment(top, br, 1.1, rune::LineCap::Round, ink)
        .segment(br, bl, 1.1, rune::LineCap::Round, ink)
        .segment(bl, top, 1.1, rune::LineCap::Round, ink)
        .segment(
            [cx, s * 0.36],
            [cx, s * 0.62],
            (s * 0.13).max(1.2),
            rune::LineCap::Round,
            cut,
        )
        .rounded_rect(
            [cx - s * 0.075, s * 0.71, s * 0.15, s * 0.15],
            s * 0.075,
            cut,
        );
    canvas(shape.view_box(s, s)).cache().size(s, s)
}

pub fn kit() -> &'static Kit {
    static KIT: std::sync::OnceLock<Kit> = std::sync::OnceLock::new();
    KIT.get_or_init(|| {
        let mut k = rune_theme_opencode::kit(true).clone();
        let p = &mut k.c;
        p.page = c(BG);
        p.bg_base = c(PANEL);
        p.bg_deep = c(SURFACE_LOWEST);
        p.layer_01 = c(PANEL);
        p.layer_02 = c(RAISED);
        p.layer_03 = c(EDGE);
        p.bg_button_neutral = c(RAISED);
        p.bg_accent = c(PRIMARY);
        p.bg_contrast = c(PRIMARY);
        p.text_contrast = c(0x24435D);
        p.std_text = c(WHITE);
        p.text_accent = c(PRIMARY);
        p.text_base = c(WHITE);
        p.text_strong = c(WHITE);
        p.text_muted = c(MUTED);
        p.text_weak = c(MUTED);
        p.icon_accent = c(PRIMARY);
        p.border_base = c(EDGE);
        p.border_muted = c(EDGE);
        p.border_weak = c(EDGE);
        p.border_focus = c(PRIMARY);
        p.border_active = c(PRIMARY);
        p.surface_base = c(PANEL);
        p.surface_weak = c(BG);
        p.surface_raised = c(RAISED);
        p.surface_raised_base = c(RAISED);
        p.surface_hover = c(HIGHEST);
        p.surface_float = c(ELEVATED);
        k
    })
}
pub fn action(t: &str, w: f32, solid: bool) -> El {
    let button = el()
        .size(w, 30.)
        .center()
        .role("button")
        .label(t.to_owned())
        .focusable(true)
        .hover_brightness(1.4);
    if solid {
        button.fill(c(0xc3cedf)).child(label(t, 13., BG))
    } else {
        button.child(label(t, 13., MUTED))
    }
}
pub fn link(t: &str, w: f32, on: bool) -> El {
    el().size(w, 30.)
        .center()
        .role("button")
        .label(t.to_owned())
        .focusable(true)
        .hover_brightness(1.5)
        .child(label(t, 13., if on { WHITE } else { MUTED }))
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Menu {
    Filter(usize),
    Metric,
    XAxis,
    Scatter(usize),
    Checkpoint,
}

pub fn pick(s: &State, layer: &mut Vec<El>, slot: Menu, w: f32, options: Vec<String>) -> El {
    if matches!(slot, Menu::Metric | Menu::Scatter(_)) {
        return searchable_pick(s, layer, slot, w, options);
    }
    let selected = match slot {
        Menu::Filter(i) => &s.selection.filters[i],
        Menu::XAxis => &s.x,
        Menu::Metric | Menu::Scatter(_) => unreachable!(),
        Menu::Checkpoint => unreachable!("checkpoint uses its numeric ID"),
    };
    let items = options.into_iter().map(|key| {
        let name = match slot {
            Menu::Filter(i) if key.is_empty() => {
                ["All envs", "All boxes", "All states", "All sweeps"][i]
            }
            _ => key.as_str(),
        };
        let item = rune_kit::SelectOption::new(&key, name);
        if name != key && !key.is_empty() {
            item.detail(key)
        } else {
            item
        }
    });
    let display = match slot {
        Menu::Filter(i) if selected.is_empty() => ["All envs", "All boxes", "Status", "Sweep"][i],
        _ => selected.as_str(),
    };
    select(
        s,
        layer,
        slot,
        w,
        Select::options(format!("{slot:?}"), items)
            .current(Some(selected))
            .current_label(Some(display.to_owned())),
    )
}

fn searchable_pick(
    s: &State,
    layer: &mut Vec<El>,
    slot: Menu,
    w: f32,
    mut options: Vec<String>,
) -> El {
    let selected = match slot {
        Menu::Metric => s.metric.as_str(),
        Menu::Scatter(i) => s.axes[i].as_str(),
        _ => "",
    };
    // Always ensure `env/score` (if present) sits #1 at the top, followed by case-insensitive order
    options.sort_by(|a, b| {
        let rank = |k: &str| match (slot, k) {
            (_, "env/score") => 0u8,
            (Menu::Scatter(_), "uptime") => 1,
            (Menu::Scatter(_), "steps") => 2,
            (Menu::Scatter(_), "epoch") => 3,
            (_, "score") => 4,
            (Menu::Scatter(_), "env" | "sweep" | "fixed") => 5,
            _ => 6,
        };
        rank(a)
            .cmp(&rank(b))
            .then_with(|| a.to_ascii_lowercase().cmp(&b.to_ascii_lowercase()))
            .then_with(|| a.cmp(b))
    });
    options.dedup();
    let display_txt = if matches!(slot, Menu::Scatter(_)) && selected.starts_with("cfg.") {
        selected.rsplit('.').next().unwrap_or(selected)
    } else {
        selected
    };
    let is_open = s.menu == Some(slot);
    let trig = el()
        .key(format!("pick-trig-{slot:?}"))
        .size(w.max(64.), 26.)
        .radius(4.)
        .fill(c(if is_open { 0x162230 } else { 0x0E1620 }))
        .border(1., c(if is_open { PRIMARY } else { 0x243140 }))
        .hover_fill(c(RAISED))
        .role("button")
        .focusable(true)
        .help(selected.to_owned())
        .child(
            mono(display_txt, 12., WHITE)
                .w((w - 26.).max(32.))
                .truncate_fade()
                .absolute(8., 5.),
        )
        .child(mono(if is_open { "▴" } else { "▾" }, 10., MUTED).absolute(w - 16., 6.))
        .on_press(move |s: &mut State| {
            if s.menu == Some(slot) {
                s.menu = None;
            } else {
                s.menu = Some(slot);
                s.menu_search = TextEdit::new("");
            }
            s.ctx_menu = None;
        });

    let pop_w = 276.;
    let q = s.menu_search.text.trim().to_ascii_lowercase();
    let filtered: Vec<String> = options
        .into_iter()
        .filter(|k| q.is_empty() || k.to_ascii_lowercase().contains(&q))
        .collect();
    let row_h = 26.;
    let list_h = ((filtered.len().max(1) as f32) * row_h).clamp(32., 286.);
    let search_h = 36.;
    let total_h = search_h + list_h + 6.;

    let mut content = el()
        .size(pop_w, total_h)
        .radius(6.)
        .fill(c(PANEL))
        .border(1., c(0x2F3D4D))
        .child(
            text_input(&s.menu_search, TextStyle::new(12., 400.))
                .key(format!("menu-search-{slot:?}"))
                .size(pop_w - 16., 24.)
                .padding(5.)
                .radius(4.)
                .fill(c(SURFACE_LOWEST))
                .border(1., c(EDGE))
                .color(c(WHITE))
                .placeholder(
                    if matches!(slot, Menu::Metric) {
                        "Search metrics…"
                    } else {
                        "Search axes…"
                    },
                    c(MUTED),
                )
                .on_edit(|s: &mut State| &mut s.menu_search)
                .absolute(8., 6.),
        )
        .child(el().size(pop_w, 1.).fill(c(0x1C2733)).absolute(0., search_h));

    if !q.is_empty() {
        content = content.child(
            el().size(20., 20.)
                .radius(3.)
                .center()
                .hover_fill(c(RAISED))
                .child(mono("×", 12., MUTED))
                .on_press(|s: &mut State| s.menu_search = TextEdit::new(""))
                .absolute(pop_w - 30., 8.),
        );
    }

    if filtered.is_empty() {
        content = content.child(
            label("No matching metrics", 12., MUTED).absolute(12., search_h + 10.),
        );
    } else {
        let mut sc = scroll(&format!("menu-list-{slot:?}"), pop_w - 2., list_h);
        for (i, key) in filtered.into_iter().enumerate() {
            let active = key == selected;
            let disp = if matches!(slot, Menu::Scatter(_)) && key.starts_with("cfg.") {
                key.rsplit('.').next().unwrap_or(&key).to_owned()
            } else {
                key.clone()
            };
            let val = key.clone();
            let mut row = el()
                .key(format!("mopt-{i}-{key}"))
                .size(pop_w - 2., row_h)
                .fill(c(if active { 0x13202E } else { PANEL }))
                .hover_fill(c(RAISED))
                .child(
                    mono(disp, 11.5, if active { PRIMARY } else { WHITE })
                        .w(pop_w - 24.)
                        .truncate_fade()
                        .absolute(12., 5.),
                )
                .on_press(move |s: &mut State| s.choose(slot, val.clone()));
            if active {
                row = row.child(el().size(2., row_h - 6.).fill(c(PRIMARY)).absolute(0., 3.));
            }
            sc = sc.child(row);
        }
        content = content.child(sc.absolute(1., search_h + 2.));
    }

    rune_kit::Popover::new(format!("pop-{slot:?}"))
        .trigger(trig)
        .open(is_open)
        .padding(0.0)
        .width(pop_w)
        .on_close(|s: &mut State| {
            s.menu = None;
            s.menu_search = TextEdit::new("");
        })
        .child(content)
        .build(kit(), layer)
}

pub fn select(s: &State, layer: &mut Vec<El>, slot: Menu, w: f32, control: Select) -> El {
    let mut theme = kit().clone();
    let control = if matches!(slot, Menu::Filter(_)) {
        theme.c.text_base = c(MUTED);
        theme.ty.small_medium = TextStyle::new(11.5, 400.);
        control.control_size(rune_kit::ControlSize::Small)
    } else {
        control
    };
    control
        .appearance(SelectAppearance::Inline)
        .width(w)
        .menu_min_width(230.)
        .open(s.menu == Some(slot))
        .on_toggle(move |s: &mut State| s.menu = (s.menu != Some(slot)).then_some(slot))
        .on_close(|s: &mut State| s.menu = None)
        .on_choose(move |s: &mut State, v, _| s.choose(slot, v.into()))
        .build(&theme, layer)
        .max_w(w)
}
