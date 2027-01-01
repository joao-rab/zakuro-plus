//! the library, the menu over a game and the settings, drawn w/ egui

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};

use egui::{Align, Color32, Layout, RichText, Vec2};
use winit::keyboard::KeyCode;
use zakuro_core::services::keyboard::Request;

use crate::library::{Game, Library, ICON_SIZE};
use crate::i18n::{tr, trf};
use crate::look;
use crate::recompile::{Job, Stage, Wanted};
use crate::gamepad::button_name;
use crate::settings::{
    game_key, CameraSource, Filter, GameSettings, Keys, Language, MicrophoneSource, Orientation, PadButtons, Renderer, Screens, Settings, Stereo3d, TopShape, TouchCorner,
};

/// what the user asked for
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Play(PathBuf),
    /// recompile these games of the library, one after another
    Recompile(Vec<Wanted>),
    /// download a compiler, then recompile these games of the library w/ it
    DownloadCompiler(Vec<Wanted>),
    /// show the mods folder of the game w/ this program id
    Mods(u64),
    /// stop recompiling the game w/ this id, or waiting to
    CancelRecompile(u64),
    /// leave only the game recompiling now, none of those waiting
    CancelWaiting,
    ChooseFolder,
    ChooseBackground,
    /// pick the picture the cameras see
    ChooseCameraPicture,
    /// save the game's state to the chosen slot, or load it from there
    SaveState,
    LoadState,
    /// open a room and join it, join someone else's, or leave the one joined
    HostRoom,
    JoinRoom,
    LeaveRoom,
    /// take part in the Download Play offer at this place in the list, or leave the one taken part in
    DlpJoin(usize),
    DlpLeave,
    Rescan,
    Resume,
    Reset,
    Library,
    Fullscreen,
    /// copy what a report on the game needs
    CopyReport,
    Quit,
    /// the settings changed, to save and apply
    Settings,
    /// close the game's keyboard w/ this text and the button pressed
    Keyboard(String, usize),
    /// turn the running game's cheat at this index on or off
    Cheat(usize, bool),
    /// add a cheat, its name and its code, to the running game
    AddCheat(String, String),
    /// read the running game's cheats from their file again
    ReloadCheats,
    /// show the cheats folder (no judgment)
    CheatsFolder,
    /// local: show the running game's texture pack folder, and the folder dumped textures go to
    TexturesFolder,
    DumpFolder,
}

pub struct CheatView {
    pub index: usize,
    pub name: String,
    pub enabled: bool,
    pub notes: String,
    pub builtin: bool,
}

#[derive(Default)]
pub struct Menus {
    pub active_game: Option<(u64, Option<&'static zakuro_core::game_profile::Profile>)>,
    /// the menu over a running game
    pub menu_open: bool,
    /// the cheats window, and the cheat being written in it
    pub cheats_open: bool,
    cheat_name: String,
    cheat_code: String,
    pub settings_open: bool,
    /// the game whose own settings are open, its id and its name
    pub game_settings: Option<(u64, String)>,
    /// the binding waiting for a key, by its place in Keys::all_mut
    pub rebinding: Option<usize>,
    /// the controller binding waiting for a button, by its place in PadButtons::all_mut
    pub rebinding_pad: Option<usize>,
    /// local: the shortcut waiting for a key (false) or a controller combination (true), by its place in ShortcutAction::ALL
    pub rebinding_shortcut: Option<(usize, bool)>,
    /// local: the shortcuts, for the pause menu's list
    pub shortcuts: crate::settings::Shortcuts,
    /// something to tell the user, till they close it
    pub message: Option<String>,
    /// something to tell the user for a moment, over the game, and since when
    pub toast: Option<(String, std::time::Instant)>,
    /// the slot states get saved to and loaded from, 1 to 9
    pub slot: u8,
    /// the multiplayer window, and the password typed in it
    pub multiplayer_open: bool,
    pub room_password: String,
    /// the icons of the games offered for Download Play
    dlp_icons: HashMap<u64, egui::TextureHandle>,
    /// a report on the game, to copy from the message it goes w/, and from no other
    pub report: Option<(String, String)>,
    /// what's being typed into the game's keyboard, and what it asked for
    typing: Option<(Request, String)>,
    /// the library's games to recompile once the player agrees to download a compiler for them
    pub compiler_offer: Option<Vec<Wanted>>,
    icons: HashMap<PathBuf, egui::TextureHandle>,
    background: Background,
    /// local: the settings' tab, the running game's name for their header, and the window size being typed in
    pub tab: usize,
    /// local: the console buttons the keyboard and the controllers hold now, for the Controls tab's test line
    pub input_now: String,
    pub game_name: String,
    custom: (u32, u32),
    custom_size: bool,
}

/// local: how many tabs the settings have, L and R go round them
pub const SETTINGS_TABS: usize = 7;

/// the room the player is in, as the multiplayer window shows it
pub struct RoomView {
    pub name: String,
    /// each member's nickname and the game they play
    pub members: Vec<(String, String)>,
    /// the port of the room this program holds open, when it's its own
    pub port: Option<u16>,
    /// Download Play, while no game runs
    pub download_play: Option<DlpView>,
}

/// the Download Play offers in the room, and where the guest is
pub struct DlpView {
    pub offers: Vec<OfferView>,
    /// what the guest is doing, and how far along, while it takes part
    pub doing: Option<(String, Option<f32>)>,
}

pub struct OfferView {
    pub child: u64,
    pub title: String,
    pub host: String,
    /// RGBA, ICON_SIZE square
    pub icon: Option<Vec<u8>>,
    pub guests: u8,
    pub most: u8,
    /// why the player can't take part, when they can't
    pub blocked: Option<String>,
}

/// the picture behind the library, decoded away from the UI
#[derive(Default)]
struct Background {
    /// the file shown or being read
    path: Option<PathBuf>,
    texture: Option<egui::TextureHandle>,
    loading: Option<Receiver<Result<egui::ColorImage, String>>>,
}

/// the longest side a background gets kept at, bigger ones get scaled down
const BACKGROUND_SIDE: u32 = 2560;

impl Background {
    /// the texture for path, starting to read it when it changed, none till it's ready or when there's no picture
    fn get(&mut self, ctx: &egui::Context, path: Option<&Path>) -> Result<Option<&egui::TextureHandle>, String> {
        if self.path.as_deref() != path {
            self.path = path.map(Path::to_owned);
            self.texture = None;
            self.loading = path.map(|path| {
                let (send, receive) = channel();
                let path = path.to_owned();
                std::thread::spawn(move || {
                    let _ = send.send(decode(&path));
                });
                receive
            });
        }
        if let Some(receive) = &self.loading {
            match receive.try_recv() {
                Ok(image) => {
                    self.loading = None;
                    self.texture = Some(ctx.load_texture("library background", image?, egui::TextureOptions::LINEAR));
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => ctx.request_repaint(),
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.loading = None,
            }
        }
        Ok(self.texture.as_ref())
    }
}

fn decode(path: &Path) -> Result<egui::ColorImage, String> {
    let image = image::open(path).map_err(|error| format!("could not open {}, {error}", path.display()))?;
    let image = if image.width().max(image.height()) > BACKGROUND_SIDE {
        image.resize(BACKGROUND_SIDE, BACKGROUND_SIDE, image::imageops::FilterType::Triangle)
    } else {
        image
    };
    let rgba = image.to_rgba8();
    Ok(egui::ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], rgba.as_raw()))
}

/// the part of a picture that fills an area w/o stretching it, cutting off what sticks out on either side
fn cover(area: Vec2, picture: [usize; 2]) -> egui::Rect {
    let (width, height) = (picture[0].max(1) as f32, picture[1].max(1) as f32);
    let area_ratio = area.x / area.y.max(1.0);
    let picture_ratio = width / height;
    if area_ratio > picture_ratio {
        // wider area, the picture's top and bottom are cut
        let shown = picture_ratio / area_ratio;
        egui::Rect::from_min_max(egui::pos2(0.0, (1.0 - shown) / 2.0), egui::pos2(1.0, (1.0 + shown) / 2.0))
    } else {
        let shown = area_ratio / picture_ratio;
        egui::Rect::from_min_max(egui::pos2((1.0 - shown) / 2.0, 0.0), egui::pos2((1.0 + shown) / 2.0, 1.0))
    }
}

impl Menus {
    /// is something open that stops the game while it is
    pub fn over_game(&self) -> bool {
        self.menu_open || self.settings_open || self.game_settings.is_some()
    }

    /// local: is something up for a controller to drive
    pub fn takes_pad(&self) -> bool {
        self.over_game() || self.cheats_open || self.multiplayer_open || self.message.is_some() || self.compiler_offer.is_some()
    }

    /// local: the controller's B: closes what is on top
    pub fn back(&mut self) {
        if self.message.take().is_some() || self.compiler_offer.take().is_some() {
            return;
        }
        if self.settings_open || self.cheats_open || self.multiplayer_open || self.game_settings.is_some() {
            self.settings_open = false;
            self.cheats_open = false;
            self.multiplayer_open = false;
            self.game_settings = None;
            self.rebinding = None;
            self.rebinding_pad = None;
            self.rebinding_shortcut = None;
        } else {
            self.menu_open = false;
        }
    }

    /// the library, filling the window, waiting are the games waiting for their turn to recompile
    pub fn library(&mut self, ui: &mut egui::Ui, library: &Library, settings: &Settings, jobs: &[Job], waiting: &[Wanted]) -> Vec<Action> {
        let mut actions = Vec::new();
        if library.changed {
            self.icons.clear();
        }
        egui::Panel::top("library bar").show(ui, |ui| {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.heading("Zakuro");
                ui.separator();
                match &settings.games {
                    Some(folder) => ui.label(folder.display().to_string()),
                    None => ui.label(RichText::new("no games folder yet").weak()),
                };
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("Settings").clicked() {
                        self.settings_open = true;
                    }
                    if ui.button("Multiplayer").clicked() {
                        self.multiplayer_open = true;
                    }
                    if ui.add_enabled(settings.games.is_some(), egui::Button::new("Refresh")).clicked() {
                        actions.push(Action::Rescan);
                    }
                    if ui.button("Choose folder…").clicked() {
                        actions.push(Action::ChooseFolder);
                    }
                    let outdated = idle(library.games.iter().filter(|game| game.outdated).map(Game::wanted), jobs, waiting);
                    if !outdated.is_empty() {
                        let recompile = ui.button(format!("Recompile outdated ({})", outdated.len())).on_hover_text(
                            "These games were recompiled by an older version of Zakuro. Recompiling them again gives them its improvements. They go one at a time, around ten minutes each, and games can be played meanwhile.",
                        );
                        if recompile.clicked() {
                            actions.push(Action::Recompile(outdated));
                        }
                    }
                    if !waiting.is_empty() && ui.button(format!("Cancel the {} waiting", waiting.len())).on_hover_text("The game recompiling now carries on.").clicked() {
                        actions.push(Action::CancelWaiting);
                    }
                });
            });
            ui.add_space(6.0);
        });
        let background = match self.background.get(ui.ctx(), settings.background.as_deref()) {
            Ok(texture) => texture.map(|texture| (texture.id(), texture.size())),
            Err(error) => {
                self.message = Some(error);
                None
            }
        };
        egui::CentralPanel::default().show(ui, |ui| {
            if let Some((texture, size)) = background {
                let area = ui.clip_rect();
                let alpha = (settings.background_opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
                ui.painter().image(texture, area, cover(area.size(), size), Color32::from_white_alpha(alpha));
            }
            if settings.games.is_none() {
                ui.vertical_centered(|ui| {
                    ui.add_space(ui.available_height() / 3.0);
                    ui.label("Pick the folder your games are in to see them here.");
                    if ui.button("Choose folder…").clicked() {
                        actions.push(Action::ChooseFolder);
                    }
                });
                return;
            }
            if library.is_scanning() {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Looking for games…");
                });
                return;
            }
            if library.games.is_empty() {
                ui.label("No .3ds, .cci, .cxi or .cia files in that folder.");
                return;
            }
            egui::ScrollArea::vertical().show(ui, |ui| {
                for game in &library.games {
                    let job = jobs.iter().find(|job| job.program_id == game.program_id);
                    // over a picture, each game gets a backing to keep it readable
                    let mut frame = egui::Frame::group(ui.style());
                    if background.is_some() {
                        frame = frame.fill(ui.visuals().panel_fill.gamma_multiply(0.85));
                    }
                    frame.show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            let icon = game.icon.as_ref().map(|pixels| {
                                self.icons.entry(game.path.clone()).or_insert_with(|| {
                                    let image = egui::ColorImage::from_rgba_unmultiplied([ICON_SIZE, ICON_SIZE], pixels);
                                    ui.ctx().load_texture(game.path.display().to_string(), image, egui::TextureOptions::LINEAR)
                                })
                            });
                            match icon {
                                Some(texture) => {
                                    ui.add(egui::Image::new(&*texture).fit_to_exact_size(Vec2::splat(ICON_SIZE as f32)));
                                }
                                None => {
                                    ui.allocate_space(Vec2::splat(ICON_SIZE as f32));
                                }
                            }
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&game.name).strong().size(16.0));
                                if !game.publisher.is_empty() {
                                    ui.label(&game.publisher);
                                }
                                if let Some(problem) = &game.problem {
                                    ui.label(RichText::new(problem).color(Color32::from_rgb(230, 160, 80)));
                                    return;
                                }
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(format!("{:016X}", game.program_id)).weak().monospace());
                                    if game.outdated {
                                        ui.label(RichText::new("recompiled by an older version").color(Color32::from_rgb(220, 180, 100)));
                                    } else if game.recompiled {
                                        ui.label(RichText::new("recompiled").color(Color32::from_rgb(110, 200, 120)));
                                    }
                                    if game.modded {
                                        ui.label(RichText::new("mods").color(Color32::from_rgb(120, 170, 230)));
                                    }
                                    if settings.has_own(game.program_id) {
                                        ui.label(RichText::new("own settings").color(Color32::from_rgb(120, 170, 230)));
                                    }
                                    if let Some(update) = &game.update {
                                        let version = zakuro_fs::version_name(update.version);
                                        ui.label(RichText::new(format!("update {version}")).color(Color32::from_rgb(220, 180, 100)));
                                    }
                                    if !game.dlc.is_empty() {
                                        ui.label(RichText::new("DLC").color(Color32::from_rgb(220, 180, 100)));
                                    }
                                });
                            });
                            if game.problem.is_some() {
                                return;
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.button(RichText::new("▶ Play").size(15.0)).clicked() {
                                    actions.push(Action::Play(game.path.clone()));
                                }
                                match job {
                                    Some(job) if !job.stage().finished() => {
                                        if ui.button("Cancel").clicked() {
                                            actions.push(Action::CancelRecompile(job.program_id));
                                        }
                                        progress(ui, job);
                                    }
                                    _ if waiting.iter().any(|wanted| wanted.program_id == game.program_id) => {
                                        if ui.button("Cancel").clicked() {
                                            actions.push(Action::CancelRecompile(game.program_id));
                                        }
                                        ui.label(RichText::new("waiting to recompile").weak());
                                    }
                                    _ => {
                                        let label = if game.recompiled { "Recompile again" } else { "Recompile" };
                                        if ui.button(label).on_hover_text("Turn the game's code into native code with 3dsrecomp, which makes it run faster. It takes around ten minutes and needs a C compiler, gcc or clang, or Zig, which Zakuro offers to download when the computer has neither.").clicked() {
                                            actions.push(Action::Recompile(vec![game.wanted()]));
                                        }
                                        if let Some(Stage::Failed(error)) = job.map(Job::stage) {
                                            ui.label(RichText::new(format!("failed, {error}")).color(Color32::LIGHT_RED));
                                        }
                                    }
                                }
                                if ui.button("Mods").on_hover_text("Open the game's mods folder. Files put in its romfs folder replace the game's, the way Luma3DS and Citra take mods, and a texture pack made for Citra or Azahar goes in its textures folder.").clicked() {
                                    actions.push(Action::Mods(game.program_id));
                                }
                                if ui.button("Settings").on_hover_text("What this game has of its own, over the general settings.").clicked() {
                                    self.game_settings = Some((game.program_id, game.name.clone()));
                                }
                            });
                        });
                    });
                }
            });
        });
        actions
    }

    /// what goes over a running game, the menu when it's open and the frame rate when asked for
    #[allow(clippy::too_many_arguments)]
    pub fn game(
        &mut self,
        ui: &mut egui::Ui,
        name: &str,
        program_id: Option<u64>,
        fps: Option<f32>,
        recompiled: bool,
        fast: Option<u64>,
        jobs: &[Job],
        waiting: usize,
        saved: Option<&str>,
    ) -> Vec<Action> {
        let mut actions = Vec::new();
        let ctx = ui.ctx().clone();
        if let Some((text, since)) = &self.toast {
            if since.elapsed() < std::time::Duration::from_millis(2500) {
                egui::Area::new(egui::Id::new("toast"))
                    .anchor(egui::Align2::CENTER_TOP, Vec2::new(0.0, 8.0))
                    .interactable(false)
                    .show(&ctx, |ui| {
                        egui::Frame::popup(ui.style()).show(ui, |ui| {
                            // local: one line, the area doesn't narrow it to the label's first word
                            ui.add(egui::Label::new(text.as_str()).wrap_mode(egui::TextWrapMode::Extend));
                        });
                    });
                ctx.request_repaint();
            } else {
                self.toast = None;
            }
        }
        if let Some(percent) = fast {
            egui::Area::new(egui::Id::new("fast forward"))
                .anchor(egui::Align2::RIGHT_TOP, Vec2::new(-8.0, 8.0))
                .interactable(false)
                .show(&ctx, |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        ui.add(egui::Label::new(RichText::new(format!("» {} · {percent}%", tr("Fast forward"))).monospace()).wrap_mode(egui::TextWrapMode::Extend));
                    });
                });
        }
        if let Some(fps) = fps {
            // clicks go thru to the screen under it
            egui::Area::new(egui::Id::new("fps")).fixed_pos(egui::pos2(8.0, 8.0)).interactable(false).show(&ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    // local: on one line, the area is narrow and would wrap it
                    ui.add(egui::Label::new(RichText::new(format!("{fps:.0} fps")).monospace()).wrap_mode(egui::TextWrapMode::Extend));
                });
            });
        }
        if !self.menu_open {
            return actions;
        }
        self.game_name = name.to_owned();
        // the game dimmed behind the menu, and the menu itself out of the way while settings or cheats are open over it
        if self.settings_open {
            ctx.layer_painter(egui::LayerId::new(egui::Order::Background, egui::Id::new("dim")))
                .rect_filled(ctx.content_rect(), 0.0, Color32::from_black_alpha(150));
            return actions;
        }
        ctx.layer_painter(egui::LayerId::new(egui::Order::Background, egui::Id::new("dim")))
            .rect_filled(ctx.content_rect(), 0.0, Color32::from_black_alpha(150));
        let screen = ctx.content_rect();
        let two = screen.width() >= 680.0;
        let width = if two { 640.0 } else { (screen.width() - 32.0).clamp(240.0, 380.0) };
        egui::Window::new("Paused")
            .id(egui::Id::new("pause menu"))
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .fixed_size([width, 0.0])
            .show(&ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.label(RichText::new(name).heading());
                        let (text, color) = if recompiled { ("Recompiled code", look::ACCENT) } else { ("Interpreter", look::WARN) };
                        ui.label(RichText::new(text).small().color(color));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new(tr("PAUSED")).small().color(look::WEAK));
                    });
                });
                ui.add_space(6.0);
                let buttons = |ui: &mut egui::Ui, actions: &mut Vec<Action>, menus: &mut Menus| {
                    if look::wide(ui, "Continue", look::Kind::Primary) {
                        actions.push(Action::Resume);
                    }
                    if look::wide(ui, "Settings", look::Kind::Plain) {
                        menus.settings_open = true;
                    }
                    if look::wide(ui, if menus.cheats_open { "Close cheats" } else { "Cheats" }, look::Kind::Plain) {
                        menus.cheats_open = !menus.cheats_open;
                    }
                    // the save states: the slot, when it was saved to, then save and load
                    egui::Frame::new().fill(look::CARD).stroke(egui::Stroke::new(1.0, look::EDGE)).corner_radius(10).inner_margin(10).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(tr("Save state")).font(egui::FontId::new(15.0, look::bold())));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let names: Vec<String> = (1..=9).map(|n| trf("Slot {n}", &[("n", &n.to_string())])).collect();
                                let slots: Vec<(u8, &str)> = names.iter().enumerate().map(|(i, name)| (i as u8 + 1, name.as_str())).collect();
                                look::pick(ui, &mut menus.slot, &slots);
                            });
                        });
                        ui.label(RichText::new(saved.map_or(tr("empty").to_owned(), |when| when.to_owned())).small().color(look::WEAK));
                        ui.columns(2, |columns| {
                            if columns[0].add_sized([columns[0].available_width(), 32.0], egui::Button::new(tr("Save"))).clicked() {
                                actions.push(Action::SaveState);
                            }
                            if columns[1].add_enabled(saved.is_some(), egui::Button::new(tr("Load")).min_size(Vec2::new(columns[1].available_width(), 32.0))).clicked() {
                                actions.push(Action::LoadState);
                            }
                        });
                    });
                    if look::wide(ui, "Reset", look::Kind::Plain) {
                        actions.push(Action::Reset);
                    }
                    if look::wide(ui, "Fullscreen", look::Kind::Plain) {
                        actions.push(Action::Fullscreen);
                    }
                    if let Some(id) = program_id.filter(|_| look::wide(ui, "Settings for this game", look::Kind::Plain)) {
                        menus.game_settings = Some((id, name.to_owned()));
                    }
                    if look::wide(ui, "Multiplayer", look::Kind::Plain) {
                        menus.multiplayer_open = true;
                    }
                    if look::wide(ui, "Show the camera a picture", look::Kind::Plain) {
                        actions.push(Action::ChooseCameraPicture);
                    }
                    if !zakuro_core::game_layout() && look::wide(ui, "Back to the library", look::Kind::Plain) {
                        actions.push(Action::Library);
                    }
                    if look::wide(ui, "Quit", look::Kind::Danger) {
                        actions.push(Action::Quit);
                    }
                };
                let shortcuts = self.shortcuts.clone();
                let keys = |ui: &mut egui::Ui, actions: &mut Vec<Action>| {
                    look::section(ui, "Shortcuts");
                    // local: as Settings > Shortcuts has them, the key and the controller's combination
                    for action in crate::settings::ShortcutAction::ALL {
                        let shortcut = shortcuts.get(action);
                        let mut names: Vec<String> = shortcut.key.map(key_name).into_iter().collect();
                        if action == crate::settings::ShortcutAction::Menu {
                            names.push("Esc".to_owned());
                        }
                        if !shortcut.pad.is_empty() {
                            names.push(crate::gamepad::combo_name(&shortcut.pad));
                        }
                        if !names.is_empty() {
                            look::shortcut(ui, &names.join(" / "), action.name());
                        }
                    }
                    look::shortcut(ui, tr("Right drag"), "Tilt the console");
                    ui.add_space(4.0);
                    if ui.add(egui::Button::new(RichText::new(tr("Copy info for a report")).small().color(look::WEAK)).frame(false)).clicked() {
                        actions.push(Action::CopyReport);
                    }
                };
                if two {
                    ui.horizontal_top(|ui| {
                        ui.allocate_ui(Vec2::new(300.0, 0.0), |ui| ui.vertical(|ui| buttons(ui, &mut actions, self)));
                        ui.add_space(14.0);
                        ui.vertical(|ui| keys(ui, &mut actions));
                    });
                } else {
                    buttons(ui, &mut actions, self);
                    ui.collapsing(tr("Shortcuts"), |ui| keys(ui, &mut actions));
                }
                for job in jobs.iter().filter(|job| !job.stage().finished()) {
                    ui.separator();
                    ui.label(&job.name);
                    progress(ui, job);
                }
                if waiting > 0 {
                    ui.label(RichText::new(format!("{waiting} more waiting to recompile")).weak());
                }
            });
        actions
    }

    /// the cheats window over a game, when open, its cheats by name, if each is on, and their notes
    pub fn cheats(&mut self, ctx: &egui::Context, cheats: &[CheatView]) -> Vec<Action> {
        let mut actions = Vec::new();
        let mut open = self.cheats_open;
        let screen = ctx.content_rect();
        egui::Window::new(tr("Cheats"))
            .id(egui::Id::new("cheats"))
            .open(&mut open)
            .default_width(380.0)
            .default_pos(egui::pos2((screen.right() - 400.0).max(8.0), screen.top() + 24.0))
            .show(ctx, |ui| {
            let mut checkbox = |ui: &mut egui::Ui, index: usize, name: &str, enabled: bool, notes: &str| {
                let mut on = enabled;
                let mut response = ui.checkbox(&mut on, name);
                if !notes.is_empty() {
                    response = response.on_hover_text(notes);
                }
                if response.changed() {
                    actions.push(Action::Cheat(index, on));
                }
            };
            // Zakuro's own, tested on this build of the game
            if cheats.iter().any(|cheat| cheat.builtin) {
                ui.label(RichText::new(tr("Enhancements")).strong());
                for cheat in cheats.iter().filter(|cheat| cheat.builtin) {
                    checkbox(ui, cheat.index, &cheat.name, cheat.enabled, "");
                    // what it does to the game and who made it, in sight b4 it gets turned on
                    ui.indent(cheat.index, |ui| ui.label(RichText::new(&cheat.notes).weak().small()));
                }
                ui.separator();
            }
            if !cheats.iter().any(|cheat| !cheat.builtin) {
                ui.label(RichText::new(tr("No cheats yet. Add one below, or put the cheat file Citra or Azahar has for this game in the cheats folder.")).weak());
            }
            egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                for cheat in cheats.iter().filter(|cheat| !cheat.builtin) {
                    checkbox(ui, cheat.index, &cheat.name, cheat.enabled, &cheat.notes);
                }
            });
            ui.separator();
            ui.label(tr("Add a cheat"));
            ui.add(egui::TextEdit::singleline(&mut self.cheat_name).hint_text(tr("Name")));
            ui.add(egui::TextEdit::multiline(&mut self.cheat_code).hint_text("00000000 00000000").desired_rows(4).font(egui::TextStyle::Monospace));
            ui.horizontal(|ui| {
                if ui.button(tr("Add")).clicked() && !self.cheat_code.trim().is_empty() {
                    actions.push(Action::AddCheat(std::mem::take(&mut self.cheat_name), std::mem::take(&mut self.cheat_code)));
                }
                if ui.button(tr("Reload")).on_hover_text(tr("Read the cheats again from their file, after changing it.")).clicked() {
                    actions.push(Action::ReloadCheats);
                }
                if ui.button(tr("Open the cheats folder")).clicked() {
                    actions.push(Action::CheatsFolder);
                }
            });
        });
        self.cheats_open = open;
        actions
    }

    /// the multiplayer window, when open, the room the player's in, or joining one and opening one
    pub fn multiplayer(&mut self, ctx: &egui::Context, settings: &mut Settings, room: Option<&RoomView>) -> Vec<Action> {
        let mut actions = Vec::new();
        let before = settings.clone();
        let mut open = self.multiplayer_open;
        egui::Window::new("Multiplayer").open(&mut open).default_width(380.0).show(ctx, |ui| {
            ui.label(
                RichText::new("Local wireless play with others goes through a room, which one of you opens and the others join over the network.")
                    .weak(),
            );
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label("Nickname");
                ui.add(egui::TextEdit::singleline(&mut settings.nickname).char_limit(10).hint_text("Player"))
                    .on_hover_text("The name others see, and the console's own, which games show. It changes with the next game started.");
            });
            ui.separator();
            match room {
                Some(room) => {
                    ui.label(RichText::new(format!("In the room {}", room.name)).strong());
                    if let Some(port) = room.port {
                        ui.label(format!("Open on port {port}. Others join with this computer's address and that port. Over the internet the router has to let that port through."));
                    }
                    ui.add_space(4.0);
                    for (nickname, game) in &room.members {
                        match game.is_empty() {
                            true => ui.label(nickname),
                            false => ui.label(format!("{nickname}, playing {game}")),
                        };
                    }
                    ui.add_space(4.0);
                    let leave = if room.port.is_some() { "Close the room" } else { "Leave the room" };
                    if ui.button(leave).clicked() {
                        actions.push(Action::LeaveRoom);
                    }
                    if let Some(download_play) = &room.download_play {
                        ui.separator();
                        ui.label(RichText::new("Download Play").strong());
                        match &download_play.doing {
                            Some((doing, progress)) => {
                                ui.label(doing);
                                if let Some(progress) = progress {
                                    ui.add(egui::ProgressBar::new(*progress).show_percentage());
                                }
                                if ui.button("Leave").clicked() {
                                    actions.push(Action::DlpLeave);
                                }
                            }
                            None if download_play.offers.is_empty() => {
                                ui.label(RichText::new("No one in the room offers a game to download. A game offers one from its own Download Play menu.").weak());
                            }
                            None => {
                                for (index, offer) in download_play.offers.iter().enumerate() {
                                    ui.horizontal(|ui| {
                                        if let Some(pixels) = &offer.icon {
                                            let texture = self.dlp_icons.entry(offer.child).or_insert_with(|| {
                                                let image = egui::ColorImage::from_rgba_unmultiplied([ICON_SIZE, ICON_SIZE], pixels);
                                                ui.ctx().load_texture(format!("download play {:016X}", offer.child), image, egui::TextureOptions::LINEAR)
                                            });
                                            ui.add(egui::Image::new(&*texture).fit_to_exact_size(Vec2::splat(32.0)));
                                        }
                                        ui.vertical(|ui| {
                                            ui.label(RichText::new(&offer.title).strong());
                                            ui.label(RichText::new(format!("from {}, {} of {} joined", offer.host, offer.guests, offer.most)).weak());
                                        });
                                        if ui.add_enabled(offer.blocked.is_none(), egui::Button::new("Join")).clicked() {
                                            actions.push(Action::DlpJoin(index));
                                        }
                                    });
                                    if let Some(why) = &offer.blocked {
                                        ui.label(RichText::new(why).weak());
                                    }
                                }
                            }
                        }
                    }
                }
                None => {
                    ui.label(RichText::new("Join a room").strong());
                    ui.horizontal(|ui| {
                        ui.label("Address");
                        ui.add(egui::TextEdit::singleline(&mut settings.room_address).hint_text("192.168.0.10:24873"));
                    });
                    ui.horizontal(|ui| {
                        ui.label("Password");
                        ui.add(egui::TextEdit::singleline(&mut self.room_password).password(true).hint_text("none"));
                    });
                    if ui.add_enabled(!settings.room_address.trim().is_empty(), egui::Button::new("Join")).clicked() {
                        actions.push(Action::JoinRoom);
                    }
                    ui.separator();
                    ui.label(RichText::new("Open a room").strong());
                    ui.horizontal(|ui| {
                        ui.label("Name");
                        ui.add(egui::TextEdit::singleline(&mut settings.room_name).hint_text("Zakuro"));
                    });
                    ui.horizontal(|ui| {
                        ui.label("Port");
                        ui.add(egui::DragValue::new(&mut settings.room_port).range(1024..=65535));
                    });
                    ui.label(RichText::new("The password above, when there is one, is the room's.").weak());
                    if ui.button("Open").clicked() {
                        actions.push(Action::HostRoom);
                    }
                }
            }
        });
        self.multiplayer_open = open;
        if *settings != before {
            actions.push(Action::Settings);
        }
        actions
    }

    /// the settings window, when open: tabs of rows, each a name and a note on the left and its control on the right, with
    /// what the row the pointer is on does in a pane beside them (local: this layout, after the reference the player chose)
    pub fn settings(&mut self, ctx: &egui::Context, settings: &mut Settings, own: bool) -> Vec<Action> {
        let _ = own;
        let mut actions = Vec::new();
        let before = settings.clone();
        if !self.settings_open {
            self.rebinding = None;
            self.rebinding_pad = None;
            self.rebinding_shortcut = None;
            return actions;
        }
        let screen = ctx.content_rect();
        let width = (screen.width() - 24.0).min(900.0);
        let height = (screen.height() - 24.0).min(620.0);
        // local: the shortcuts' columns need the whole width, what they're about goes under them
        let pane = width >= 740.0 && self.tab != 6;
        let mut open = true;
        egui::Window::new("Settings")
            .id(egui::Id::new("settings"))
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .fixed_size([width - 36.0, height - 36.0])
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(tr("Settings")).color(look::ACCENT).heading());
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let title = if self.game_name.is_empty() { "Zakuro".to_owned() } else { self.game_name.clone() };
                        // local: a game program's version first
                        ui.label(RichText::new(format!("{title}  ·  Zakuro {}", env!("CARGO_PKG_VERSION"))).color(look::WEAK));
                    });
                });
                ui.add_space(4.0);
                const TABS: [&str; SETTINGS_TABS] = ["Display", "Graphics", "Textures", "System", "Sound", "Controls", "Shortcuts"];
                look::tabs(ui, &mut self.tab, &TABS);
                ui.add_space(6.0);
                let body = (height - 36.0 - 130.0).max(120.0);
                // local: w/o the side panel, what the window has, width - 36 made it grow past that
                let list = if pane { (width - 36.0) * 0.6 } else { ui.available_width() };
                let mut help = String::new();
                ui.horizontal_top(|ui| {
                    ui.allocate_ui_with_layout(Vec2::new(list, body), Layout::top_down(Align::Min), |ui| {
                        egui::ScrollArea::vertical().id_salt(("settings tab", self.tab)).max_height(body).auto_shrink([false, false]).show(ui, |ui| {
                            ui.set_width(list - 14.0);
                            match self.tab {
                                0 => self.display_tab(ui, settings, &mut help),
                                1 => graphics_tab(ui, settings, &mut help),
                                2 => textures_tab(ui, settings, &mut help, &mut actions),
                                3 => system_tab(ui, settings, &mut help, &mut actions),
                                4 => sound_tab(ui, settings, &mut help),
                                5 => self.controls_tab(ui, settings, &mut help),
                                _ => self.shortcuts_tab(ui, settings, &mut help),
                            }
                            crate::look::pad_reveal(ui);
                        });
                    });
                    if pane {
                        ui.add_space(10.0);
                        let shown = if help.is_empty() { tr(tab_help(self.tab)).to_owned() } else { help.clone() };
                        ui.allocate_ui_with_layout(Vec2::new(ui.available_width(), body), Layout::top_down(Align::Min), |ui| {
                            egui::Frame::new().fill(look::CARD).corner_radius(12).inner_margin(16).show(ui, |ui| {
                                ui.set_min_size(Vec2::new(ui.available_width(), body - 32.0));
                                ui.set_max_width(ui.available_width());
                                // local: a long text scrolls in the panel, it doesn't make the window grow (and, re-centred, flicker)
                                egui::ScrollArea::vertical().id_salt("help").max_height(body - 32.0).auto_shrink([false, false]).show(ui, |ui| {
                                    ui.label(RichText::new(shown).color(look::TEXT));
                                });
                            });
                        });
                    }
                });
                ui.add_space(8.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let done = egui::Button::new(RichText::new(tr("Done")).font(egui::FontId::new(15.5, look::bold())).color(Color32::from_rgb(6, 22, 30)))
                        .fill(look::ACCENT)
                        .min_size(Vec2::new(130.0, 38.0));
                    if ui.add(done).clicked() {
                        open = false;
                    }
                    if !pane {
                        let text = RichText::new(if help.is_empty() { tr(tab_help(self.tab)) } else { &help }).small().color(look::WEAK);
                        // local: two or three lines' room, more scrolls
                        ui.allocate_ui_with_layout(Vec2::new(ui.available_width(), 44.0), Layout::top_down(Align::Min), |ui| {
                            egui::ScrollArea::vertical().id_salt("help").max_height(44.0).auto_shrink([false, false]).show(ui, |ui| ui.label(text));
                        });
                    }
                });
            });
        self.settings_open = open;
        if !open {
            self.rebinding = None;
            self.rebinding_pad = None;
            self.rebinding_shortcut = None;
        }
        if *settings != before {
            actions.push(Action::Settings);
        }
        actions
    }

    /// window size and how the screens are laid out
    fn display_tab(&mut self, ui: &mut egui::Ui, settings: &mut Settings, help: &mut String) {
        // local: the menus' language, the setups' ones; the change shows on the next frame
        look::section(ui, "Language");
        look::row(ui, help, "Menu language", "changes at once", "The language of these menus, which changes at once. The game's own text follows the console's language, in System.", |ui| {
            let system = crate::i18n::system();
            let system_name = crate::i18n::LANGUAGES.iter().find(|(code, _)| system.to_ascii_lowercase().starts_with(code)).map_or("English", |(_, name)| name);
            let system_label = trf("System's ({language})", &[("language", system_name)]);
            // (the system's language is its own entry, not listed a second time by name)
            let of_system = crate::i18n::LANGUAGES.iter().map(|&(code, _)| code).find(|code| system.to_ascii_lowercase().starts_with(code));
            if Some(settings.menu_language.as_str()) == of_system {
                settings.menu_language.clear();
            }
            let shown = crate::i18n::LANGUAGES.iter().find(|(code, _)| *code == settings.menu_language).map_or(system_label.clone(), |(_, name)| (*name).to_owned());
            egui::ComboBox::from_id_salt("menu language").selected_text(shown).width(200.0).show_ui(ui, |ui| {
                ui.selectable_value(&mut settings.menu_language, String::new(), system_label);
                for (code, name) in crate::i18n::LANGUAGES.into_iter().filter(|&(code, _)| Some(code) != of_system) {
                    ui.selectable_value(&mut settings.menu_language, code.to_owned(), name);
                }
            });
            crate::i18n::set(&settings.menu_language);
        });
        look::section(ui, "Window");
        const PRESETS: [(u32, u32); 4] = [(1280, 720), (1600, 900), (1920, 1080), (2560, 1440)];
        let preset = settings.window_size.filter(|size| PRESETS.contains(size));
        let custom = settings.window_size.is_some() && preset.is_none() || self.custom_size;
        let current = match (settings.fullscreen, settings.window_size) {
            (true, _) => tr("Fullscreen").to_owned(),
            (false, Some((w, h))) if !custom => format!("{w} × {h}"),
            (false, Some(_)) | (false, None) if custom => tr("Custom").to_owned(),
            (false, _) => trf("{n}× the console", &[("n", &settings.scale.max(1).to_string())]),
        };
        look::row(ui, help, "Window size", "or the whole screen", "The window's size: a multiple of the console's screens, a common size, one you type in, or full screen. The Fullscreen shortcut (F11 by default) switches it while playing.", |ui| {
            egui::ComboBox::from_id_salt("window size").selected_text(current).width(200.0).show_ui(ui, |ui| {
                for n in 1..=4 {
                    if ui.selectable_label(!settings.fullscreen && settings.window_size.is_none() && !self.custom_size && settings.scale == n, trf("{n}× the console", &[("n", &n.to_string())])).clicked() {
                        settings.fullscreen = false;
                        settings.window_size = None;
                        settings.scale = n;
                        self.custom_size = false;
                    }
                }
                for (w, h) in PRESETS {
                    if ui.selectable_label(!settings.fullscreen && preset == Some((w, h)), format!("{w} × {h}")).clicked() {
                        settings.fullscreen = false;
                        settings.window_size = Some((w, h));
                        self.custom_size = false;
                    }
                }
                if ui.selectable_label(!settings.fullscreen && custom, tr("Custom…")).clicked() {
                    settings.fullscreen = false;
                    self.custom_size = true;
                    if let Some(size) = settings.window_size {
                        self.custom = size;
                    }
                }
                if ui.selectable_label(settings.fullscreen, tr("Fullscreen")).clicked() {
                    settings.fullscreen = true;
                }
            });
        });
        if custom && !settings.fullscreen {
            if self.custom == (0, 0) {
                self.custom = settings.window_size.unwrap_or((1280, 720));
            }
            look::row(ui, help, "Custom size", "width × height, in pixels", "Type the window's width and height, then Apply.", |ui| {
                if ui.button(tr("Apply")).clicked() {
                    settings.window_size = Some(self.custom);
                }
                ui.add(egui::DragValue::new(&mut self.custom.1).range(240..=4320).speed(4.0));
                ui.label("×");
                ui.add(egui::DragValue::new(&mut self.custom.0).range(320..=7680).speed(4.0));
            });
        }
        if let Some((id, Some(profile))) = self.active_game {
            let previous = settings.frame_rate_for(id, profile);
            let mut wanted = previous;
            let labels: Vec<_> = profile.rates.iter().map(|rate| (rate.fps, rate.fps.to_string())).collect();
            let options: Vec<_> = labels.iter().map(|(fps, label)| (*fps, label.as_str())).collect();
            look::row(ui, help, "Frame rate", "", "Sets this game's target FPS. Turn off any separate frame-rate cheats before changing it.", |ui| {
                look::segments(ui, &mut wanted, &options);
            });
            if wanted != previous {
                settings.per_game.entry(game_key(id)).or_default().frame_rate = Some(wanted);
            }
        }
        look::row(ui, help, "VSync", "no tearing, in step with the monitor", "Classic and No queue show each picture in step with the monitor, without tearing. Classic lines pictures up and can stutter; No queue shows the newest one (where the graphics card can, else it is like Classic). Off doesn't wait and can tear. It changes at once.", |ui| {
            let mut mode = match (settings.vsync, settings.vsync_classic) { (false, _) => 0u8, (true, true) => 1, (true, false) => 2 };
            look::segments(ui, &mut mode, &[(0, tr("Off")), (1, tr("Classic")), (2, tr("No queue"))]);
            settings.vsync = mode != 0;
            if mode != 0 {
                settings.vsync_classic = mode == 1;
            }
        });
        look::row(ui, help, "Remember window position", "", "Opens the window where it was when the game last closed, instead of where Windows puts it.", |ui| {
            look::switch(ui, &mut settings.remember_position);
        });
        look::section(ui, "Screens");
        let options: Vec<(Screens, &str)> = Screens::ALL.iter().map(|&layout| (layout, layout.name())).collect();
        look::row(ui, help, "Layout", "a shortcut switches it while playing", "How the top and bottom screens are arranged in the window. F9 (by default, Settings > Shortcuts) switches the layout.", |ui| look::pick(ui, &mut settings.layout, &options));
        look::row(ui, help, "Touch screen size", "", "The width of the touch screen drawn over the top one, as a share of it. F8 (by default, Settings > Shortcuts) shows and hides it.", |ui| {
            ui.add(egui::Slider::new(&mut settings.touch_size, 10..=60).suffix("%"));
        });
        let options: Vec<(TouchCorner, &str)> = TouchCorner::ALL.iter().map(|&corner| (corner, corner.name())).collect();
        look::row(ui, help, "Touch screen corner", "", "The corner of the top screen the touch screen is drawn over.", |ui| look::pick(ui, &mut settings.touch_corner, &options));
        let options: Vec<(Orientation, &str)> = Orientation::ALL.iter().map(|&o| (o, o.name())).collect();
        look::row(ui, help, "Rotation", "", "Turns the screens, for monitors on their side.", |ui| look::pick(ui, &mut settings.orientation, &options));
        let options: Vec<(TopShape, &str)> = TopShape::ALL.iter().map(|&shape| (shape, shape.name())).collect();
        look::row(ui, help, "Top screen shape", "needs a widescreen code", "Shows the top screen wider than the console's. Games still draw it at the console's shape, so only change this with a widescreen code for the game.", |ui| look::pick(ui, &mut settings.top_shape, &options));
        let options: Vec<(Filter, &str)> = Filter::ALL.iter().map(|&filter| (filter, filter.name())).collect();
        look::row(ui, help, "Filter", "", "How the screens' pixels look scaled up: smooth, sharp with soft edges, or plain squares.", |ui| look::pick(ui, &mut settings.filter, &options));
        look::row(ui, help, "Whole-number scaling", "", "Every pixel gets the same size, with a border around the screens.", |ui| {
            look::switch(ui, &mut settings.integer_scale);
        });
        look::row(ui, help, "Show frame rate", "in the top left corner", "Shows the frames drawn each second over the game.", |ui| {
            look::switch(ui, &mut settings.show_fps);
        });
    }

    /// the keyboard's keys and the controller's buttons for the console's
    fn controls_tab(&mut self, ui: &mut egui::Ui, settings: &mut Settings, help: &mut String) {
        look::section(ui, "Test: hold a key or button");
        let now = if self.input_now.is_empty() { tr("nothing") } else { self.input_now.as_str() };
        ui.label(RichText::new(trf("Held now: {now}", &[("now", now)])).color(look::TEXT));
        look::section(ui, "Keyboard");
        egui::Grid::new("controls").num_columns(4).spacing([12.0, 6.0]).show(ui, |ui| {
            for (i, (name, key)) in settings.keys.all_mut().into_iter().enumerate() {
                ui.label(tr(name));
                let text = if self.rebinding == Some(i) { tr("press a key…").to_owned() } else { key_name(*key) };
                let response = ui.add_sized([120.0, 28.0], egui::Button::new(text));
                if response.clicked() {
                    // local: the button lets go of the focus, so Enter or Space can't press it again
                    response.surrender_focus();
                    self.rebinding = Some(i);
                    self.rebinding_pad = None;
                    self.rebinding_shortcut = None;
                }
                if i % 2 == 1 {
                    ui.end_row();
                }
            }
        });
        if ui.button(tr("Default keys")).clicked() {
            settings.keys = Keys::default();
            self.rebinding = None;
        }
        look::section(ui, "Controller");
        look::row(ui, help, "Swap confirm and cancel", "", "Which button confirms in these menus. Off: A confirms and B cancels, as on a Nintendo controller. On: the other way round, for a PlayStation controller where X should confirm and O cancel. The game's buttons don't change.", |ui| {
            look::switch(ui, &mut settings.pad_swap_confirm);
        });
        if let Some((id, profile)) = self.active_game {
            let previous = settings.right_stick_for(id, profile);
            let mut mapping = previous;
            look::row(ui, help, "Right stick also presses the D-pad", "", "Maps the right stick to the D-pad for this game.", |ui| {
                look::switch(ui, &mut mapping.enabled);
            });
            if mapping.enabled {
                look::row(ui, help, "Invert horizontal D-pad mapping", "", "", |ui| { look::switch(ui, &mut mapping.invert_x); });
                look::row(ui, help, "Invert vertical D-pad mapping", "", "", |ui| { look::switch(ui, &mut mapping.invert_y); });
            }
            if mapping != previous {
                settings.per_game.entry(game_key(id)).or_default().right_stick_dpad = Some(mapping);
            }
        }
        let raw = settings.pad.raw.clone();
        egui::Grid::new("controller").num_columns(4).spacing([12.0, 6.0]).show(ui, |ui| {
            for (i, (name, button)) in settings.pad.all_mut().into_iter().enumerate() {
                ui.label(tr(name));
                let text = if self.rebinding_pad == Some(i) {
                    tr("press a button…").to_owned()
                } else if let Some(number) = raw.get(name) {
                    trf("Button {n}", &[("n", &number.to_string())])
                } else {
                    button_name(*button).to_owned()
                };
                let response = ui.add_sized([120.0, 28.0], egui::Button::new(text));
                if response.clicked() {
                    response.surrender_focus();
                    self.rebinding_pad = Some(i);
                    self.rebinding = None;
                    self.rebinding_shortcut = None;
                }
                if i % 2 == 1 {
                    ui.end_row();
                }
            }
        });
        if ui.button(tr("Default controller")).clicked() {
            settings.pad = PadButtons::default();
            self.rebinding_pad = None;
        }
        ui.label(RichText::new(tr("The circle pad is the left stick, and Home opens the menu. Drag with the right mouse button to tilt the console, for games that use the motion sensors.")).small().color(look::WEAK));
        if ui.rect_contains_pointer(ui.min_rect()) {
            *help = tr("Click a key or button, then press the one to use for it. Esc cancels.").to_owned();
        }
    }

    /// local: Zakuro's shortcuts, a key and a controller combination (one or two buttons) each, either may be unbound
    fn shortcuts_tab(&mut self, ui: &mut egui::Ui, settings: &mut Settings, help: &mut String) {
        use crate::settings::ShortcutAction;
        look::section(ui, "Shortcuts");
        egui::Grid::new("shortcuts").num_columns(5).spacing([8.0, 6.0]).show(ui, |ui| {
            ui.label(RichText::new("").color(look::WEAK));
            ui.label(RichText::new(tr("Keyboard")).color(look::WEAK));
            ui.label("");
            ui.label(RichText::new(tr("Controller")).color(look::WEAK));
            ui.label("");
            ui.end_row();
            for (i, action) in ShortcutAction::ALL.into_iter().enumerate() {
                let shortcut = settings.shortcuts.get(action).clone();
                ui.label(tr(action.name()));
                let text = match (self.rebinding_shortcut, shortcut.key) {
                    (Some((at, false)), _) if at == i => tr("press a key…").to_owned(),
                    (_, Some(key)) => key_name(key),
                    (_, None) => tr("unbound").to_owned(),
                };
                let response = ui.add_sized([104.0, 28.0], egui::Button::new(text));
                if response.clicked() {
                    response.surrender_focus();
                    self.rebinding_shortcut = Some((i, false));
                    self.rebinding = None;
                    self.rebinding_pad = None;
                }
                let response = ui.add_enabled(shortcut.key.is_some(), egui::Button::new("×").min_size(Vec2::new(24.0, 28.0)));
                if response.on_hover_text(tr("Unbind the key")).clicked() {
                    settings.shortcuts.set_key(action, None);
                    self.rebinding_shortcut = None;
                }
                let text = match self.rebinding_shortcut {
                    Some((at, true)) if at == i => tr("press 1 or 2 buttons…").to_owned(),
                    _ if shortcut.pad.is_empty() => tr("unbound").to_owned(),
                    _ => crate::gamepad::combo_name(&shortcut.pad),
                };
                let response = ui.add_sized([150.0, 28.0], egui::Button::new(text));
                if response.clicked() {
                    response.surrender_focus();
                    self.rebinding_shortcut = Some((i, true));
                    self.rebinding = None;
                    self.rebinding_pad = None;
                }
                let response = ui.add_enabled(!shortcut.pad.is_empty(), egui::Button::new("×").min_size(Vec2::new(24.0, 28.0)));
                if response.on_hover_text(tr("Unbind the controller")).clicked() {
                    settings.shortcuts.set_pad(action, Vec::new());
                    self.rebinding_shortcut = None;
                }
                ui.end_row();
            }
        });
        ui.add_space(4.0);
        if ui.button(tr("Default shortcuts")).clicked() {
            settings.shortcuts = crate::settings::Shortcuts::default();
            self.rebinding_shortcut = None;
        }
        ui.label(RichText::new(tr("For a controller combination, hold the buttons together, then let go: it takes the first two. A key or combination another shortcut had moves to this one. Buttons held for a combination don't reach the game while it's held.")).small().color(look::WEAK));
        if ui.rect_contains_pointer(ui.min_rect()) {
            *help = tr("Click a key or a controller cell, then press the key, or the one or two buttons (L2 + R2, L3 + R3…). × unbinds it. Esc cancels.").to_owned();
        }
    }

    /// the window of what a game has of its own, when open
    pub fn game_settings(&mut self, ctx: &egui::Context, settings: &mut Settings) -> Vec<Action> {
        let mut actions = Vec::new();
        let Some((program_id, name)) = self.game_settings.clone() else { return actions };
        let key = game_key(program_id);
        let mut game = settings.per_game.get(&key).cloned().unwrap_or_default();
        let before = game.clone();
        let general: &Settings = settings;
        let mut open = true;
        let room = ctx.content_rect().height() - 16.0;
        egui::Window::new(format!("Settings for {name}"))
            .id(egui::Id::new("game settings"))
            .open(&mut open)
            .vscroll(true)
            .default_size([420.0, room.min(540.0)])
            .max_height(room)
            .show(ctx, |ui| {
                ui.label(RichText::new("Tick what this game is to have of its own. The rest follows the general settings.").weak());
                ui.separator();
                ui.heading("Graphics");
                own(ui, &mut game.hardware_rasterizer, &general.hardware_rasterizer, rasterizer);
                own(ui, &mut game.resolution, &general.resolution, resolution);
                own(ui, &mut game.texture_packs, &general.texture_packs, texture_packs);
                own(ui, &mut game.frame_interpolation, &general.frame_interpolation, interpolation);
                own(ui, &mut game.scale, &general.scale, window_scale);
                own(ui, &mut game.layout, &general.layout, screens);
                own(ui, &mut game.orientation, &general.orientation, rotation);
                own(ui, &mut game.filter, &general.filter, filter);
                own(ui, &mut game.integer_scale, &general.integer_scale, integer_scale);
                own(ui, &mut game.top_shape, &general.top_shape, top_shape);
                own(ui, &mut game.stereo, &general.stereo, stereo_3d);
                own(ui, &mut game.depth_3d, &general.depth_3d, depth_3d);
                ui.separator();
                ui.heading("Emulation");
                own(ui, &mut game.language, &general.language, language);
                own(ui, &mut game.recompiled, &general.recompiled, code);
                ui.separator();
                ui.label(RichText::new("Where the 3D is drawn, the texture packs, the language and what runs the code change the next time the game starts, or with Reset.").weak());
                if ui.add_enabled(game != GameSettings::default(), egui::Button::new("Follow the general settings in everything")).clicked() {
                    game = GameSettings::default();
                }
            });
        if !open {
            self.game_settings = None;
        }
        if game != before {
            match game == GameSettings::default() {
                true => drop(settings.per_game.remove(&key)),
                false => drop(settings.per_game.insert(key, game)),
            }
            actions.push(Action::Settings);
        }
        actions
    }

    /// a message box, when there's something to tell
    /// the keyboard a game opened to get text typed in, it waits till a button closes it
    pub fn keyboard(&mut self, ctx: &egui::Context, request: &Request) -> Option<Action> {
        let fresh = self.typing.as_ref().is_none_or(|(asked, _)| asked != request);
        if fresh {
            self.typing = Some((request.clone(), request.text.clone()));
        }
        let (_, text) = self.typing.as_mut()?;
        let confirm = request.buttons.len() - 1;
        let mut action = None;
        egui::Window::new("Keyboard")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                let field = ui.add(
                    egui::TextEdit::singleline(text)
                        .hint_text(&request.hint)
                        .char_limit(request.max_length)
                        .desired_width(260.0),
                );
                if fresh {
                    field.request_focus();
                }
                let valid = request.accepts(text);
                ui.horizontal(|ui| {
                    for (button, label) in request.buttons.iter().enumerate() {
                        if ui.add_enabled(button != confirm || valid, egui::Button::new(label)).clicked() {
                            action = Some(Action::Keyboard(text.clone(), button));
                        }
                    }
                });
                // enter confirms, when the text will do
                if valid && field.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)) {
                    action = Some(Action::Keyboard(text.clone(), confirm));
                }
            });
        if action.is_some() {
            self.typing = None;
        }
        action
    }

    /// asks whether to download a compiler, since there's none to recompile w/
    pub fn compiler_offer(&mut self, ctx: &egui::Context) -> Option<Action> {
        let games = self.compiler_offer.clone()?;
        let size = crate::zig::download_size().map_or_else(String::new, |size| format!(", {} MB to download and around 400 MB once unpacked", size / 1_000_000));
        let mut action = None;
        egui::Window::new("Recompile")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label(format!(
                    "Recompiling needs a C compiler, and Zakuro didn't find one on this computer. It can download Zig, a compiler that needs no installing, into its own folder{size}."
                ));
                ui.horizontal(|ui| {
                    if ui.button("Download it and recompile").clicked() {
                        action = Some(Action::DownloadCompiler(games));
                        self.compiler_offer = None;
                    }
                    if ui.button("Not now").clicked() {
                        self.compiler_offer = None;
                    }
                });
            });
        action
    }

    pub fn message(&mut self, ctx: &egui::Context) {
        let Some(text) = self.message.clone() else { return };
        // a line of recompiles that all fail makes it long, and it scrolls to keep the OK that closes it on the screen
        let room = (ctx.content_rect().height() - 120.0).max(60.0);
        egui::Window::new("Zakuro")
            .id(egui::Id::new("message"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().max_height(room).show(ui, |ui| ui.label(text.as_str()));
                ui.horizontal(|ui| {
                    if let Some((_, report)) = self.report.as_ref().filter(|(about, _)| *about == text) {
                        if ui.button(tr("Copy info for a report")).clicked() {
                            ui.ctx().copy_text(report.clone());
                        }
                    }
                    if ui.button(tr("OK")).clicked() {
                        self.message = None;
                        self.report = None;
                    }
                });
            });
    }
}

/// a row of a game's own settings
/// ticked, the game has a value of its own, starting from the general one
/// unticked, it follows the general one, which shows greyed out

/// what a tab's pane says while the pointer is on none of its rows
fn tab_help(tab: usize) -> &'static str {
    match tab {
        0 => "The window and how the console's two screens are laid out in it, and the menus' language.",
        1 => "How the 3D is drawn: on the GPU, at what resolution, and the console's 3D effect.",
        2 => "Custom textures replace the game's own with a texture pack, and the dump saves the game's textures to start one.",
        3 => "The console the game runs on: its language, its cameras and microphone, and what runs the game's code.",
        4 => "The game's sound.",
        5 => "The keyboard's keys and the controller's buttons for each of the console's.",
        _ => "Zakuro's own shortcuts, on the keyboard and on a controller. A controller shortcut can be one button or two held together, like L2 + R2 or L3 + R3. Esc always opens the menu.",
    }
}

fn graphics_tab(ui: &mut egui::Ui, settings: &mut Settings, help: &mut String) {
    look::section(ui, "Rendering");
    look::row(ui, help, "Presented with", "after restart", "The graphics API the window is drawn with. Vulkan is faster and has frame interpolation; OpenGL is the fallback for old drivers.", |ui| {
        look::pick(ui, &mut settings.renderer, &[(Renderer::Vulkan, "Vulkan"), (Renderer::OpenGl, "OpenGL")]);
    });
    look::row(ui, help, "Draw the 3D on the GPU", "after Reset", "Draws the game's 3D on the graphics card, at any resolution and with texture packs. Off, it is drawn on the CPU at the console's own resolution.", |ui| {
        look::switch(ui, &mut settings.hardware_rasterizer);
    });
    const SCALES: [(u32, &str); 8] = [(1, "1× (400×240)"), (2, "2× (800×480)"), (3, "3× (1200×720)"), (4, "4× (1600×960)"), (5, "5× (2000×1200)"), (6, "6× (2400×1440)"), (7, "7× (2800×1680)"), (8, "8× (3200×1920)")];
    let gpu = settings.hardware_rasterizer;
    look::row(ui, help, "Internal resolution", "of the 3D", "How many times the console's resolution the 3D is drawn at. Past what the window shows, the extra pixels smooth the edges, at a cost to the GPU that grows fast.", |ui| {
        ui.add_enabled_ui(gpu, |ui| look::pick(ui, &mut settings.resolution, &SCALES));
    });
    look::section(ui, "3D");
    let options: Vec<(Stereo3d, &str)> = Stereo3d::ALL.iter().map(|&mode| (mode, mode.name())).collect();
    look::row(ui, help, "3D effect", "after the next game", "The top screen in 3D, for games that draw it: red and cyan for glasses of those colors, side by side for 3D TVs and headsets, alternate rows for passive 3D monitors.", |ui| look::pick(ui, &mut settings.stereo, &options));
    let stereo = settings.stereo != Stereo3d::Off;
    look::row(ui, help, "Depth", "the console's 3D slider", "How deep games draw the 3D.", |ui| {
        ui.add_enabled(stereo, egui::Slider::new(&mut settings.depth_3d, 0..=100).suffix("%"));
    });
    let interpolates = settings.hardware_rasterizer && settings.renderer == Renderer::Vulkan;
    look::row(ui, help, "Frame interpolation", "", "Generate intermediate frames on the Vulkan hardware renderer.", |ui| {
        ui.add_enabled_ui(interpolates, |ui| look::switch(ui, &mut settings.frame_interpolation));
    });
    look::row(ui, help, "Swap eyes", "the layout shortcuts still switch screens", "Each eye gets the other's picture, for viewing cross-eyed or glasses worn the other way round.", |ui| {
        ui.add_enabled_ui(stereo, |ui| look::switch(ui, &mut settings.swap_eyes));
    });
}

fn textures_tab(ui: &mut egui::Ui, settings: &mut Settings, help: &mut String, actions: &mut Vec<Action>) {
    look::section(ui, "Texture pack");
    let gpu = settings.hardware_rasterizer;
    look::row(ui, help, "Use custom textures", if gpu { "F5 switches it while playing" } else { "needs the 3D on the GPU" }, "Draws the texture pack in the textures folder in place of the game's own textures. Only PNG pictures are read. The pictures load in the background, so the game's texture may show for a moment the first time.", |ui| {
        ui.add_enabled_ui(gpu, |ui| look::switch(ui, &mut settings.texture_packs));
    });
    look::section(ui, "Dump");
    look::row(ui, help, "Dump textures", "saved while you play", "Saves each texture the game draws, once, as a PNG, to start a texture pack from. New textures cost a moment each, so leave it off while just playing.", |ui| {
        look::switch(ui, &mut settings.dump_textures);
    });
    look::row(ui, help, "Dump size", "times the texture's own", "Saves the dumped pictures larger, each pixel repeated, as a canvas to paint the higher-resolution version on.", |ui| {
        look::pick(ui, &mut settings.dump_scale, &[(1, "1×"), (2, "2×"), (4, "4×")]);
    });
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if ui.button(tr("Open the textures folder")).clicked() {
            actions.push(Action::TexturesFolder);
        }
        if ui.button(tr("Open the dump folder")).clicked() {
            actions.push(Action::DumpFolder);
        }
    });
}

fn system_tab(ui: &mut egui::Ui, settings: &mut Settings, help: &mut String, actions: &mut Vec<Action>) {
    look::section(ui, "Console");
    look::row(ui, help, "CPU clock", "an overclock", "Lets the console's CPU do more between two refreshes, like Citra's clock setting: games that slow down where there's a lot going on (battles, busy places, a higher frame rate) keep their speed. Only the recompiled code runs faster. Higher costs your PC more, and a game that times itself by how much its CPU gets done could act up; 100% is the console's.", |ui| {
        look::segments(ui, &mut settings.cpu_clock, &[(100u32, "100%"), (150, "150%"), (200, "200%"), (300, "300%")]);
    });
    look::row(ui, help, "Language", "after Reset", "The console's system language, which the game picks its text and files by.", |ui| {
        egui::ComboBox::from_id_salt("language").selected_text(tr(settings.language.name())).width(180.0).show_ui(ui, |ui| {
            for language in Language::ALL {
                ui.selectable_value(&mut settings.language, language, tr(language.name()));
            }
        });
    });
    look::row(ui, help, "Game code", "after Reset", "Recompiled runs the game's code compiled for this PC, at full speed; whatever it doesn't cover still runs in the interpreter. Interpreter only is slower, for comparing when something looks wrong.", |ui| {
        look::pick(ui, &mut settings.recompiled, &[(true, "Recompiled"), (false, "Interpreter only")]);
    });
    look::row(ui, help, "Fast forward limit", "a shortcut toggles it", "Maximum speed relative to normal play. 200% is twice as fast. Click to type a percentage or drag to adjust. The sound plays sped up by the same amount at its normal pitch. Tab or R3 toggle it by default (Settings > Shortcuts).", |ui| {
        ui.add(egui::DragValue::new(&mut settings.fast_forward_percent).range(100..=u32::MAX).speed(1.0).suffix("%").update_while_editing(false));
    });
    look::section(ui, "Cameras and microphone");
    let options: Vec<(CameraSource, &str)> = CameraSource::ALL.iter().map(|&source| (source, source.name())).collect();
    look::row(ui, help, "Cameras", "", "What the console's cameras see. The computer's camera turns on only while a game takes pictures.", |ui| look::pick(ui, &mut settings.camera, &options));
    if settings.camera == CameraSource::Picture {
        let picked = settings.camera_picture.as_ref().and_then(|path| path.file_name()).map(|name| name.to_string_lossy().into_owned()).unwrap_or_else(|| tr("none").to_owned());
        look::row(ui, help, "Picture", &picked, "The picture the cameras see, a QR code's say.", |ui| {
            if ui.button(tr("Choose…")).clicked() {
                actions.push(Action::ChooseCameraPicture);
            }
        });
    }
    let options: Vec<(MicrophoneSource, &str)> = MicrophoneSource::ALL.iter().map(|&source| (source, source.name())).collect();
    look::row(ui, help, "Microphone", "M blows into it", "What the console's microphone hears. Holding M blows into it either way, for games that ask you to.", |ui| look::pick(ui, &mut settings.microphone, &options));
    look::section(ui, "Library");
    let folder = settings.games.as_ref().map(|folder| folder.display().to_string()).unwrap_or_else(|| "none".to_owned());
    look::row(ui, help, "Games folder", &folder, "The folder the library lists games from.", |ui| {
        if ui.button("Choose…").clicked() {
            actions.push(Action::ChooseFolder);
        }
    });
    let name = settings.background.as_ref()
        .and_then(|path| path.file_name()).map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| tr("none").to_owned());
    look::row(ui, help, "Library background", &name, "Image shown behind the game library.", |ui| {
        ui.horizontal(|ui| {
            if ui.button(tr("Choose…")).clicked() {
                actions.push(Action::ChooseBackground);
            }
            if settings.background.is_some() && ui.button(tr("Remove")).clicked() {
                settings.background = None;
            }
        });
    });
    look::row(ui, help, "Background opacity", "", "Opacity of the library background image.", |ui| {
        ui.add_enabled(settings.background.is_some(),
            egui::Slider::new(&mut settings.background_opacity, 0.0..=1.0)
                .custom_formatter(|value, _| format!("{:.0}%", value * 100.0)));
    });
}

fn sound_tab(ui: &mut egui::Ui, settings: &mut Settings, help: &mut String) {
    look::section(ui, "Sound");
    look::row(ui, help, "Volume", "", "How loud the game is.", |ui| {
        ui.add(egui::Slider::new(&mut settings.volume, 0.0..=1.0).show_value(false));
    });
    look::row(ui, help, "Mute", "", "No sound at all.", |ui| {
        look::switch(ui, &mut settings.mute);
    });
}

fn own<T: Clone>(ui: &mut egui::Ui, own: &mut Option<T>, general: &T, row: impl FnOnce(&mut egui::Ui, &mut T)) {
    ui.horizontal(|ui| {
        let mut ticked = own.is_some();
        if ui.checkbox(&mut ticked, "").on_hover_text("This game's own, rather than the general setting.").changed() {
            *own = ticked.then(|| general.clone());
        }
        let mut value = own.clone().unwrap_or_else(|| general.clone());
        ui.add_enabled_ui(ticked, |ui| row(ui, &mut value));
        if ticked {
            *own = Some(value);
        }
    });
}

fn rasterizer(ui: &mut egui::Ui, value: &mut bool) {
    ui.checkbox(value, "Draw the 3D on the GPU");
}

fn resolution(ui: &mut egui::Ui, value: &mut u32) {
    ui.add(egui::Slider::new(value, 1..=8).text("Resolution").suffix("x"))
        .on_hover_text("How many times the console's resolution the 3D is drawn at. Past what the window shows, the extra pixels smooth the edges, at a cost to the GPU that grows fast.");
}

fn texture_packs(ui: &mut egui::Ui, value: &mut bool) {
    ui.checkbox(value, "Texture packs")
        .on_hover_text("Draw a game's texture pack, made for Citra or Azahar, put in the textures folder of the game's mods folder.");
}

fn interpolation(ui: &mut egui::Ui, value: &mut bool) {
    ui.checkbox(value, "Frame interpolation")
        .on_hover_text("A game at 30 frames a second gets a picture drawn in between each two of its own, with everything halfway between where it was in both, so it moves at 60. The screens show a 60th of a second late. It takes the 3D drawn on the GPU and the Vulkan presenter.");
}

fn window_scale(ui: &mut egui::Ui, value: &mut u32) {
    ui.add(egui::Slider::new(value, 1..=6).text("Window scale"));
}

fn screens(ui: &mut egui::Ui, value: &mut Screens) {
    egui::ComboBox::from_label("Screens").selected_text(value.name()).show_ui(ui, |ui| {
        for layout in Screens::ALL {
            ui.selectable_value(value, layout, layout.name());
        }
    });
}

fn rotation(ui: &mut egui::Ui, value: &mut Orientation) {
    egui::ComboBox::from_label("Rotation").selected_text(value.name()).show_ui(ui, |ui| {
        for orientation in Orientation::ALL {
            ui.selectable_value(value, orientation, orientation.name());
        }
    });
}

fn filter(ui: &mut egui::Ui, value: &mut Filter) {
    egui::ComboBox::from_label("Filter")
        .selected_text(value.name())
        .show_ui(ui, |ui| {
            for filter in Filter::ALL {
                ui.selectable_value(value, filter, filter.name());
            }
        })
        .response
        .on_hover_text("How the screens' pixels look scaled up: smooth, sharp with soft edges, or plain squares.");
}

fn integer_scale(ui: &mut egui::Ui, value: &mut bool) {
    ui.checkbox(value, "Scale by whole numbers only").on_hover_text("Every pixel gets the same size, with a border around the screens.");
}

fn top_shape(ui: &mut egui::Ui, value: &mut TopShape) {
    egui::ComboBox::from_label("Top screen shape")
        .selected_text(value.name())
        .show_ui(ui, |ui| {
            for shape in TopShape::ALL {
                ui.selectable_value(value, shape, shape.name());
            }
        })
        .response
        .on_hover_text("Shows the top screen wider than the console's. Games still draw it at the console's shape, so only turn this on with a widescreen code for the game, which draws a wider scene to match.");
}

fn stereo_3d(ui: &mut egui::Ui, value: &mut Stereo3d) {
    egui::ComboBox::from_label("3D")
        .selected_text(value.name())
        .show_ui(ui, |ui| {
            for stereo in Stereo3d::ALL {
                ui.selectable_value(value, stereo, stereo.name());
            }
        })
        .response
        .on_hover_text("The top screen in 3D, for games that draw it: red and cyan for glasses of those colors, side by side for 3D TVs and headsets, alternate rows for passive 3D monitors. Off, games draw flat, as with the console's 3D slider down.");
}

fn depth_3d(ui: &mut egui::Ui, value: &mut u32) {
    ui.add(egui::Slider::new(value, 0..=100).text("Depth").suffix("%")).on_hover_text("The console's 3D slider, how deep games draw the 3D.");
}

fn language(ui: &mut egui::Ui, value: &mut Language) {
    egui::ComboBox::from_label("Language")
        .selected_text(value.name())
        .show_ui(ui, |ui| {
            for language in Language::ALL {
                ui.selectable_value(value, language, language.name());
            }
        })
        .response
        .on_hover_text("The console's system language, which titles pick their localised text and files by. It changes with the next game started, or Reset.");
}

/// what runs the game's code
fn code(ui: &mut egui::Ui, recompiled: &mut bool) {
    ui.radio_value(recompiled, true, "Recompiled code when there is some");
    ui.radio_value(recompiled, false, "Interpreter only");
}

/// a line a GameOverlay keeps over the game, in the bottom right corner
pub fn corner(ctx: &egui::Context, text: &str) {
    egui::Area::new(egui::Id::new("overlay corner"))
        .anchor(egui::Align2::RIGHT_BOTTOM, Vec2::new(-8.0, -8.0))
        .interactable(false)
        .show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.add(egui::Label::new(text).wrap_mode(egui::TextWrapMode::Extend));
            });
        });
}

/// the games that aren't recompiling or waiting to, each once, the same game being in the folder twice as a .3ds and a .cci say
fn idle(games: impl Iterator<Item = Wanted>, jobs: &[Job], waiting: &[Wanted]) -> Vec<Wanted> {
    let busy = |id: u64| waiting.iter().any(|wanted| wanted.program_id == id) || jobs.iter().any(|job| job.program_id == id && !job.stage().finished());
    let mut idle: Vec<Wanted> = Vec::new();
    for game in games {
        if !busy(game.program_id) && !idle.iter().any(|wanted| wanted.program_id == game.program_id) {
            idle.push(game);
        }
    }
    idle
}

/// a recompile's progress bar w/ where it is
fn progress(ui: &mut egui::Ui, job: &Job) {
    let stage = job.stage();
    let text = match &stage {
        Stage::Downloading(arrived) => format!("downloading the compiler, {:.0}%", arrived * 100.0),
        Stage::Generating => "finding the code".to_owned(),
        Stage::Compiling { done, total } => format!("compiling {done} of {total}"),
        Stage::Installing => "installing".to_owned(),
        Stage::Done => "done".to_owned(),
        Stage::Failed(error) => format!("failed, {error}"),
    };
    let minutes = job.elapsed().as_secs() / 60;
    let seconds = job.elapsed().as_secs() % 60;
    ui.add(egui::ProgressBar::new(stage.fraction()).desired_width(220.0).text(format!("{text}, {minutes}:{seconds:02}")));
}

/// a key as a person would call it
pub fn key_name(key: KeyCode) -> String {
    let name = format!("{key:?}");
    for prefix in ["Key", "Digit", "Arrow"] {
        if let Some(rest) = name.strip_prefix(prefix) {
            return rest.to_owned();
        }
    }
    name
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_background_fills_the_area_without_stretching() {
        // a square picture in a wide area loses its top and bottom
        let wide = cover(Vec2::new(200.0, 100.0), [100, 100]);
        assert_eq!((wide.min.x, wide.max.x), (0.0, 1.0));
        assert_eq!((wide.min.y, wide.max.y), (0.25, 0.75));
        // and in a tall one its sides
        let tall = cover(Vec2::new(100.0, 200.0), [100, 100]);
        assert_eq!((tall.min.x, tall.max.x), (0.25, 0.75));
        assert_eq!((tall.min.y, tall.max.y), (0.0, 1.0));
    }

    #[test]
    fn big_pictures_are_scaled_down_keeping_their_shape() {
        let path = std::env::temp_dir().join(format!("zakuro-background-{}.png", std::process::id()));
        image::RgbaImage::from_pixel(BACKGROUND_SIDE * 2, BACKGROUND_SIDE, image::Rgba([10, 20, 30, 255])).save(&path).unwrap();
        let decoded = decode(&path);
        std::fs::remove_file(&path).ok();
        let decoded = decoded.unwrap();
        assert_eq!(decoded.size, [BACKGROUND_SIDE as usize, BACKGROUND_SIDE as usize / 2]);
        assert_eq!(decoded.pixels[0].to_array(), [10, 20, 30, 255]);
        assert!(decode(Path::new("/nowhere/at/all.png")).is_err());
    }

    /// the settings stay inside a short screen, scrolling in it instead of running past its bottom
    #[test]
    fn the_settings_fit_a_short_screen() {
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::gui::test_fonts());
        let mut menus = Menus { settings_open: true, ..Menus::default() };
        let mut settings = Settings::default();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(800.0, 360.0));
        for _ in 0..3 {
            let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
            ctx.run_ui(input, |ui| {
                menus.settings(ui.ctx(), &mut settings, false);
            })
            .drop_without_applying_deltas();
        }
        let window = ctx.memory(|memory| memory.area_rect(egui::Id::new("settings"))).unwrap();
        assert!(screen.contains_rect(window), "{window:?} in {screen:?}");
    }

    /// runs a frame of a panel w/ one row of a game's settings, clicking where the row starts when asked to
    fn frame_of_a_row(ctx: &egui::Context, click: bool, mut row: impl FnMut(&mut egui::Ui)) {
        let at = egui::pos2(16.0, 16.0);
        let mut events = vec![egui::Event::PointerMoved(at)];
        if click {
            let press = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
            events.extend([press(true), press(false)]);
        }
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(400.0, 200.0));
        let input = egui::RawInput { screen_rect: Some(screen), events, ..Default::default() };
        let panel = egui::Frame::NONE.inner_margin(8.0);
        ctx.run_ui(input, |ui| drop(panel.show(ui, |ui| row(ui)))).drop_without_applying_deltas();
    }

    /// ticking a row gives the game the general value to start from, and unticking it has the game follow the general setting again
    #[test]
    fn ticking_a_row_gives_the_game_a_value_of_its_own() {
        let ctx = egui::Context::default();
        let mut value = None;
        for expected in [Some(3), None] {
            frame_of_a_row(&ctx, false, |ui| own(ui, &mut value, &3u32, resolution));
            frame_of_a_row(&ctx, true, |ui| own(ui, &mut value, &3u32, resolution));
            assert_eq!(value, expected);
        }
    }

    /// a game's settings only go in the file while it has some of its own, and fit a short screen like the general ones do
    #[test]
    fn a_games_settings_fit_a_short_screen() {
        let ctx = egui::Context::default();
        let mut menus = Menus { game_settings: Some((0x0004_0000_0012_3400, "A game".to_owned())), ..Menus::default() };
        let mut settings = Settings::default();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(800.0, 360.0));
        for _ in 0..3 {
            let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
            ctx.run_ui(input, |ui| {
                menus.game_settings(ui.ctx(), &mut settings);
            })
            .drop_without_applying_deltas();
        }
        let window = ctx.memory(|memory| memory.area_rect(egui::Id::new("game settings"))).unwrap();
        assert!(screen.contains_rect(window), "{window:?} in {screen:?}");
        assert!(settings.per_game.is_empty(), "opening the window gives the game nothing");
    }

    /// however long a message gets, its OK stays on the screen
    #[test]
    fn a_long_message_can_still_be_closed() {
        let ctx = egui::Context::default();
        let mut menus = Menus { message: Some("Recompiling a game failed, it did.\n\n".repeat(200)), ..Menus::default() };
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(800.0, 480.0));
        for _ in 0..3 {
            let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
            ctx.run_ui(input, |ui| menus.message(ui.ctx())).drop_without_applying_deltas();
        }
        let window = ctx.memory(|memory| memory.area_rect(egui::Id::new("message"))).unwrap();
        assert!(screen.contains_rect(window), "{window:?} in {screen:?}");
    }

    /// a game in line, or having its turn, doesn't get offered again
    #[test]
    fn games_already_in_line_are_left_out() {
        let wanted = |program_id, path: &str| Wanted { program_id, path: path.into() };
        let games = || [wanted(1, "a"), wanted(2, "b"), wanted(3, "c")].into_iter();
        let ids = |games: Vec<Wanted>| games.into_iter().map(|game| game.program_id).collect::<Vec<_>>();
        assert_eq!(ids(idle(games(), &[], &[])), [1, 2, 3]);
        let twice = idle([wanted(1, "a.3ds"), wanted(2, "b"), wanted(1, "a.cci")].into_iter(), &[], &[]);
        assert_eq!(twice, [wanted(1, "a.3ds"), wanted(2, "b")], "the same game twice in the folder");
        assert_eq!(ids(idle(games(), &[], &[wanted(2, "b")])), [1, 3]);
        let job = Job::at_stage(1, Stage::Compiling { done: 1, total: 2 });
        assert_eq!(ids(idle(games(), std::slice::from_ref(&job), &[wanted(2, "b")])), [3]);
        let job = Job::at_stage(1, Stage::Failed("no".to_owned()));
        assert_eq!(ids(idle(games(), std::slice::from_ref(&job), &[])), [1, 2, 3]);
    }

    #[test]
    fn keys_have_short_names() {
        assert_eq!(key_name(KeyCode::KeyX), "X");
        assert_eq!(key_name(KeyCode::ArrowUp), "Up");
        assert_eq!(key_name(KeyCode::Digit1), "1");
        assert_eq!(key_name(KeyCode::Enter), "Enter");
    }
}

/// local: the controller's presses driving the real settings window, w/o a screen
#[cfg(test)]
mod pad_tests {
    use super::*;
    use egui::Key;

    struct Run {
        ctx: egui::Context,
        menus: Menus,
        settings: Settings,
    }

    impl Run {
        fn new(tab: usize) -> Run {
            let ctx = egui::Context::default();
            ctx.set_fonts(crate::gui::test_fonts());
            crate::look::apply(&ctx);
            let mut run = Run { ctx, menus: Menus { settings_open: true, tab, ..Menus::default() }, settings: Settings::default() };
            run.frame(Vec::new());
            run.frame(Vec::new());
            run
        }

        fn frame(&mut self, pad: Vec<egui::Event>) {
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(960.0, 720.0));
            let mut input = egui::RawInput { screen_rect: Some(screen), focused: true, ..Default::default() };
            crate::gui::feed_pad(&self.ctx, &mut input, pad);
            let (menus, settings) = (&mut self.menus, &mut self.settings);
            let mut output = self.ctx.run_ui(input, |ui| {
                menus.settings(ui.ctx(), settings, false);
                crate::look::pad_focus(ui.ctx());
            });
            output.textures_delta.clear();
        }

        fn press(&mut self, key: Key) {
            crate::look::set_pad_used(&self.ctx, true);
            let events = crate::gui::pad_events(&self.ctx, key);
            let picks = crate::gui::pad_picks(&self.ctx, &events);
            self.frame(events);
            self.frame(Vec::new());
            if picks {
                crate::gui::pad_picked(&self.ctx);
                self.frame(Vec::new());
            }
        }

        fn focus(&self) -> Option<egui::Rect> {
            let id = self.ctx.memory(|memory| memory.focused())?;
            Some(self.ctx.read_response(id)?.rect)
        }
    }

    #[test]
    fn the_focus_walks_every_tab_and_stays_in_view() {
        for tab in 0..SETTINGS_TABS {
            let mut run = Run::new(tab);
            let mut seen = Vec::new();
            run.press(Key::ArrowDown);
            for _ in 0..40 {
                run.press(Key::ArrowDown);
                run.frame(Vec::new());
                run.frame(Vec::new());
                let rect = run.focus().unwrap_or_else(|| panic!("tab {tab}: the focus got lost after {seen:?}"));
                let id = run.ctx.memory(|memory| memory.focused());
                if !seen.contains(&id) {
                    seen.push(id);
                }
                for _ in 0..20 {
                    run.frame(Vec::new());
                }
                let rect = run.focus().unwrap_or(rect);
                assert!(rect.center().y > 0.0 && rect.center().y < 720.0, "tab {tab}: out of view at {rect:?}");
            }
            println!("tab {tab}: {} rows visited", seen.len());
            assert!(seen.len() > 3, "tab {tab}");
        }
    }

    #[test]
    fn left_and_right_move_along_a_row_and_change_a_slider() {
        // Sound: the volume slider
        let mut run = Run::new(4);
        run.press(Key::ArrowDown);
        let before = run.settings.volume;
        for _ in 0..6 {
            run.press(Key::ArrowDown);
            run.press(Key::ArrowLeft);
            if run.settings.volume != before {
                break;
            }
        }
        assert!(run.settings.volume < before, "{before} -> {}", run.settings.volume);
        // the tabs, a row
        let mut run = Run::new(0);
        run.press(Key::ArrowDown);
        let first = run.focus().unwrap();
        run.press(Key::ArrowRight);
        assert!(run.focus().unwrap().center().x > first.center().x);
        run.press(Key::Enter);
        assert_eq!(run.menus.tab, 1);
    }

    #[test]
    fn a_list_opens_and_an_entry_gets_picked() {
        let mut run = Run::new(0);
        // onto the tabs, then down to the language list
        run.press(Key::ArrowDown);
        run.press(Key::ArrowDown);
        run.press(Key::Enter);
        assert!(egui::Popup::is_any_open(&run.ctx), "A opens the list, on {:?}", run.focus());
        run.frame(Vec::new());
        for _ in 0..3 {
            run.press(Key::ArrowDown);
            println!("in the list at {:?}", run.focus());
        }
        run.press(Key::Enter);
        println!("language now {:?}, open {}", run.settings.menu_language, egui::Popup::is_any_open(&run.ctx));
        assert!(!run.settings.menu_language.is_empty(), "an entry got picked");
        assert!(!egui::Popup::is_any_open(&run.ctx));
        run.press(Key::ArrowDown);
        assert!(run.focus().is_some());
        crate::i18n::set("");
    }
}
