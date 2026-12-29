//! local: the menus' look, a dark blue theme with rounded cards, Segoe UI on Windows, and the widgets the menu and the
//! settings are built from: rows w/ a name and a note on the left and the control on the right, ◀ value ▶ pickers,
//! switches, tabs and wide buttons

use crate::i18n::tr;
use egui::{Color32, CornerRadius, FontFamily, FontId, Margin, RichText, Sense, Stroke, TextStyle, Vec2};

pub const ACCENT: Color32 = Color32::from_rgb(56, 189, 218);
pub const ACCENT_DIM: Color32 = Color32::from_rgb(28, 98, 120);
pub const BACKDROP: Color32 = Color32::from_rgb(12, 18, 28);
pub const CARD: Color32 = Color32::from_rgb(22, 32, 46);
pub const EDGE: Color32 = Color32::from_rgb(42, 58, 78);
pub const TEXT: Color32 = Color32::from_rgb(226, 234, 243);
pub const WEAK: Color32 = Color32::from_rgb(140, 156, 176);
pub const WARN: Color32 = Color32::from_rgb(240, 176, 80);
pub const DANGER: Color32 = Color32::from_rgb(222, 92, 104);

/// the family of the semibold font, when the system has one
pub fn bold() -> FontFamily {
    FontFamily::Name("bold".into())
}

/// the theme, applied once to the interface's context
pub fn apply(ctx: &egui::Context) {
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Small, FontId::new(12.5, FontFamily::Proportional)),
            (TextStyle::Body, FontId::new(15.0, FontFamily::Proportional)),
            (TextStyle::Button, FontId::new(15.0, FontFamily::Proportional)),
            (TextStyle::Heading, FontId::new(22.0, bold())),
            (TextStyle::Monospace, FontId::new(13.5, FontFamily::Monospace)),
        ]
        .into();
        style.spacing.item_spacing = Vec2::new(8.0, 8.0);
        style.spacing.button_padding = Vec2::new(14.0, 7.0);
        style.spacing.interact_size = Vec2::new(40.0, 30.0);
        style.spacing.combo_width = 190.0;
        style.spacing.slider_width = 170.0;
        style.spacing.window_margin = Margin::same(18);
        let v = &mut style.visuals;
        *v = egui::Visuals::dark();
        v.override_text_color = Some(TEXT);
        v.window_fill = BACKDROP;
        v.panel_fill = BACKDROP;
        v.window_stroke = Stroke::new(1.0, EDGE);
        v.window_corner_radius = CornerRadius::same(16);
        v.menu_corner_radius = CornerRadius::same(10);
        v.extreme_bg_color = Color32::from_rgb(12, 19, 29);
        v.faint_bg_color = CARD;
        v.selection.bg_fill = ACCENT_DIM;
        v.selection.stroke = Stroke::new(1.0, ACCENT);
        v.hyperlink_color = ACCENT;
        let radius = CornerRadius::same(9);
        for (w, fill, stroke) in [
            (&mut v.widgets.noninteractive, CARD, EDGE),
            (&mut v.widgets.inactive, Color32::from_rgb(30, 44, 62), EDGE),
            (&mut v.widgets.hovered, Color32::from_rgb(38, 58, 80), ACCENT_DIM),
            (&mut v.widgets.active, ACCENT_DIM, ACCENT),
            (&mut v.widgets.open, Color32::from_rgb(30, 44, 62), ACCENT_DIM),
        ] {
            w.bg_fill = fill;
            w.weak_bg_fill = fill;
            w.bg_stroke = Stroke::new(1.0, stroke);
            w.corner_radius = radius;
            w.fg_stroke = Stroke::new(1.5, TEXT);
        }
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
        v.widgets.hovered.expansion = 0.0;
        v.widgets.active.expansion = 0.0;
    });
}

/// a full-width button, accent-filled when primary, red text when danger
pub fn wide(ui: &mut egui::Ui, text: &str, kind: Kind) -> bool {
    let (fill, ink) = match kind {
        Kind::Primary => (ACCENT, Color32::from_rgb(6, 22, 30)),
        Kind::Plain => (Color32::from_rgb(30, 44, 62), TEXT),
        Kind::Danger => (Color32::from_rgb(52, 30, 38), DANGER),
    };
    let width = ui.available_width();
    ui.add_sized([width, 40.0], egui::Button::new(RichText::new(tr(text)).color(ink).font(FontId::new(15.5, bold()))).fill(fill)).clicked()
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Primary,
    Plain,
    Danger,
}

/// a small heading over a group of rows
pub fn section(ui: &mut egui::Ui, text: &str) {
    ui.add_space(6.0);
    ui.label(RichText::new(tr(text)).color(ACCENT).font(FontId::new(16.0, bold())));
}

/// local: is a controller what drives the menus right now
pub fn pad_used(ctx: &egui::Context) -> bool {
    ctx.data(|data| data.get_temp(egui::Id::new("pad used")).unwrap_or(false))
}

pub fn set_pad_used(ctx: &egui::Context, used: bool) {
    ctx.data_mut(|data| data.insert_temp(egui::Id::new("pad used"), used));
}

/// local: a frame around what the controller is on, scrolled into view when it gets there
pub fn pad_focus(ctx: &egui::Context) {
    if !pad_used(ctx) {
        return;
    }
    let Some(focused) = ctx.memory(|memory| memory.focused()).and_then(|id| ctx.read_response(id)) else { return };
    let layer = egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("pad focus"));
    ctx.layer_painter(layer).rect_stroke(focused.rect.expand(3.0), CornerRadius::same(7), Stroke::new(2.0, Color32::WHITE), egui::StrokeKind::Outside);
}

/// local: at the end of a scrolled page: brings the controller's focus into view when it isn't in a row
pub fn pad_reveal(ui: &mut egui::Ui) {
    if !pad_used(ui.ctx()) {
        return;
    }
    let focused = ui.memory(|memory| memory.focused()).and_then(|id| ui.ctx().read_response(id));
    let Some(focused) = focused.filter(|focused| focused.layer_id == ui.layer_id() && ui.min_rect().contains(focused.rect.center())) else { return };
    if !ui.clip_rect().contains_rect(focused.rect) {
        ui.scroll_to_rect(focused.rect.expand(12.0), None);
    }
}

/// a row: the name on the left, the control on the right; hovering it, or the controller being on its control, makes
/// help the one shown (the note isn't shown: help says it)
pub fn row(ui: &mut egui::Ui, help: &mut String, name: &str, _note: &str, text: &str, control: impl FnOnce(&mut egui::Ui)) {
    let width = ui.available_width();
    let frame = egui::Frame::new().fill(CARD).stroke(Stroke::new(1.0, EDGE)).corner_radius(CornerRadius::same(10)).inner_margin(Margin::symmetric(14, 8));
    let shown = frame.show(ui, |ui| {
        ui.set_width(width - 30.0);
        ui.horizontal(|ui| {
            ui.set_min_height(36.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.label(RichText::new(tr(name)).font(FontId::new(15.5, bold())));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), control);
        });
    });
    let rect = shown.response.rect;
    // the controller's focus counts for the row it's in, the pointer's place only while the pointer is used
    let pad = pad_used(ui.ctx());
    let focused = ui.memory(|memory| memory.focused()).and_then(|id| ui.ctx().read_response(id));
    let on = pad && focused.as_ref().is_some_and(|focused| focused.layer_id == ui.layer_id() && rect.contains(focused.rect.center()));
    // brought into view as the focus gets there
    if let Some(focused) = focused.filter(|_| on) {
        let scrolled = egui::Id::new("pad scrolled to");
        if ui.data(|data| data.get_temp::<egui::Id>(scrolled)) != Some(focused.id) {
            ui.data_mut(|data| data.insert_temp(scrolled, focused.id));
            ui.scroll_to_rect(rect, None);
        }
    }
    if on || (!pad && ui.rect_contains_pointer(rect)) {
        ui.painter().rect_stroke(rect, CornerRadius::same(10), Stroke::new(1.5, ACCENT), egui::StrokeKind::Inside);
        *help = tr(text).to_owned();
    }
    ui.add_space(-2.0);
}

/// ◀ value ▶, the value picked among options by the arrows or by clicking it (the next one)
/// local: a row of buttons, the picked one lit, for a row's control (laid out right to left)
pub fn segments<T: PartialEq + Copy>(ui: &mut egui::Ui, value: &mut T, options: &[(T, &str)]) {
    for &(option, name) in options.iter().rev() {
        let picked = *value == option;
        let text = RichText::new(name).color(if picked { BACKDROP } else { TEXT });
        let button = egui::Button::new(text).fill(if picked { ACCENT } else { CARD }).min_size(Vec2::new(40.0, 26.0));
        if ui.add(button).clicked() {
            *value = option;
        }
    }
}

pub fn pick<T: PartialEq + Copy>(ui: &mut egui::Ui, value: &mut T, options: &[(T, &str)]) {
    let at = options.iter().position(|(option, _)| option == value).unwrap_or(0);
    let arrow = |ui: &mut egui::Ui, text: &str| ui.add(egui::Button::new(RichText::new(text).color(ACCENT)).frame(false).min_size(Vec2::new(22.0, 26.0))).clicked();
    if arrow(ui, "▶") {
        *value = options[(at + 1) % options.len()].0;
    }
    let (rect, response) = ui.allocate_exact_size(Vec2::new(150.0, 26.0), Sense::click());
    ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, tr(options[at].1), FontId::new(15.0, bold()), TEXT);
    if response.clicked() {
        *value = options[(at + 1) % options.len()].0;
    }
    if arrow(ui, "◀") {
        *value = options[(at + options.len() - 1) % options.len()].0;
    }
}

/// an on / off switch
pub fn switch(ui: &mut egui::Ui, on: &mut bool) -> egui::Response {
    let size = Vec2::new(46.0, 24.0);
    let (rect, mut response) = ui.allocate_exact_size(size, Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let t = ui.ctx().animate_bool_responsive(response.id, *on);
    let enabled = ui.is_enabled();
    let track = if enabled { Color32::from_rgb(40, 56, 76).lerp_to_gamma(ACCENT, t) } else { Color32::from_rgb(40, 50, 62) };
    ui.painter().rect_filled(rect, CornerRadius::same(12), track);
    let x = egui::lerp(rect.left() + 12.0..=rect.right() - 12.0, t);
    let knob = if enabled { Color32::WHITE } else { Color32::from_rgb(120, 130, 140) };
    ui.painter().circle_filled(egui::pos2(x, rect.center().y), 9.0, knob);
    ui.painter().text(
        egui::pos2(rect.left() - 10.0, rect.center().y),
        egui::Align2::RIGHT_CENTER,
        tr(if *on { "On" } else { "Off" }),
        FontId::new(14.0, bold()),
        if *on && enabled { ACCENT } else { WEAK },
    );
    response
}

/// a row of tabs, the one at index chosen
pub fn tabs(ui: &mut egui::Ui, index: &mut usize, names: &[&str]) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        for (i, name) in names.iter().enumerate() {
            let chosen = *index == i;
            let text = RichText::new(tr(name)).font(FontId::new(15.5, bold())).color(if chosen { Color32::from_rgb(6, 22, 30) } else { TEXT });
            let button = egui::Button::new(text)
                .fill(if chosen { ACCENT } else { Color32::from_rgb(26, 38, 54) })
                .stroke(Stroke::new(1.0, if chosen { ACCENT } else { EDGE }))
                .corner_radius(CornerRadius { nw: 10, ne: 10, sw: 0, se: 0 })
                .min_size(Vec2::new(0.0, 34.0));
            if ui.add(button).clicked() {
                *index = i;
            }
        }
    });
    let rect = ui.available_rect_before_wrap();
    ui.painter().hline(rect.x_range(), rect.top() - 4.0, Stroke::new(1.5, ACCENT_DIM));
}

/// a key and what it does, for the shortcuts list
pub fn shortcut(ui: &mut egui::Ui, key: &str, what: &str) {
    ui.horizontal(|ui| {
        let galley = ui.painter().layout_no_wrap(key.to_owned(), FontId::new(13.0, bold()), TEXT);
        let width = (galley.size().x + 16.0).max(44.0);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 24.0), Sense::hover());
        ui.painter().rect(rect, CornerRadius::same(6), Color32::from_rgb(30, 44, 62), Stroke::new(1.0, EDGE), egui::StrokeKind::Inside);
        ui.painter().galley(rect.center() - galley.size() / 2.0, galley, TEXT);
        ui.label(RichText::new(tr(what)).color(WEAK));
    });
}

/// local: pictures of the menus, drawn by a small software rasterizer from egui's own meshes, to look at a change w/o
/// Windows (cargo test -p zakuro preview -- --ignored; ZAKURO_PREVIEW=<folder>)
#[cfg(test)]
mod preview {
    use crate::menus::Menus;
    use crate::settings::Settings;
    use egui::epaint::Primitive;
    use std::collections::HashMap;

    struct Canvas {
        w: usize,
        h: usize,
        px: Vec<[f32; 4]>,
        textures: HashMap<egui::TextureId, (usize, usize, Vec<egui::Color32>)>,
    }

    impl Canvas {
        fn apply(&mut self, delta: &egui::TexturesDelta) {
            for (id, deltas) in &delta.set {
              for d in deltas.iter() {
                let egui::ImageData::Color(image) = &d.image;
                let (w, h) = (image.width(), image.height());
                match d.pos {
                    None => drop(self.textures.insert(*id, (w, h, image.pixels.clone()))),
                    Some([x0, y0]) => {
                        let tex = self.textures.get_mut(id).unwrap();
                        for y in 0..h {
                            for x in 0..w {
                                tex.2[(y0 + y) * tex.0 + x0 + x] = image.pixels[y * w + x];
                            }
                        }
                    }
                }
              }
            }
        }
        fn sample(&self, id: egui::TextureId, u: f32, v: f32) -> [f32; 4] {
            let Some((w, h, p)) = self.textures.get(&id) else { return [1.0; 4] };
            let x = ((u * *w as f32) as isize).clamp(0, *w as isize - 1) as usize;
            let y = ((v * *h as f32) as isize).clamp(0, *h as isize - 1) as usize;
            let c = p[y * w + x];
            [c.r() as f32 / 255.0, c.g() as f32 / 255.0, c.b() as f32 / 255.0, c.a() as f32 / 255.0]
        }
        fn draw(&mut self, clip: egui::Rect, mesh: &egui::Mesh) {
            for tri in mesh.indices.chunks(3) {
                let v = [mesh.vertices[tri[0] as usize], mesh.vertices[tri[1] as usize], mesh.vertices[tri[2] as usize]];
                let minx = v.iter().map(|v| v.pos.x).fold(f32::MAX, f32::min).max(clip.min.x).max(0.0) as usize;
                let maxx = v.iter().map(|v| v.pos.x).fold(f32::MIN, f32::max).min(clip.max.x).min(self.w as f32 - 1.0) as usize;
                let miny = v.iter().map(|v| v.pos.y).fold(f32::MAX, f32::min).max(clip.min.y).max(0.0) as usize;
                let maxy = v.iter().map(|v| v.pos.y).fold(f32::MIN, f32::max).min(clip.max.y).min(self.h as f32 - 1.0) as usize;
                let (a, b, c) = (v[0].pos, v[1].pos, v[2].pos);
                let area = (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
                if area.abs() < 1e-6 {
                    continue;
                }
                for y in miny..=maxy {
                    for x in minx..=maxx {
                        let p = egui::pos2(x as f32 + 0.5, y as f32 + 0.5);
                        let w0 = ((b.x - p.x) * (c.y - p.y) - (b.y - p.y) * (c.x - p.x)) / area;
                        let w1 = ((c.x - p.x) * (a.y - p.y) - (c.y - p.y) * (a.x - p.x)) / area;
                        let w2 = 1.0 - w0 - w1;
                        if w0 < -1e-4 || w1 < -1e-4 || w2 < -1e-4 {
                            continue;
                        }
                        let mut col = [0.0f32; 4];
                        for (i, vert) in v.iter().enumerate() {
                            let wgt = [w0, w1, w2][i];
                            let c = vert.color;
                            col[0] += wgt * c.r() as f32 / 255.0;
                            col[1] += wgt * c.g() as f32 / 255.0;
                            col[2] += wgt * c.b() as f32 / 255.0;
                            col[3] += wgt * c.a() as f32 / 255.0;
                        }
                        let u = w0 * v[0].uv.x + w1 * v[1].uv.x + w2 * v[2].uv.x;
                        let vv = w0 * v[0].uv.y + w1 * v[1].uv.y + w2 * v[2].uv.y;
                        let t = self.sample(mesh.texture_id, u, vv);
                        let src = [col[0] * t[0], col[1] * t[1], col[2] * t[2], col[3] * t[3]];
                        let d = &mut self.px[y * self.w + x];
                        for k in 0..3 {
                            d[k] = src[k] + d[k] * (1.0 - src[3]);
                        }
                    }
                }
            }
        }
        fn save(&self, path: &std::path::Path) {
            let mut img = image::RgbaImage::new(self.w as u32, self.h as u32);
            for (i, p) in self.px.iter().enumerate() {
                img.put_pixel((i % self.w) as u32, (i / self.w) as u32, image::Rgba([(p[0] * 255.0) as u8, (p[1] * 255.0) as u8, (p[2] * 255.0) as u8, 255]));
            }
            img.save(path).unwrap();
        }
    }

    fn shoot(name: &str, size: (f32, f32), hover: Option<egui::Pos2>, mut frame: impl FnMut(&mut egui::Ui, &mut Menus, &mut Settings)) {
        let ctx = egui::Context::default();
        super::apply(&ctx);
        let mut fonts = egui::FontDefinitions::default();
        let prop = fonts.families[&egui::FontFamily::Proportional].clone();
        fonts.families.insert(super::bold(), prop);
        // Japanese from the system, as gui.rs falls back on it
        if let Ok(cjk) = std::fs::read("/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc") {
            fonts.font_data.insert("cjk".into(), std::sync::Arc::new(egui::FontData::from_owned(cjk)));
            for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace, super::bold()] {
                fonts.families.entry(family).or_default().push("cjk".into());
            }
        }
        ctx.set_fonts(fonts);
        let mut menus = Menus::default();
        menus.slot = 1;
        let mut settings = Settings::default();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(size.0, size.1));
        let mut canvas = Canvas { w: size.0 as usize, h: size.1 as usize, px: vec![[0.93, 0.93, 0.95, 1.0]; (size.0 * size.1) as usize], textures: HashMap::new() };
        // a stand-in for the game's screens: a light top screen and a dark band, like the reference picture
        for y in 0..canvas.h {
            for x in 0..canvas.w {
                if y > canvas.h / 2 {
                    canvas.px[y * canvas.w + x] = [0.05, 0.05, 0.06, 1.0];
                }
            }
        }
        let mut output = None;
        for i in 0..6 {
            let mut events = Vec::new();
            if let (Some(at), true) = (hover, i >= 1) {
                events.push(egui::Event::PointerMoved(at));
            }
            let input = egui::RawInput { screen_rect: Some(screen), events, time: Some(i as f64), ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| frame(ui, &mut menus, &mut settings));
            canvas.apply(&out.textures_delta);
            out.textures_delta.clear();
            output = Some(out);
        }
        let out = output.unwrap();
        for clipped in ctx.tessellate(out.shapes, 1.0) {
            if let Primitive::Mesh(mesh) = clipped.primitive {
                canvas.draw(clipped.clip_rect, &mesh);
            }
        }
        let dir = std::path::PathBuf::from(std::env::var("ZAKURO_PREVIEW").unwrap_or_else(|_| "/tmp".into()));
        canvas.save(&dir.join(format!("{name}.png")));
    }

    /// the menu and Display tab in each language (ZAKURO_PREVIEW_LANGS=pt,ja…)
    #[test]
    #[ignore]
    fn preview_languages() {
        let langs = std::env::var("ZAKURO_PREVIEW_LANGS").unwrap_or_else(|_| "en,pt,ja".into());
        for lang in langs.split(',') {
            crate::i18n::set(lang);
            shoot(&format!("{lang}_menu"), (1280.0, 800.0), None, |ui, menus, _| {
                menus.menu_open = true;
                menus.game(ui, "Example game", Some(0x0004000000123400), None, true, None, &[], 0, Some("saved 17/12/2026 15:49"));
            });
            shoot(&format!("{lang}_display"), (1280.0, 800.0), Some(egui::pos2(300.0, 640.0)), |ui, menus, settings| {
                let ctx = ui.ctx().clone();
                menus.settings_open = true;
                menus.tab = 0;
                menus.game_name = "Example game".into();
                settings.menu_language = lang.to_owned();
                menus.settings(&ctx, settings, false);
            });
        }
        crate::i18n::set("en");
    }

    #[test]
    #[ignore]
    fn preview() {
        for (name, size) in [("menu_wide", (1280.0, 800.0)), ("menu_narrow", (800.0, 960.0))] {
            shoot(name, size, None, |ui, menus, _| {
                menus.menu_open = true;
                menus.game(ui, "Example game", Some(0x0004000000123400), None, true, None, &[], 0, Some("saved 3 minutes ago"));
            });
        }
        shoot("menu_cheats", (1280.0, 800.0), None, |ui, menus, _| {
            menus.menu_open = true;
            menus.cheats_open = true;
            menus.game(ui, "Example game", Some(0x0004000000123400), None, true, None, &[], 0, Some("saved 3 minutes ago"));
            let ctx = ui.ctx().clone();
            menus.cheats(&ctx, &[crate::menus::CheatView {
                index: 0, name: "60 FPS".into(), enabled: true, notes: String::new(), builtin: false,
            }]);
        });
        for tab in 0..7 {
            for (name, size) in [(format!("settings_{tab}_wide"), (1280.0, 800.0)), (format!("settings_{tab}_narrow"), (800.0, 960.0))] {
                shoot(&name, size, Some(egui::pos2(300.0, 300.0)), |ui, menus, settings| {
                    let ctx = ui.ctx().clone();
                    let ctx = &ctx;
                    menus.settings_open = true;
                    menus.tab = tab;
                    menus.game_name = "Example game".into();
                    menus.settings(ctx, settings, false);
                });
            }
        }
    }
}
