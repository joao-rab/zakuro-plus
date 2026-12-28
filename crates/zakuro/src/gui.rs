//! egui, fed the window's events and turned into an overlay the presenters draw over the screens

use egui::epaint::Primitive;
use egui::{TextureId, ViewportId};
use winit::event::WindowEvent;
use winit::window::Window;

use zakuro_gpu::{Overlay, OverlayMesh, OverlayTexture, OverlayVertex};

pub struct Gui {
    pub ctx: egui::Context,
    state: egui_winit::State,
    /// local: the keys a controller's presses stand for, given to egui with the next frame
    pad: Vec<egui::Event>,
    pad_picks: bool,
}

impl Gui {
    pub fn new(window: &Window) -> Gui {
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts(system_fonts()));
        crate::look::apply(&ctx);
        let state = egui_winit::State::new(
            ctx.clone(),
            ViewportId::ROOT,
            window,
            Some(window.scale_factor() as f32),
            None,
            Some(8192),
        );
        Gui { ctx, state, pad: Vec::new(), pad_picks: false }
    }

    /// hands egui an event, true when it wants it for itself
    pub fn event(&mut self, window: &Window, event: &WindowEvent) -> bool {
        self.state.on_window_event(window, event).consumed
    }

    /// is egui using the pointer, then the game shouldn't see it
    pub fn wants_pointer(&self) -> bool {
        self.ctx.egui_wants_pointer_input()
    }

    /// local: a controller's press, the first one just putting the focus on something
    pub fn pad_key(&mut self, key: egui::Key) {
        crate::look::set_pad_used(&self.ctx, true);
        let events = pad_events(&self.ctx, key);
        self.pad_picks |= pad_picks(&self.ctx, &events);
        self.pad.extend(events);
    }

    /// runs the interface for a frame and returns what to draw
    pub fn frame(&mut self, window: &Window, mut ui: impl FnMut(&mut egui::Ui)) -> Overlay {
        let mut input = self.state.take_egui_input(window);
        feed_pad(&self.ctx, &mut input, std::mem::take(&mut self.pad));
        let mut output = self.ctx.run_ui(input, |root| {
            ui(root);
            crate::look::pad_focus(root.ctx());
        });
        if std::mem::take(&mut self.pad_picks) {
            pad_picked(&self.ctx);
        }
        self.state.handle_platform_output(window, output.platform_output);
        let pixels_per_point = output.pixels_per_point;
        let size = window.inner_size();

        let textures = std::mem::take(&mut output.textures_delta.set)
            .into_iter()
            .flat_map(|(id, deltas)| {
                deltas.into_iter().map(move |delta| {
                    let egui::ImageData::Color(image) = &delta.image;
                    OverlayTexture {
                        id: texture(id),
                        offset: delta.pos.map(|[x, y]| [x as u32, y as u32]),
                        size: [image.width() as u32, image.height() as u32],
                        pixels: image.pixels.iter().flat_map(|color| color.to_array()).collect(),
                        linear: delta.options.magnification == egui::TextureFilter::Linear,
                    }
                })
            })
            .collect();
        let meshes = self
            .ctx
            .tessellate(output.shapes, pixels_per_point)
            .into_iter()
            .filter_map(|clipped| {
                let Primitive::Mesh(mesh) = clipped.primitive else { return None };
                let rect = clipped.clip_rect;
                let pixel = |value: f32, most: u32| ((value * pixels_per_point).round().max(0.0) as u32).min(most);
                Some(OverlayMesh {
                    texture: texture(mesh.texture_id),
                    clip: [
                        pixel(rect.min.x, size.width),
                        pixel(rect.min.y, size.height),
                        pixel(rect.max.x, size.width),
                        pixel(rect.max.y, size.height),
                    ],
                    vertices: mesh
                        .vertices
                        .iter()
                        .map(|vertex| OverlayVertex {
                            position: [vertex.pos.x * pixels_per_point, vertex.pos.y * pixels_per_point],
                            uv: [vertex.uv.x, vertex.uv.y],
                            color: vertex.color.to_array(),
                        })
                        .collect(),
                    indices: mesh.indices,
                })
            })
            .collect();
        let free = std::mem::take(&mut output.textures_delta.free).into_iter().map(texture).collect();
        Overlay { textures, meshes, free }
    }
}

/// local: what a controller's press does: the focus walks the rows of widgets in the order they were made, up and
/// down between rows and left and right along one; the keys left for egui (A, and the arrows on a value) come back
pub(crate) fn pad_events(ctx: &egui::Context, key: egui::Key) -> Vec<egui::Event> {
    use egui::Key;
    let press = |key| [true, false].map(|pressed| egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: egui::Modifiers::NONE }).to_vec();
    let widgets = focusable(ctx);
    let focused = ctx.memory(|memory| memory.focused()).and_then(|id| widgets.iter().position(|widget| widget.id == id));
    let last = egui::Id::new("pad last");
    let Some(at) = focused else {
        // nothing focused yet, or what was is gone: back to where the pad last was, or the first one
        let before = ctx.data(|data| data.get_temp::<egui::Id>(last));
        let widget = widgets.iter().find(|widget| Some(widget.id) == before).or_else(|| widgets.first());
        if let Some(widget) = widget {
            focus(ctx, widget.id);
        }
        return Vec::new();
    };
    let current = widgets[at];
    let mut rows: Vec<Vec<egui::WidgetRect>> = Vec::new();
    for &widget in &widgets {
        match rows.last_mut() {
            Some(row) if (row[0].rect.center().y - widget.rect.center().y).abs() < 14.0 => row.push(widget),
            _ => rows.push(vec![widget]),
        }
    }
    let row = rows.iter().position(|row| row.iter().any(|widget| widget.id == current.id)).unwrap_or(0);
    let x = current.rect.center().x;
    let to = match key {
        Key::ArrowUp | Key::ArrowDown => {
            let step = if key == Key::ArrowDown { 1 } else { rows.len() - 1 };
            let near = |widget: &&egui::WidgetRect| (widget.rect.center().x - x).abs();
            rows[(row + step) % rows.len()].iter().min_by(|a, b| near(a).total_cmp(&near(b))).map(|widget| widget.id)
        }
        // a slider or a number takes them to change its value
        Key::ArrowLeft | Key::ArrowRight if current.sense.senses_drag() => return press(key),
        Key::ArrowLeft | Key::ArrowRight => {
            let mut along = rows[row].clone();
            along.sort_by(|a, b| a.rect.center().x.total_cmp(&b.rect.center().x));
            let at = along.iter().position(|widget| widget.id == current.id).unwrap_or(0);
            let next = if key == Key::ArrowRight { at + 1 } else { at.wrapping_sub(1) };
            along.get(next).map(|widget| widget.id)
        }
        _ => return press(key),
    };
    if let Some(id) = to {
        focus(ctx, id);
    }
    Vec::new()
}

/// local: A on an entry of an open list: the list is to close after the frame that takes the press
pub(crate) fn pad_picks(ctx: &egui::Context, events: &[egui::Event]) -> bool {
    events.iter().any(|event| matches!(event, egui::Event::Key { key: egui::Key::Enter, pressed: true, .. })) && egui::Popup::is_any_open(ctx)
}

/// local: closes it, the focus back on what opened it
pub(crate) fn pad_picked(ctx: &egui::Context) {
    egui::Popup::close_all(ctx);
    if let Some(id) = ctx.data(|data| data.get_temp::<egui::Id>(egui::Id::new("pad last"))) {
        focus(ctx, id);
    }
}

fn focus(ctx: &egui::Context, id: egui::Id) {
    // inside an open list, what opened it stays the place to go back to
    if !egui::Popup::is_any_open(ctx) {
        ctx.data_mut(|data| data.insert_temp(egui::Id::new("pad last"), id));
    }
    ctx.memory_mut(|memory| memory.request_focus(id));
}

/// local: the widgets of the last frame a controller can be on, in the order they were made: an open list's alone,
/// else the frontmost window's
fn focusable(ctx: &egui::Context) -> Vec<egui::WidgetRect> {
    let order: Vec<egui::LayerId> = ctx.memory(|memory| memory.layer_ids().collect());
    ctx.viewport(|viewport| {
        let widgets = &viewport.prev_pass.widgets;
        let of = |layer: egui::LayerId| -> Vec<egui::WidgetRect> {
            widgets.get_layer(layer).filter(|widget| widget.enabled && widget.sense.is_focusable()).copied().collect()
        };
        // back to front
        order.iter().rev().map(|&layer| of(layer)).find(|found| !found.is_empty()).unwrap_or_default()
    })
}

/// local: adds them to a frame's input, the focus showing while the controller is what's used, not the pointer
pub(crate) fn feed_pad(ctx: &egui::Context, input: &mut egui::RawInput, pad: Vec<egui::Event>) {
    let pointer = input.events.iter().any(|event| matches!(event, egui::Event::PointerMoved(_) | egui::Event::PointerButton { .. }));
    if !pad.is_empty() {
        crate::look::set_pad_used(ctx, true);
    } else if pointer {
        crate::look::set_pad_used(ctx, false);
    }
    input.events.extend(pad);
}

/// egui's two kinds of texture in one space of ids
fn texture(id: TextureId) -> u64 {
    match id {
        TextureId::Managed(n) => n * 2,
        TextureId::User(n) => n * 2 + 1,
    }
}

/// egui's own fonts, then extra ones to fall back on for what they lack
/// game names come in Japanese, Korean and Chinese, egui's fonts have none of those chars and drew them as boxes (tofu)
/// local: the menus' fonts for a test that runs them
#[cfg(test)]
pub(crate) fn test_fonts() -> egui::FontDefinitions {
    fonts(Vec::new())
}

fn fonts(extra: Vec<Vec<u8>>) -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::default();
    // local: Segoe UI for the text and its semibold for headings and buttons (look.rs), where Windows has them
    let folder = std::path::PathBuf::from(std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into())).join("Fonts");
    let proportional = fonts.families.get(&egui::FontFamily::Proportional).cloned().unwrap_or_default();
    let mut bold = proportional.clone();
    if cfg!(windows) {
        if let Ok(data) = std::fs::read(folder.join("segoeui.ttf")) {
            fonts.font_data.insert("segoe".into(), std::sync::Arc::new(egui::FontData::from_owned(data)));
            fonts.families.entry(egui::FontFamily::Proportional).or_default().insert(0, "segoe".into());
            bold.insert(0, "segoe".into());
        }
        if let Ok(data) = std::fs::read(folder.join("seguisb.ttf")) {
            fonts.font_data.insert("segoe semibold".into(), std::sync::Arc::new(egui::FontData::from_owned(data)));
            bold.insert(0, "segoe semibold".into());
        }
    }
    fonts.families.insert(crate::look::bold(), bold);
    for (i, font) in extra.into_iter().enumerate() {
        let name = format!("system {i}");
        fonts.font_data.insert(name.clone(), std::sync::Arc::new(egui::FontData::from_owned(font)));
        for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace, crate::look::bold()] {
            fonts.families.entry(family).or_default().push(name.clone());
        }
    }
    fonts
}

/// the system's fonts for Japanese, Korean and Chinese, the first one there of each kind that has the kind's chars
fn system_fonts() -> Vec<Vec<u8>> {
    font_candidates()
        .into_iter()
        .filter_map(|(character, paths)| first_drawing(character, paths.iter().filter_map(|path| std::fs::read(path).ok())))
        .collect()
}

/// the first of fonts w/ a glyph for character, fontconfig names a font even when the system has none for the language asked for
fn first_drawing(character: char, fonts: impl IntoIterator<Item = Vec<u8>>) -> Option<Vec<u8>> {
    use ab_glyph::Font;
    fonts.into_iter().find(|font| ab_glyph::FontRef::try_from_slice_and_index(font, 0).is_ok_and(|font| font.glyph_id(character).0 != 0))
}

/// where Windows keeps fonts for Japanese, Korean and Chinese, each kind a char of its own and the fonts to try in turn
#[cfg(windows)]
fn font_candidates() -> Vec<(char, Vec<std::path::PathBuf>)> {
    let folder = std::path::PathBuf::from(std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into())).join("Fonts");
    let kinds: [(char, &[&str]); 3] = [('あ', &["YuGothM.ttc", "meiryo.ttc", "msgothic.ttc"]), ('한', &["malgun.ttf"]), ('汉', &["msyh.ttc", "simsun.ttc"])];
    kinds.iter().map(|(character, names)| (*character, names.iter().map(|name| folder.join(name)).collect())).collect()
}

/// where macOS keeps fonts for Japanese, Korean and Chinese
#[cfg(target_os = "macos")]
fn font_candidates() -> Vec<(char, Vec<std::path::PathBuf>)> {
    let kinds: [(char, &[&str]); 3] = [
        ('あ', &["/System/Library/Fonts/ヒラギノ角ゴシック W3.ttc", "/System/Library/Fonts/Hiragino Sans GB.ttc"]),
        ('한', &["/System/Library/Fonts/AppleSDGothicNeo.ttc"]),
        ('汉', &["/System/Library/Fonts/PingFang.ttc"]),
    ];
    kinds.iter().map(|(character, paths)| (*character, paths.iter().map(std::path::PathBuf::from).collect())).collect()
}

/// where Linux distros put Noto's collection, which has Japanese, Korean and Chinese all in one,
/// or else the font fontconfig picks for Japanese
#[cfg(all(unix, not(target_os = "macos")))]
fn font_candidates() -> Vec<(char, Vec<std::path::PathBuf>)> {
    let mut paths: Vec<std::path::PathBuf> = [
        "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/google-noto-cjk/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc",
    ]
    .iter()
    .map(std::path::PathBuf::from)
    .collect();
    if !paths.iter().any(|path| path.exists()) {
        let matched = std::process::Command::new("fc-match").args(["--format=%{file}", ":lang=ja"]).output();
        if let Some(output) = matched.ok().filter(|output| output.status.success()) {
            paths.push(String::from_utf8_lossy(&output.stdout).into_owned().into());
        }
    }
    vec![('あ', paths)]
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::epaint::text::{Fonts, TextOptions};

    /// Japanese names have every char to draw w/ the system's fonts, where the system has them, and none w/ egui's alone
    /// only their Japanese chars get asked about,
    /// epaint says no for any char the font w/ its replacement glyph has, Hack's letters for monospace among them
    #[test]
    fn japanese_names_are_drawn_with_the_system_fonts() {
        let name = "イナズマイレブン・クロノストーン";
        let mut plain = Fonts::new(TextOptions::default(), fonts(Vec::new()));
        assert!(!plain.has_glyphs(&egui::FontId::proportional(14.0), name), "egui's own fonts have no Japanese");
        let found = system_fonts();
        if first_drawing('あ', found.clone()).is_none() {
            eprintln!("no font for Japanese on this system");
            return;
        }
        let mut with = Fonts::new(TextOptions::default(), fonts(found));
        for font in [egui::FontId::proportional(14.0), egui::FontId::monospace(14.0)] {
            assert!(with.has_glyphs(&font, name), "{font:?}");
        }
    }

    /// a font w/o the chars asked for gets passed over, like the one fontconfig names on a system w/ no font for Japanese
    #[test]
    fn fonts_without_japanese_are_passed_over() {
        let latin = egui::FontDefinitions::default().font_data["Ubuntu-Light"].font.to_vec();
        assert_eq!(first_drawing('あ', [latin.clone()]), None);
        assert_eq!(first_drawing('A', [latin.clone()]), Some(latin));
    }
}
