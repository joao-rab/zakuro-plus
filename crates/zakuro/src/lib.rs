//! Zakuro's frontend, a window showing the game library or a game w/ a menu over it,
//! plus the loop that drives the emulated console one frame at a time

mod audio;
mod camera;
mod cli;
mod gamepad;
#[cfg(windows)]
mod switch_windows;
mod gui;
mod i18n;
mod input;
mod library;
mod look;
mod menus;
mod microphone;
mod padnav;
mod present;
mod pro_controller;
mod recompile;
mod report;
mod settings;
pub mod zig;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use winit::application::ApplicationHandler;
use winit::event::{ElementState, KeyEvent, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Fullscreen, Window, WindowId};

use zakuro_common::Screen;
use zakuro_core::{loader, Config, FrameOutcome, System};
use zakuro_gpu::{layout, GpuScreen, Overlay, PresentError, RendererKind, ScreenImage};

use gui::Gui;
use input::Keyboard;
use library::Library;
use menus::{Action, Menus};
use present::Backend;
use recompile::{Job, Stage, Toolchain, Wanted};
use zakuro_gpu::ScreenLayout;
use settings::{CameraSource, MicrophoneSource, Renderer, Screens, Settings};

pub use zakuro_core::memory::Memory;
pub use zakuro_core::recompiled::Linked;

use crate::settings::Orientation;

/// what a program built on Zakuro shows over its game, worked out from the game's memory,
/// a line kept in a corner and a notice shown for a moment
/// a recompiled game can show what the game keeps hidden this way (its alignment, a timer) w/o drawing into the game's own screens
pub trait GameOverlay {
    /// called after each frame the game runs, w/ its memory
    fn frame(&mut self, memory: &mut Memory) -> OverlayText;
}

/// what a GameOverlay shows after a frame
#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct OverlayText {
    /// a line in the bottom right corner while it's some
    pub corner: Option<String>,
    /// a notice at the top for a moment, like a save state's
    pub notice: Option<String>,
}

/// runs the emulator like the command line says, on recompiled code linked into the program when there's some
pub fn run(linked: Option<Linked>) {
    run_with(linked, None)
}

/// runs the emulator like run does, w/ an overlay over the game
pub fn run_with(linked: Option<Linked>, overlay: Option<Box<dyn GameOverlay>>) {
    run_args(linked, overlay, std::env::args().skip(1));
}

/// Runs Zakuro with arguments provided by an embedding program.
pub fn run_args(linked: Option<Linked>, overlay: Option<Box<dyn GameOverlay>>, args: impl Iterator<Item = String>) {
    report::init();

    let options = match cli::parse(args) {
        Ok(options) => options,
        Err(message) => {
            eprintln!("zakuro: {message}");
            std::process::exit(2);
        }
    };
    let mut settings = Settings::load();
    i18n::set(&settings.menu_language);
    // the console's own number, made the first time and kept, it tells this one apart from others over local wireless
    if settings.console_id == 0 {
        use std::hash::{BuildHasher, Hasher};
        let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
        hasher.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |time| time.as_nanos()));
        settings.console_id = hasher.finish() | 1;
        settings.save();
    }

    let data_dir = options.data.clone().map(PathBuf::from).or_else(default_data_dir);
    if let Some(dir) = &data_dir {
        if zakuro_core::game_layout() {
            report::to_file(&dir.join("logs"));
        } else {
            report::to_file(dir);
            bring_saves(dir);
        }
    }

    let window_fixed = settings.window_size;
    let mut app = App {
        keyboard: Keyboard::new(settings.keys.clone()),
        gamepads: gamepad::Gamepads::new(settings.pad.clone()),
        scale: options.scale.unwrap_or(settings.scale).max(1),
        layout: settings.layout,
        arrangement: settings.layout.screens(),
        touch_hidden: false,
        screens_swapped: false,
        orientation: settings.orientation,
        top_shape: settings.top_shape,
        options,
        active: settings.clone(),
        settings,
        linked,
        overlay,
        overlay_corner: None,
        library: Library::new(data_dir.clone()),
        data_dir,
        game: None,
        menus: {
            let mut menus = Menus::default();
            menus.slot = 1;
            menus
        },
        jobs: Vec::new(),
        waiting: Vec::new(),
        download_compiler: false,
        gui: None,
        backend: None,
        window: None,
        audio: None,
        mouse_down: false,
        tilting_from: None,
        cursor: (0.0, 0.0),
        last_title_update: Instant::now(),
        next_frame: Instant::now(),
        skipped: 0,
        shown: 0,
        spent: Spent::default(),
        paused: false,
        fast_forward: FastForward::default(),
        fast_forwarding: false,
        focused: true,
        next_shown: Instant::now(),
        pacing_grid: None,
        stop: false,
        camera: None,
        microphone: None,
        blowing: std::sync::Arc::default(),
        room_server: None,
        room: None,
        dlp_guest: None,
        dlp_own: None,
        wireless_reboot: None,
        maximized_before_full_screen: false,
        resize_after_full_screen: false,
        window_fixed,
        textures_live: None,
        held_keys: Default::default(),
        pad_shortcuts_held: Vec::new(),
        combo_capture: Vec::new(),
        display_refresh: FRAME_TIME,
        nav: Default::default(),
        nav_waited: false,
    };

    if let Some(frames) = app.options.headless {
        app.start();
        if let Some(game) = &mut app.game {
            run_headless(&mut game.system, frames);
            if let Some(file) = app.options.state_save.clone() {
                // written beside it first, so a state cut short never replaces a whole one
                let partial = PathBuf::from(format!("{file}.new"));
                let saved = game.system.save_state().and_then(|bytes| {
                    std::fs::write(&partial, &bytes).and_then(|()| std::fs::rename(&partial, &file)).map_err(|error| error.to_string())
                });
                match saved {
                    Ok(()) => println!("zakuro: state saved"),
                    Err(error) => {
                        eprintln!("zakuro: state not saved, {error}");
                        std::process::exit(3);
                    }
                }
            }
        }
        return;
    }

    if let Some(folder) = app.settings.games.clone() {
        app.library.scan(&folder);
    }
    app.audio = if app.options.mute {
        None
    } else {
        audio::Audio::open(zakuro_core::AUDIO_SAMPLE_RATE).inspect_err(|error| log::warn!("no sound, {error}")).ok()
    };
    app.apply_volume();

    let event_loop = EventLoop::new().expect("create an event loop");
    event_loop.set_control_flow(ControlFlow::Poll);
    if let Err(error) = event_loop.run_app(&mut app) {
        eprintln!("zakuro: {error}");
    }
}

/// opens a folder in the system's file manager
fn show_folder(folder: &Path) {
    let program = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    match std::process::Command::new(program).arg(folder).spawn() {
        // waited for so it leaves nothing behind when it closes (no zombies here)
        Ok(mut child) => drop(std::thread::spawn(move || child.wait())),
        Err(error) => log::warn!("showing {}: {error}", folder.display()),
    }
}

/// the system's place for a program's data
fn default_data_dir() -> Option<PathBuf> {
    let var = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty()).map(PathBuf::from);
    let dir = if cfg!(windows) {
        var("APPDATA")
    } else if cfg!(target_os = "macos") {
        var("HOME").map(|home| home.join("Library/Application Support"))
    } else {
        var("XDG_DATA_HOME").or_else(|| var("HOME").map(|home| home.join(".local/share")))
    };
    dir.map(|dir| dir.join("zakuro"))
}

/// how long ago a state was saved, like a person would say it
/// local: when a state was saved, the date and time on this computer's clock
fn ago(time: std::time::SystemTime) -> String {
    // local: in the menus' language, the date the way it's written there
    let format = if i18n::current() == "ja" { "%Y/%m/%d %H:%M" } else { "%d/%m/%Y %H:%M" };
    i18n::trf("saved {when}", &[("when", &chrono::DateTime::<chrono::Local>::from(time).format(format).to_string())])
}

/// saves Zakuro kept in the cwd b4 it had a place for them, copied there the first time, the old ones stay as they were
fn bring_saves(data: &Path) {
    let (old, new) = (Path::new("user"), data.join("user"));
    if new.exists() || !old.is_dir() {
        return;
    }
    // a copy cut short is left under another name, and tried again
    let partial = data.join("user.copying");
    let copied = std::fs::remove_dir_all(&partial)
        .or_else(|error| if error.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(error) })
        .and_then(|()| copy_dir(old, &partial))
        .and_then(|()| std::fs::rename(&partial, &new));
    match copied {
        Ok(()) => log::info!("copied the saves in ./user to {}, the old ones stay as they were", new.display()),
        Err(error) => log::warn!("could not copy the saves in ./user to {}, {error}", new.display()),
    }
}

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

/// builds a System w/ no title loaded and both screens filled w/ a solid color,
/// to check the presentation path (framebuffer config => guest memory => window) apart from any title's boot
/// logic, and that the GPU starts, a packed release gets tried w/ it
fn paint_test_pattern(config: Config) -> System {
    use zakuro_core::memory::{MemoryRegion, MemoryState, Permission};

    let mut system = System::new(config);
    if system.config.hardware_renderer {
        match system.gpu.enable_hardware_renderer(system.config.resolution, system.config.device.clone(), None) {
            Ok(name) => log::info!("the 3D draws on {name}"),
            Err(error) => log::warn!("the 3D can't draw on the GPU, {error}"),
        }
    }

    // ABGR in memory for format 0 (Rgba8), red = 00 00 00 FF?
    let paint = |system: &mut System, screen: Screen, rgba: [u8; 4]| {
        let width = screen.width();
        let height = screen.height();
        let stride = height * 4;
        let size = stride * width;

        let block = system
            .memory
            .phys
            .allocate(MemoryRegion::Base, size)
            .expect("allocate test pattern framebuffer");

        let vaddr = zakuro_core::services::gsp::physical_to_virtual(system, block.addr);
        system.memory.map(
            vaddr,
            block.addr,
            size,
            Permission::READ | Permission::WRITE,
            MemoryState::Shared,
        );

        let mut pixel = [0u8; 4];
        pixel[3] = rgba[0]; // r
        pixel[2] = rgba[1]; // g
        pixel[1] = rgba[2]; // b
        pixel[0] = rgba[3]; // a
        let mut data = Vec::with_capacity(size as usize);
        for _ in 0..(size / 4) {
            data.extend_from_slice(&pixel);
        }
        system.memory.write_physical(block.addr, &data);

        let index = match screen {
            Screen::Top => 0,
            Screen::Bottom => 1,
        };
        system.set_framebuffer(index, 0, block.addr, block.addr, stride, 0);
    };

    paint(&mut system, Screen::Top, [220, 40, 40, 255]); // red
    paint(&mut system, Screen::Bottom, [40, 90, 220, 255]); // blue
    system
}

fn run_headless(system: &mut System, frames: u64) {
    let start = Instant::now();
    let mut outcome = FrameOutcome::Completed;
    let mut ran = 0;
    for _ in 0..frames {
        outcome = system.run_frame();
        ran += 1;
        if outcome != FrameOutcome::Completed {
            break;
        }
    }
    let elapsed = start.elapsed();
    println!("{outcome:?} after {ran} frames in {elapsed:.2?}");
    println!(
        "{:.1} MIPS, {}",
        system.cpu.cycles as f64 / elapsed.as_secs_f64() / 1e6,
        system.status_line()
    );
    if !system.fatal_errors.is_empty() {
        println!("fatal errors: {}", system.fatal_errors.join("; "));
    }
    for (thread, pc, hits) in system.hot_spots(10) {
        println!("  hot {thread:<8} 0x{pc:08X} {hits}");
    }
}

/// a game being played
struct Running {
    system: System,
    path: PathBuf,
    name: String,
    /// the inputs written down, ZAKURO_RECORD=file, for playing the run back
    recorder: Option<zakuro_core::replay::Recorder>,
    /// the inputs a recording wrote down, ZAKURO_REPLAY=file,
    /// played back in place of the keyboard's and the controllers', and the frames run
    replay: Option<zakuro_core::replay::Replay>,
    frame: u64,
    /// local: pictures the game showed since counting_since, for the frame rate
    /// (a screen refresh w/out a new one doesn't count: at 30 the screens still refresh 60 times a second)
    frames: u32,
    counting_since: Instant,
    fps: f32,
}

impl Running {
    fn new(system: System, path: PathBuf, name: String) -> Running {
        Running {
            system,
            path,
            name,
            recorder: None,
            replay: None,
            frame: 0,
            frames: 0,
            counting_since: Instant::now(),
            fps: 0.0,
        }
    }

    fn count_frame(&mut self) {
        self.frames += self.system.take_new_picture() as u32;
        let elapsed = self.counting_since.elapsed();
        if elapsed >= Duration::from_millis(500) {
            self.fps = self.frames as f32 / elapsed.as_secs_f32();
            self.frames = 0;
            self.counting_since = Instant::now();
        }
    }
}

struct App {
    options: cli::Options,
    /// the settings as the user left them, those get saved
    settings: Settings,
    /// the settings in force, what the running game has of its own over the general ones, which is all there is w/o a game
    active: Settings,
    linked: Option<Linked>,
    /// what the program built on Zakuro shows over the game, and the line it keeps in the corner now
    overlay: Option<Box<dyn GameOverlay>>,
    overlay_corner: Option<String>,
    data_dir: Option<PathBuf>,
    game: Option<Running>,
    library: Library,
    menus: Menus,
    jobs: Vec<Job>,
    /// the games waiting for their turn to recompile, the next one first
    waiting: Vec<Wanted>,
    /// the player said yes to downloading a compiler for the next recompile
    download_compiler: bool,
    gui: Option<Gui>,
    // backend must be declared (and so dropped) b4 window, Rust drops struct fields in declaration order,
    // and the GL surface's Drop calls eglDestroySurface,
    // which on Wayland does a protocol round trip against the window's wl_surface
    backend: Option<Backend>,
    window: Option<Window>,
    keyboard: Keyboard,
    gamepads: gamepad::Gamepads,
    audio: Option<audio::Audio>,
    /// the window's size, times the console's
    scale: u32,
    /// how the screens are arranged
    layout: Screens,
    /// local: the arrangement on screen, and whether the overlaid touch screen was put away
    arrangement: ScreenLayout,
    screens_swapped: bool,
    touch_hidden: bool,
    orientation: Orientation,
    /// how wide the top screen shows
    top_shape: settings::TopShape,
    /// the left button is down, and where the pointer is, in window pixels
    mouse_down: bool,
    /// where the pointer was when the right button went down, it tilts the console while held
    tilting_from: Option<(f32, f32)>,
    cursor: (f32, f32),
    last_title_update: Instant,
    /// when the next frame is due
    /// frames run to a schedule instead of one after another,
    /// so a slow one gets made up by the ones after it and the sound (made as the console runs) keeps up
    next_frame: Instant,
    /// frames in a row not shown while catching up
    skipped: u32,
    /// frames shown since the title was last updated
    shown: u32,
    /// how long emulating and showing frames took since the title was last updated, for the frame rate's log
    spent: Spent,
    /// stopped w/ F1, w/o the menu
    paused: bool,
    /// Session-only toggle shared by Tab and the controller.
    fast_forward: FastForward,
    /// whether the window is in front, for --focus-pad
    focused: bool,
    /// fast forward is active during gameplay
    fast_forwarding: bool,
    /// when fast forward shows its next frame, on a grid at the console's frame rate
    next_shown: Instant,
    pacing_grid: Option<(Duration, Duration)>,
    stop: bool,
    /// what the running game's cameras were given to see, to give them another only when the settings change it
    camera: Option<(CameraSource, Option<PathBuf>)>,
    /// what the running game's mic was given to hear, same way
    microphone: Option<MicrophoneSource>,
    /// set while the blowing key is held, the mic hears it
    blowing: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// the room this program holds open, and the one it's in
    room_server: Option<zakuro_core::room::Server>,
    room: Option<zakuro_core::room::Connection>,
    /// Download Play as a guest, while in a room w/ no game running
    dlp_guest: Option<zakuro_core::download_play::Guest>,
    /// the player's own copy of the child joined for, played instead of one sent
    dlp_own: Option<PathBuf>,
    /// the network the next game joins as it starts, the host's of a Download Play child
    wireless_reboot: Option<[u8; 16]>,
    /// the window was maximized when it went full screen, leaving full screen brings that back
    maximized_before_full_screen: bool,
    /// the layout or the scale changed while the window was full screen, which kept its size,
    /// so leaving full screen fits the window to them
    resize_after_full_screen: bool,
    /// local: the fixed window size last applied (Settings.window_size)
    window_fixed: Option<(u32, u32)>,
    /// local: is the running game's texture pack drawn, None till the settings first change it
    textures_live: Option<bool>,
    /// local: the keys held down, for the Controls tab's test line
    held_keys: std::collections::HashSet<KeyCode>,
    /// local: how often the monitor the window is on refreshes, frames come no faster than that
    display_refresh: Duration,
    /// local: the menus driven by a controller, and whether a binding was waiting at the last step
    nav: padnav::PadNav,
    nav_waited: bool,
    /// local: the controller shortcuts whose combination was held at the last step, to act on a new press once
    pad_shortcuts_held: Vec<settings::ShortcutAction>,
    /// local: a controller combination being taken for a shortcut: the buttons pressed so far, in order
    combo_capture: Vec<gilrs::Button>,
}

/// how long each step of the loop took, its mean and its longest
#[derive(Default)]
struct Spent {
    emulating: Times,
    showing: Times,
}

#[derive(Default)]
struct Times {
    total: Duration,
    longest: Duration,
    count: u32,
}

impl Times {
    fn add(&mut self, time: Duration) {
        self.total += time;
        self.longest = self.longest.max(time);
        self.count += 1;
    }
}

impl std::fmt::Display for Times {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mean = self.total.as_secs_f64() * 1e3 / self.count.max(1) as f64;
        write!(f, "{mean:.1} ms, at most {:.1}", self.longest.as_secs_f64() * 1e3)
    }
}

/// one 3DS frame, about 16.71 ms
const FRAME_TIME: Duration =
    Duration::from_nanos(zakuro_core::CYCLES_PER_FRAME * 1_000_000_000 / zakuro_core::kernel::thread::CPU_CLOCK_HZ);

/// local: how long the monitor the window is on takes to refresh, a 60th of a second when it doesn't say
fn display_refresh(window: &Window) -> Duration {
    window
        .current_monitor()
        .and_then(|monitor| monitor.refresh_rate_millihertz())
        .filter(|&millihertz| millihertz >= 20_000)
        .map_or(FRAME_TIME, |millihertz| Duration::from_nanos(1_000_000_000_000 / millihertz as u64))
}

/// Duration of one guest vblank interval at the console's clock.
fn frame_time(system: &System) -> Duration {
    Duration::from_nanos(system.cycles_per_frame() * 1_000_000_000 / zakuro_core::kernel::thread::CPU_CLOCK_HZ)
}

#[derive(Default)]
struct FastForward {
    enabled: bool,
    tab: bool,
    pad_held: bool,
}

impl FastForward {
    fn update(&mut self, playing: bool, pad_allowed: bool, held: bool) -> bool {
        // Track releases even in menus. Holding the shortcut through Resume must not toggle it.
        let pressed = held && !self.pad_held;
        self.pad_held = held;
        let tab = std::mem::take(&mut self.tab);
        if playing && (tab || (pad_allowed && pressed)) {
            self.enabled = !self.enabled;
        }
        playing && self.enabled
    }

    fn limit(&self, percent: u32, cli_multiplier: Option<u32>) -> u64 {
        cli_multiplier.map_or(u64::from(percent.max(100)), |n| u64::from(n) * 100)
    }
}

fn fast_forward_interval(percent: u64, frame: Duration) -> Duration {
    Duration::from_nanos((frame.as_nanos() * 100 / u128::from(percent.max(100))).max(1) as u64)
}

#[cfg(test)]
mod fast_forward_tests {
    use super::*;

    #[test]
    fn toggle_is_shared_and_does_not_repeat() {
        let mut ff = FastForward::default();
        assert!(!ff.update(true, true, false));
        ff.tab = true;
        assert!(ff.update(true, true, false));
        assert!(ff.update(true, true, false));
        assert!(!ff.update(true, true, true));
        assert!(!ff.update(true, true, true));
        assert!(!ff.update(true, true, false));
        assert!(ff.update(true, true, true));
        assert!(!ff.update(false, true, false));
        assert!(!ff.update(false, true, true));
        assert!(ff.update(true, true, true));
        ff.tab = true;
        assert!(!ff.update(true, true, false));
        assert!(!ff.update(true, false, true));
        assert!(!ff.update(true, true, true));
    }

    #[test]
    fn percent_defaults_persists_and_supports_fractional_multipliers() {
        let mut settings: Settings = toml::from_str("fullscreen = false").unwrap();
        assert_eq!(settings.fast_forward_percent, 200);
        settings.fast_forward_percent = 175;
        let saved = toml::to_string(&settings).unwrap();
        assert_eq!(toml::from_str::<Settings>(&saved).unwrap().fast_forward_percent, 175);
        assert_eq!(fast_forward_interval(200, FRAME_TIME), FRAME_TIME / 2);
        assert_eq!(fast_forward_interval(175, FRAME_TIME), FRAME_TIME * 4 / 7);
        assert_eq!(fast_forward_interval(200, FRAME_TIME * 4 / 5), FRAME_TIME * 2 / 5);
        assert_eq!(fast_forward_interval(0, FRAME_TIME), FRAME_TIME);
        assert_eq!(FastForward::default().limit(175, Some(3)), 300);
    }
}

/// how far behind the schedule may fall b4 it starts over instead of running fast to catch up, after a pause say
const CATCH_UP_LIMIT: Duration = Duration::from_millis(200);
/// frames that may go unshown in a row while catching up
const MAX_SKIPPED: u32 = 4;

/// does a frame go unshown, the game running behind the schedule w/ a presenter that waits for the display,
/// and fewer than MAX_SKIPPED unshown b4 it
fn skips_showing(playing: bool, behind: bool, waits: bool, skipped: u32) -> bool {
    playing && behind && waits && skipped < MAX_SKIPPED
}

/// what the player is told when the 3D can't be drawn on the GPU
const GPU_FALLBACK: &str = "The 3D can't be drawn on the GPU, as Vulkan isn't working on this computer, so it's drawn in software. \
Games run much slower that way, and texture packs are left out. Updating the graphics driver usually fixes it; the log says \
what went wrong. To draw in software without this message, turn off \"Draw the 3D on the GPU\" in Settings, Graphics.";

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }

        let size = self.window_size();
        let title = std::env::var("ZAKURO_WINDOW_TITLE").unwrap_or_else(|_| "Zakuro".to_owned());
        let mut attributes = Window::default_attributes().with_title(title).with_inner_size(size);
        if let Some((x, y)) = self.options.at {
            attributes = attributes.with_position(winit::dpi::PhysicalPosition::new(x, y));
        } else if let Some((x, y)) = self.settings.window_position.filter(|_| self.settings.remember_position) {
            // local: where it was, when that's still on one of the screens
            let on_screen = event_loop.available_monitors().any(|monitor| {
                let (at, size) = (monitor.position(), monitor.size());
                (at.x..at.x + size.width as i32).contains(&(x + 40)) && (at.y..at.y + size.height as i32).contains(&(y + 20))
            });
            if on_screen {
                attributes = attributes.with_position(winit::dpi::PhysicalPosition::new(x, y));
            }
        }
        let renderer = self.options.renderer.unwrap_or(match self.settings.renderer {
            Renderer::Vulkan => RendererKind::Vulkan,
            Renderer::OpenGl => RendererKind::OpenGl,
        });

        let backend = Backend::create(event_loop, attributes.clone(), renderer).or_else(|error| {
            if renderer != RendererKind::Vulkan {
                return Err(error);
            }
            // a machine w/o a working Vulkan driver still gets a window
            log::warn!("could not start the Vulkan backend, {error}, presenting with OpenGL instead");
            Backend::create(event_loop, attributes, RendererKind::OpenGl)
        });
        match backend {
            Ok((window, mut backend)) => {
                self.display_refresh = display_refresh(&window);
                log::info!("presenting with the {} backend", backend.name());
                backend.set_layout(self.arrangement);
                backend.set_orientation(self.orientation.screen_orientation());
                backend.set_top_width(self.active.top_shape.width());
                backend.set_scaling(self.active.filter.screens(), self.active.integer_scale);
                backend.set_stereo(self.active.stereo());
                // local
                backend.set_vsync(self.settings.vsync, self.settings.vsync_classic);
                self.gui = Some(Gui::new(&window));
                self.window = Some(window);
                self.backend = Some(backend);
                if self.options.fullscreen || self.settings.fullscreen {
                    self.toggle_fullscreen();
                }
                self.apply_dump();
                // the game the command line names starts on the device the presenter may lend the renderer, once there's one
                self.start();
            }
            Err(error) => {
                eprintln!("zakuro: could not start the {renderer:?} backend: {error}");
                event_loop.exit();
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        // Tab is fast forward while a game runs, not a key for moving the UI's focus around
        // local: the fast forward shortcut's key (Tab by default)
        let ff_key = self.settings.shortcuts.fast_forward.key;
        let (tab, repeat) = match &event {
            WindowEvent::KeyboardInput { event, .. } => (ff_key.is_some_and(|key| event.physical_key == PhysicalKey::Code(key)), event.repeat),
            _ => (false, false),
        };
        let in_game = self.game.as_ref().is_some_and(|game| game.system.keyboard_request().is_none())
            && !self.menus.over_game();
        // a Tab held down keeps repeating over a message too
        let withheld = tab && (in_game || (repeat && self.game.is_some()));
        // local: a key that a binding waits for goes to the binding alone, Enter or Space would click the button again
        let withheld = withheld
            || (matches!(event, WindowEvent::KeyboardInput { .. })
                && (self.menus.rebinding.is_some() || self.menus.rebinding_pad.is_some() || self.menus.rebinding_shortcut.is_some()));
        let consumed = match (&mut self.gui, &self.window) {
            (Some(gui), Some(window)) if !withheld => gui.event(window, &event),
            _ => false,
        };
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            // local: on another monitor, its refresh
            WindowEvent::Moved(_) => {
                if let Some(window) = &self.window {
                    self.display_refresh = display_refresh(window);
                }
            }
            // keys let go while another window has the keyboard never come
            WindowEvent::Focused(true) => self.focused = true,
            WindowEvent::Focused(false) => {
                self.focused = false;
                self.fast_forward.tab = false;
                self.blow(false);
                self.keyboard.release();
            }
            WindowEvent::Resized(size) => {
                if let Some(backend) = &mut self.backend {
                    backend.resize(size.width, size.height);
                }
            }
            WindowEvent::KeyboardInput { ref event, is_synthetic: true, .. }
                if ff_key.is_some_and(|key| event.physical_key == PhysicalKey::Code(key) && !self.settings.keys.binds(key)) => {}
            WindowEvent::KeyboardInput { event, .. } => self.key(event, consumed),
            WindowEvent::MouseInput { state, button, .. } => {
                if button == MouseButton::Left {
                    self.mouse_down = state == ElementState::Pressed && !self.pointer_taken(consumed);
                    self.touch();
                }
                if button == MouseButton::Right {
                    let pressed = state == ElementState::Pressed && !self.pointer_taken(consumed);
                    self.tilting_from = pressed.then_some(self.cursor);
                    self.tilt();
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = (position.x as f32, position.y as f32);
                self.touch();
                self.tilt();
            }
            WindowEvent::RedrawRequested => self.step(event_loop),
            _ => {}
        }
    }

    /// local: the window's place, kept for the next start when Display > Remember window position is on
    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        let Some(window) = &self.window else { return };
        if !self.settings.remember_position || window.fullscreen().is_some() || window.is_maximized() {
            return;
        }
        if let Ok(at) = window.outer_position() {
            self.settings.window_position = Some((at.x, at.y));
            self.settings.save();
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }
}

impl App {
    /// the id of the running game, none w/o one or w/ the test pattern
    fn program_id(&self) -> Option<u64> {
        Some(self.game.as_ref()?.system.title.as_ref()?.program_id())
    }

    /// the console's settings for a game, from the command line and the settings it plays w/
    fn config(&self, settings: &Settings) -> Config {
        let interpret = self.options.interpreter || !settings.recompiled;
        Config {
            new3ds: self.options.new3ds,
            data_dir: self.data_dir.clone(),
            language: settings.language.code(),
            recompiled: self.options.recompiled.clone().filter(|_| !interpret).map(Into::into),
            linked: self.linked.filter(|_| !interpret),
            find_recompiled: !interpret,
            hardware_renderer: self.options.hardware_rasterizer.unwrap_or(settings.hardware_rasterizer),
            texture_packs: settings.texture_packs,
            interpolate: settings.frame_interpolation,
            enhancements: settings
                .enhancements
                .iter()
                .filter_map(|(id, names)| Some((u64::from_str_radix(id, 16).ok()?, names.clone())))
                .collect(),
            resolution: settings.resolution,
            device: self.backend.as_ref().and_then(Backend::shared_device),
            username: self.nickname(),
            console_id: settings.console_id,
            slider_3d: settings.slider_3d(),
            ..Config::default()
        }
    }

    /// starts what the command line asks for, the test pattern or a game
    fn start(&mut self) {
        if self.options.test_pattern {
            // the test pattern has no CPU program to run, paused keeps just presenting what's there
            let system = paint_test_pattern(self.config(&self.settings));
            self.game = Some(Running::new(system, PathBuf::new(), "test pattern".to_owned()));
            self.paused = true;
        } else if let Some(rom) = self.options.rom.clone() {
            if let Err(error) = self.play(Path::new(&rom)) {
                eprintln!("zakuro: {error}");
                std::process::exit(1);
            }
            if let (Some(file), Some(game)) = (self.options.state_load.clone(), &mut self.game) {
                // a state that doesn't load leaves the game booting as usual
                match std::fs::read(&file).map_err(|error| error.to_string()).and_then(|bytes| game.system.load_state(&bytes)) {
                    Ok(()) => println!("zakuro: state loaded"),
                    Err(error) => println!("zakuro: state not loaded, {error}"),
                }
            }
        }
        if self.options.profile {
            if let Some(game) = &mut self.game {
                game.system.enable_profiler();
            }
        }
    }

    /// starts the game at path in place of any other, w/ what it has of its own in the settings
    fn play(&mut self, path: &Path) -> Result<(), String> {
        // the old game and what it holds on the GPU go first, its sound too, and the overlay's line about it
        self.game = None;
        self.apply_dump();
        self.overlay_corner = None;
        if let Some(audio) = &self.audio {
            audio.clear();
        }
        // a Download Play guest goes with the game
        self.dlp_guest = None;
        // one from the command line isn't in the library (or not yet),
        // and a Download Play child listed apart from its game is there w/ no id
        let known = self.library.games.iter().find(|game| game.path == path && game.problem.is_none()).map(|game| game.program_id);
        let program_id = known.or_else(|| Some(zakuro_fs::Title::load(path).ok()?.program_id()));
        self.active = self.settings.for_game(program_id);
        let started = self.start_game(path);
        if started.is_err() {
            self.active = self.settings.clone();
        }
        self.apply_layout();
        started
    }

    /// loads the game at path, the settings in force are for it
    fn start_game(&mut self, path: &Path) -> Result<(), String> {
        let mut config = self.config(&self.active);
        config.wireless_reboot = self.wireless_reboot.take();
        // the update, DLC and Download Play child found w/ the game in the library
        if let Some(game) = self.library.games.iter().find(|game| game.path == path) {
            config.update = game.update.as_ref().map(|update| update.path.clone());
            config.dlc = game.dlc.iter().map(|dlc| dlc.path.clone()).collect();
            config.dlp_child = game.dlp_child.as_ref().map(|child| child.path.clone());
        } else if let Some((update, dlc, dlp_child)) = library::addons_beside(path) {
            // one from the command line starts b4 the library's scan is in, or isn't in its folder, what's next to it goes w/ it
            config.update = update.map(|update| update.path);
            config.dlc = dlc.into_iter().map(|dlc| dlc.path).collect();
            config.dlp_child = dlp_child.map(|child| child.path);
        }
        // a recording starts the clock at a known time, for playing it back
        let record = std::env::var_os("ZAKURO_RECORD").map(PathBuf::from);
        let clock = zakuro_core::memory::config::host_clock();
        if record.is_some() {
            config.clock = Some(clock);
        }
        // and plays back from the clock it was made at
        let replay = match std::env::var_os("ZAKURO_REPLAY").map(PathBuf::from) {
            Some(file) => {
                let replay = zakuro_core::replay::Replay::open(&file).map_err(|error| format!("could not read {}, {error}", file.display()))?;
                log::info!("playing back the inputs in {}", file.display());
                config.clock = Some(replay.clock());
                Some(replay)
            }
            None => None,
        };
        let mut system = loader::load(path, config).map_err(|error| format!("could not open {}, {error}", path.display()))?;
        if let Some((title, profile)) = system.title.as_ref().zip(system.game_profile()) {
            let fps = self.settings.frame_rate_for(title.program_id(), profile);
            system.set_frame_rate(Some(fps));
        }
        let outdated = system.recompiled.as_ref().is_some_and(|code| code.outdated());
        // the settings ask for the 3D on the GPU but Vulkan didn't start, only the log said so while the game ran slow
        let in_software = system.config.hardware_renderer && !system.gpu.draws_on_gpu();
        let name = self
            .library
            .games
            .iter()
            .find(|game| game.path == path)
            .map(|game| game.name.clone())
            .or_else(|| Some(library::Smdh::parse(system.title.as_ref()?.exefs_file("icon")?)?.name).filter(|name| !name.is_empty()))
            .or_else(|| path.file_stem().map(|stem| stem.to_string_lossy().into_owned()))
            .unwrap_or_default();
        let mut game = Running::new(system, path.to_owned(), name);
        game.replay = replay;
        if let Some(record) = record {
            match zakuro_core::replay::Recorder::create(&record, clock) {
                Ok(recorder) => {
                    log::info!("recording the inputs to {}", record.display());
                    game.recorder = Some(recorder);
                }
                Err(error) => log::warn!("could not record to {}, {error}", record.display()),
            }
        }
        // both can be true, and the GPU's is what explains a slow game
        let notes: Vec<String> = [
            in_software.then(|| GPU_FALLBACK.to_owned()),
            outdated.then(|| {
                format!(
                    "{} was recompiled by an older version of Zakuro. Recompile it again from the library to get the newest improvements.",
                    game.name
                )
            }),
        ]
        .into_iter()
        .flatten()
        .collect();
        if !notes.is_empty() {
            self.menus.message = Some(notes.join("\n\n"));
        }
        self.fast_forward = FastForward::default();
        self.game = Some(game);
        zakuro_core::recompiled::set_clock(self.settings.cpu_clock);
        self.textures_live = None;
        self.apply_dump();
        // the new game's cameras see what the settings say, and it plays in the room the player's in
        self.camera = None;
        self.apply_camera();
        self.microphone = None;
        self.apply_microphone();
        self.link_room();
        // nothing left open holds the game back
        self.menus.menu_open = false;
        self.menus.settings_open = false;
        self.menus.game_settings = None;
        self.keyboard.release();
        self.paused = false;
        self.next_frame = Instant::now();
        self.next_shown = self.next_frame;
        self.pacing_grid = None;
        Ok(())
    }

    fn back_to_library(&mut self) {
        self.game = None;
        self.apply_dump();
        self.overlay_corner = None;
        if let Some(room) = &self.room {
            room.playing("");
        }
        if let Some(audio) = &self.audio {
            audio.clear();
        }
        self.menus.menu_open = false;
        self.keyboard.release();
        // what the game had of its own goes w/ it
        self.active = self.settings.clone();
        self.apply_layout();
    }

    /// arranges the screens another way, for the running game alone when it has an arrangement of its own
    fn set_layout(&mut self, layout: Screens) {
        let own = self.program_id().and_then(|id| self.settings.per_game.get_mut(&settings::game_key(id)));
        match own.filter(|own| own.layout.is_some()) {
            Some(own) => own.layout = Some(layout),
            None => self.settings.layout = layout,
        }
        self.settings.save();
        self.active = self.settings.for_game(self.program_id());
        self.apply_layout();
    }

    fn key(&mut self, event: KeyEvent, consumed: bool) {
        let pressed = event.state == ElementState::Pressed;
        let PhysicalKey::Code(code) = event.physical_key else { return };
        if pressed {
            self.held_keys.insert(code);
        } else {
            self.held_keys.remove(&code);
        }
        // Escape leaves a controller binding waiting for a button as it was
        if pressed && code == KeyCode::Escape && self.menus.rebinding_pad.take().is_some() {
            return;
        }
        // local: a shortcut waiting for a key takes it, or for a controller combination; Escape leaves it as it was
        if let (true, Some((index, pad))) = (pressed, self.menus.rebinding_shortcut) {
            if pad && code != KeyCode::Escape {
                return;
            }
            self.menus.rebinding_shortcut = None;
            self.combo_capture.clear();
            if code != KeyCode::Escape {
                let action = settings::ShortcutAction::ALL[index];
                self.settings.shortcuts.set_key(action, Some(code));
                self.apply_settings();
            }
            return;
        }
        // a binding waiting for a key takes it, Escape leaves it as it was
        if let (true, Some(index)) = (pressed, self.menus.rebinding) {
            self.menus.rebinding = None;
            if code != KeyCode::Escape {
                if let Some((_, key)) = self.settings.keys.all_mut().into_iter().nth(index) {
                    *key = code;
                }
                self.apply_settings();
            }
            return;
        }
        let shortcut = self.settings.shortcuts.for_key(code);
        if shortcut == Some(settings::ShortcutAction::FastForward) && pressed && !event.repeat && !self.settings.keys.binds(code)
            && !self.menus.over_game() && !self.menus.cheats_open && !self.paused
            && self.game.as_ref().is_some_and(|g| g.system.keyboard_request().is_none())
        {
            self.fast_forward.tab = !self.fast_forward.tab;
        }
        if pressed && !event.repeat {
            match code {
                KeyCode::Escape if self.game.is_some() => {
                    // local: Esc closes the settings or the cheats first, back to the menu
                    if self.menus.settings_open || self.menus.cheats_open {
                        self.menus.settings_open = false;
                        self.menus.cheats_open = false;
                        self.menus.rebinding = None;
                        self.menus.rebinding_pad = None;
                        self.menus.rebinding_shortcut = None;
                    } else {
                        self.menus.menu_open = !self.menus.menu_open;
                    }
                    self.keyboard.release();
                    return;
                }
                _ => {}
            }
            // local: the shortcuts (Settings > Shortcuts), F1 to F11 by default
            if let Some(action) = shortcut {
                if self.run_shortcut(action) {
                    return;
                }
            }
        }
        // local: w/ no menu over the game nothing of the UI takes keys, so a widget the mouse last clicked
        // can't keep Enter (Start) or Backspace (Select) from the game
        let to_game = self.game.as_ref().is_some_and(|game| game.system.keyboard_request().is_none())
            && !self.menus.over_game()
            && !self.menus.cheats_open;
        let _ = consumed;
        // blowing into the mic while M is held
        if shortcut == Some(settings::ShortcutAction::Blow) && !event.repeat && !self.settings.keys.binds(code) && (to_game || !pressed) {
            self.blow(pressed);
        }
        // letting go always gets thru, so no button stays held
        if to_game || !pressed {
            self.keyboard.key(event.physical_key, pressed);
        }
    }

    /// takes in the controllers' buttons, a binding waiting for one takes it, and Home opens and closes the menu over the game
    fn poll_gamepads(&mut self) {
        for (button, number) in self.gamepads.poll() {
            if let Some(index) = self.menus.rebinding_pad.take() {
                let pad = &mut self.settings.pad;
                let mut named = None;
                if let Some((name, bound)) = pad.all_mut().into_iter().nth(index) {
                    *bound = button;
                    named = Some(name);
                }
                if let Some(name) = named {
                    // local: a button the system has no name for is kept by its number
                    match number {
                        Some(number) => pad.raw.insert(name.to_owned(), number),
                        None => pad.raw.remove(name),
                    };
                    let shown = number.map_or_else(|| gamepad::button_name(button).to_owned(), |number| i18n::trf("Button {n}", &[("n", &number.to_string())]));
                    self.menus.toast = Some((i18n::trf("{name} set to {shown}", &[("name", i18n::tr(name)), ("shown", &shown)]), Instant::now()));
                }
                self.apply_settings();
            }
        }
        self.pad_shortcuts();
        self.menu_navigation();
    }

    /// local: the menus by controller, see padnav
    fn menu_navigation(&mut self) {
        use padnav::Press;
        let state = self.gamepads.apply(Default::default());
        let held = padnav::held(&state);
        // (a press that a waiting binding took is not the menu's too)
        let waiting = self.menus.rebinding_pad.is_some() || self.menus.rebinding_shortcut.is_some() || self.menus.rebinding.is_some();
        let waited = std::mem::replace(&mut self.nav_waited, waiting);
        let mut presses = self.nav.step(held, Instant::now());
        if self.settings.pad_swap_confirm {
            presses.iter_mut().for_each(|press| *press = press.swapped());
        }
        let typing = self.game.as_ref().is_some_and(|game| game.system.keyboard_request().is_some());
        if !(self.menus.takes_pad() || typing || self.game.is_none()) {
            return;
        }
        self.nav.keep(state.buttons);
        if waiting || waited || (self.options.focus_pad && !self.focused) {
            return;
        }
        let Some(gui) = &mut self.gui else { return };
        for press in presses {
            match press {
                Press::Up => gui.pad_key(egui::Key::ArrowUp),
                Press::Down => gui.pad_key(egui::Key::ArrowDown),
                Press::Left => gui.pad_key(egui::Key::ArrowLeft),
                Press::Right => gui.pad_key(egui::Key::ArrowRight),
                Press::Confirm => gui.pad_key(egui::Key::Enter),
                // an open list closes first
                Press::Back if egui::Popup::is_any_open(&gui.ctx) => egui::Popup::close_all(&gui.ctx),
                Press::Back => self.menus.back(),
                Press::PreviousTab | Press::NextTab if self.menus.settings_open => {
                    let step = if press == Press::NextTab { 1 } else { menus::SETTINGS_TABS - 1 };
                    self.menus.tab = (self.menus.tab + step) % menus::SETTINGS_TABS;
                    egui::Popup::close_all(&gui.ctx);
                    gui.ctx.memory_mut(|memory| {
                        if let Some(id) = memory.focused() {
                            memory.surrender_focus(id);
                        }
                    });
                }
                Press::PreviousTab | Press::NextTab => {}
            }
        }
    }

    /// local: the controller shortcuts: each acts once when its whole combination (one or two buttons) comes to be held,
    /// fast forward and blowing too, see step; a combination being taken for a shortcut gets the buttons instead
    fn pad_shortcuts(&mut self) {
        use settings::ShortcutAction;
        let held = self.gamepads.held();
        if let Some((index, true)) = self.menus.rebinding_shortcut {
            // the buttons in the order they were pressed, taken once all are let go, at most two
            for &button in &held {
                if !self.combo_capture.contains(&button) {
                    self.combo_capture.push(button);
                }
            }
            if held.is_empty() && !self.combo_capture.is_empty() {
                let combo: Vec<gilrs::Button> = std::mem::take(&mut self.combo_capture).into_iter().take(2).collect();
                self.menus.rebinding_shortcut = None;
                let action = ShortcutAction::ALL[index];
                self.menus.toast = Some((i18n::trf("{name} set to {shown}", &[("name", i18n::tr(action.name())), ("shown", &gamepad::combo_name(&combo))]), Instant::now()));
                self.settings.shortcuts.set_pad(action, combo);
                self.apply_settings();
            }
            self.pad_shortcuts_held = ShortcutAction::ALL.to_vec();
            self.gamepads.suppress(Vec::new());
            return;
        }
        let shortcuts = self.settings.shortcuts.clone();
        let now: Vec<ShortcutAction> = ShortcutAction::ALL
            .into_iter()
            .filter(|&action| {
                let pad = &shortcuts.get(action).pad;
                !pad.is_empty() && pad.iter().all(|button| held.contains(button))
            })
            .collect();
        // a two button combination wins over a shortcut on one of its buttons
        let now: Vec<ShortcutAction> = now
            .iter()
            .copied()
            .filter(|&action| {
                let pad = &shortcuts.get(action).pad;
                pad.len() == 2 || !now.iter().any(|&other| shortcuts.get(other).pad.len() == 2 && shortcuts.get(other).pad.contains(&pad[0]))
            })
            .collect();
        // the buttons of a combination held go to it, not to the game
        let suppressed: Vec<gilrs::Button> = now.iter().flat_map(|&action| shortcuts.get(action).pad.clone()).collect();
        self.gamepads.suppress(suppressed);
        let new: Vec<ShortcutAction> = now.iter().copied().filter(|action| !self.pad_shortcuts_held.contains(action)).collect();
        // blowing while the combination's held, letting go stops it (the key's own blowing is left alone)
        let blowing = now.contains(&ShortcutAction::Blow);
        if blowing != self.pad_shortcuts_held.contains(&ShortcutAction::Blow) {
            self.blow(blowing && self.game.is_some());
        }
        self.pad_shortcuts_held = now;
        for action in new {
            if !matches!(action, ShortcutAction::FastForward | ShortcutAction::Blow) {
                self.run_shortcut(action);
            }
        }
    }

    /// local: does what a shortcut is for, the keyboard's or a controller's; true when the key goes no further
    fn run_shortcut(&mut self, action: settings::ShortcutAction) -> bool {
        use settings::ShortcutAction;
        match action {
            ShortcutAction::Menu if self.game.is_some() => {
                if self.menus.settings_open || self.menus.cheats_open {
                    self.menus.settings_open = false;
                    self.menus.cheats_open = false;
                    self.menus.rebinding = None;
                    self.menus.rebinding_pad = None;
                    self.menus.rebinding_shortcut = None;
                } else {
                    self.menus.menu_open = !self.menus.menu_open;
                }
                self.keyboard.release();
                return true;
            }
            ShortcutAction::SaveState if self.game.is_some() => self.save_state(),
            ShortcutAction::NextSlot if self.game.is_some() => {
                self.menus.slot = self.menus.slot % 9 + 1;
                let when = self.state_path(self.menus.slot).and_then(|path| std::fs::metadata(path).ok()?.modified().ok()).map(ago);
                let when = when.unwrap_or_else(|| i18n::tr("empty").to_owned());
                self.menus.toast = Some((i18n::trf("Save slot {n}  ·  {when}", &[("n", &self.menus.slot.to_string()), ("when", &when)]), Instant::now()));
            }
            ShortcutAction::LoadState if self.game.is_some() => self.load_state(),
            ShortcutAction::Textures if self.game.is_some() => {
                let requested = !self.active.texture_packs;
                let own = self.program_id().and_then(|id| self.settings.per_game.get_mut(&settings::game_key(id)));
                match own.filter(|own| own.texture_packs.is_some()) {
                    Some(own) => own.texture_packs = Some(requested),
                    None => self.settings.texture_packs = requested,
                }
                self.apply_settings();
                let shown = self.textures_live == Some(true);
                let draws_on_gpu = self.game.as_ref().is_some_and(|game| game.system.gpu.draws_on_gpu());
                let text = match (requested, shown) {
                    (false, _) => "Custom textures off",
                    (true, true) => "Custom textures on",
                    (true, false) if !draws_on_gpu => "Custom textures need the 3D drawn on the GPU",
                    (true, false) => "Custom textures on, but there is no pack in the textures folder",
                };
                self.menus.toast = Some((i18n::tr(text).to_owned(), Instant::now()));
            }
            ShortcutAction::Layout => {
                self.touch_hidden = false;
                self.screens_swapped = false;
                self.set_layout(self.active.layout.next());
            }
            ShortcutAction::OtherScreen => {
                let other = self.active.layout.other_screen();
                if other != self.active.layout {
                    self.set_layout(other);
                }
            }
            // local: saving the game's textures, on and off while playing
            ShortcutAction::TextureDump if self.game.is_some() => {
                self.settings.dump_textures = !self.settings.dump_textures;
                self.apply_settings();
                let text = if self.settings.dump_textures { "Texture dump on" } else { "Texture dump off" };
                self.menus.toast = Some((i18n::tr(text).to_owned(), Instant::now()));
            }
            ShortcutAction::Fullscreen => self.toggle_fullscreen(),
            // which of the two is the big one, in the overlaid layout
            ShortcutAction::SwapScreens => {
                if self.active.layout == Screens::Overlay {
                    self.screens_swapped = !self.screens_swapped;
                    self.apply_layout();
                    self.touch();
                } else {
                    let text = "Pick the touch screen over the top one with the layout shortcut";
                    self.menus.toast = Some((i18n::tr(text).to_owned(), Instant::now()));
                }
            }
            // from the top screen alone it brings the overlay up, over it it hides and shows
            ShortcutAction::ToggleTouch if self.game.is_some() => match self.active.layout {
                Screens::Overlay => {
                    self.touch_hidden = !self.touch_hidden;
                    self.apply_layout();
                    self.touch();
                }
                Screens::TopOnly => {
                    self.touch_hidden = false;
                    self.set_layout(Screens::Overlay);
                }
                _ => self.menus.toast = Some((i18n::tr("Pick the touch screen over the top one with the layout shortcut").to_owned(), Instant::now())),
            },
            _ => {}
        }
        false
    }

    /// is the pointer busy w/ something other than the game
    fn pointer_taken(&self, consumed: bool) -> bool {
        consumed || self.game.is_none() || self.menus.menu_open || self.gui.as_ref().is_some_and(Gui::wants_pointer)
    }

    /// touches the bottom screen while the button is down over it
    fn touch(&mut self) {
        let Some(window) = &self.window else { return };
        let size = window.inner_size();
        let (top, bottom) = layout(size.width, size.height, self.arrangement, self.orientation.screen_orientation(), self.top_shape.width(), self.active.integer_scale);
        // w/ the top screen alone there's nothing to touch
        let Some(bottom) = bottom else {
            self.keyboard.touch(None);
            return;
        };
        let x = self.cursor.0 - bottom.x;
        let y = self.cursor.1 - bottom.y;
        let covered = matches!(self.arrangement, ScreenLayout::Overlay { swapped: true, .. })
            && top.is_some_and(|top| (top.x..top.x + top.width).contains(&self.cursor.0) && (top.y..top.y + top.height).contains(&self.cursor.1));
        let inside = !covered && x >= 0.0 && y >= 0.0 && x < bottom.width && y < bottom.height;
        self.keyboard.touch((self.mouse_down && inside).then(|| {
            let (u, v) = (x / bottom.width, y / bottom.height);
            let (u, v) = match self.orientation {
                Orientation::North => (u, v),
                Orientation::East => (v, 1.0 - u),
                Orientation::South => (1.0 - u, 1.0 - v),
                Orientation::West => (1.0 - v, u),
            };
            (((u * 320.0) as u16).min(319), ((v * 240.0) as u16).min(239))
        }));
    }

    /// tilts the console while the right button's held, toward where the pointer went and by how far,
    /// like Citra's motion emulation, which titles were tried w/, letting go stands it upright again
    fn tilt(&mut self) {
        // radians a pixel, and the furthest it goes, a quarter turn
        const PER_PIXEL: f32 = 0.01;
        let tilt = match (self.tilting_from, &self.window) {
            (Some((x, y)), Some(window)) => {
                let scale = window.scale_factor() as f32;
                let (dx, dy) = ((self.cursor.0 - x) / scale, (self.cursor.1 - y) / scale);
                let distance = dx.hypot(dy);
                let angle = (distance * PER_PIXEL).min(std::f32::consts::FRAC_PI_2);
                if distance > 0.0 { [dx / distance * angle, dy / distance * angle] } else { [0.0; 2] }
            }
            _ => [0.0; 2],
        };
        self.keyboard.tilt(tilt);
    }

    fn toggle_fullscreen(&mut self) {
        if let Some(window) = &self.window {
            let full = window.fullscreen().is_some();
            if !full {
                self.maximized_before_full_screen = window.is_maximized();
                self.resize_after_full_screen = false;
            }
            window.set_fullscreen((!full).then_some(Fullscreen::Borderless(None)));
            // local: F11 and the menu's Fullscreen keep the settings' Window size in step
            if self.settings.fullscreen == full {
                self.settings.fullscreen = !full;
                self.settings.save();
            }
            // the layout may have changed meanwhile, full screen kept the window's size thru it
            // a window maximized b4 comes back maximized, resizing it would take it out of that
            if full && self.resize_after_full_screen && !self.maximized_before_full_screen {
                let _ = window.request_inner_size(self.window_size());
            }
        }
    }

    fn apply_volume(&self) {
        if let Some(audio) = &self.audio {
            audio.set_volume(if self.settings.mute { 0.0 } else { self.settings.volume });
        }
    }

    /// saves the settings and puts to use what can change right away
    fn apply_settings(&mut self) {
        self.settings.save();
        self.active = self.settings.for_game(self.program_id());
        zakuro_core::recompiled::set_clock(self.settings.cpu_clock);
        if let Some(game) = &mut self.game {
            if let Some((title, profile)) = game.system.title.as_ref().zip(game.system.game_profile()) {
                let fps = self.settings.frame_rate_for(title.program_id(), profile);
                let old_cycles = game.system.cycles_per_frame();
                game.system.set_frame_rate(Some(fps));
                if old_cycles != game.system.cycles_per_frame() {
                    self.next_frame = Instant::now();
                    self.next_shown = self.next_frame;
                    self.pacing_grid = None;
                }
            }
            // local: the internal resolution changes right away, no reset
            game.system.set_resolution(self.active.resolution);
            if game.system.gpu.interpolates() != self.active.frame_interpolation {
                let on = game.system.set_interpolation(self.active.frame_interpolation);
                log::info!("frame interpolation {}", if on { "on" } else { "off" });
            }
            // games read the 3D slider every frame
            let slider = self.active.slider_3d();
            if game.system.config.slider_3d != slider {
                game.system.set_slider_3d(slider);
            }
        }
        self.apply_camera();
        self.apply_microphone();
        self.keyboard.set_keys(self.settings.keys.clone());
        self.gamepads.set_buttons(self.settings.pad.clone());
        self.apply_volume();
        self.apply_layout();
        self.apply_window();
        self.apply_dump();
        self.apply_textures();
    }

    /// local: the running game's texture pack on or off, read again from its folder, as the settings say
    fn apply_textures(&mut self) {
        let program_id = self.program_id();
        let Some(game) = &mut self.game else { return };
        if !game.system.gpu.draws_on_gpu() {
            self.textures_live = Some(false);
            return;
        }
        let wanted = self.active.texture_packs;
        if self.textures_live == Some(wanted) {
            return;
        }
        let pack = if wanted {
            self.data_dir.as_ref().zip(program_id)
                .map(|(dir, id)| zakuro_core::mods::textures(dir, id))
                .and_then(|dir| zakuro_gpu::pack::Pack::open(&dir))
                .map(std::sync::Arc::new)
        } else {
            None
        };
        let shown = game.system.gpu.set_texture_pack(pack);
        log::info!("texture pack {}", if shown { "on" } else { "off" });
        self.textures_live = Some(shown);
    }

    /// local: full screen and a fixed window size, as the settings' Window size says
    fn apply_window(&mut self) {
        let Some(full) = self.window.as_ref().map(|window| window.fullscreen().is_some()) else { return };
        if self.settings.fullscreen != full {
            self.toggle_fullscreen();
        }
        if self.settings.window_size != self.window_fixed {
            self.window_fixed = self.settings.window_size;
            match &self.window {
                Some(window) if window.fullscreen().is_some() => self.resize_after_full_screen = true,
                Some(window) => {
                    if window.is_maximized() {
                        window.set_maximized(false);
                    }
                    let _ = window.request_inner_size(self.window_size());
                }
                None => {}
            }
        }
    }

    /// the running game's texture dump directory
    fn dump_folder(&self) -> Option<PathBuf> {
        let data_dir = self.data_dir.as_ref()?;
        if zakuro_core::game_layout() {
            return self.program_id().map(|_| data_dir.join("texture-dump"));
        }
        Some(data_dir.join("dump").join(format!("{:016X}", self.program_id()?)))
    }

    /// local: texture dumping on or off, as the settings' Dump textures says
    fn apply_dump(&mut self) {
        let folder = self.dump_folder().filter(|_| self.settings.dump_textures);
        zakuro_gpu::pack::set_dump(folder, self.settings.dump_scale);
    }

    /// gives the running game's cameras what the settings say they see, when it isn't what they have
    fn apply_camera(&mut self) {
        let wanted = (self.settings.camera, self.settings.camera_picture.clone());
        let Some(game) = &mut self.game else { return };
        if self.camera.as_ref() == Some(&wanted) {
            return;
        }
        game.system.camera = match &wanted {
            (CameraSource::Webcam, _) => Some(Box::new(camera::Webcam::default())),
            (CameraSource::Picture, Some(path)) => match camera::picture(path) {
                Ok(picture) => {
                    log::info!("the cameras see {}", path.display());
                    Some(Box::new(picture))
                }
                Err(error) => {
                    self.menus.message = Some(error);
                    None
                }
            },
            _ => None,
        };
        self.camera = Some(wanted);
    }

    /// gives the running game's mic what the settings say it hears, when it isn't what it has
    fn apply_microphone(&mut self) {
        let wanted = self.settings.microphone;
        let Some(game) = &mut self.game else { return };
        if self.microphone == Some(wanted) {
            return;
        }
        let device = wanted == MicrophoneSource::Computer;
        let mut microphone = microphone::HostMicrophone::new(device, self.blowing.clone());
        // a game already listening goes on listening to the new one
        if game.system.services.mic.is_sampling() {
            zakuro_core::microphone::Microphone::sampling(&mut microphone, true);
        }
        game.system.microphone = Some(Box::new(microphone));
        self.microphone = Some(wanted);
    }

    /// starts or stops blowing into the mic
    fn blow(&mut self, on: bool) {
        if self.blowing.swap(on, std::sync::atomic::Ordering::Relaxed) != on {
            log::debug!("{} into the microphone", if on { "blowing" } else { "no longer blowing" });
        }
    }

    /// puts the screens' arrangement and the window scale to use, sizing the window to them
    fn apply_layout(&mut self) {
        if let Some(backend) = &mut self.backend {
            backend.set_top_width(self.active.top_shape.width());
            backend.set_scaling(self.active.filter.screens(), self.active.integer_scale);
            backend.set_stereo(self.active.stereo());
            // local
            backend.set_vsync(self.settings.vsync, self.settings.vsync_classic);
        }
        // the overlaid touch screen's size, corner and hiding change nothing about the window
        let arrangement = self.arrangement_for(self.active.layout);
        if arrangement != self.arrangement {
            self.arrangement = arrangement;
            if let Some(backend) = &mut self.backend {
                backend.set_layout(arrangement);
            }
        }
        let scale = if self.options.scale.is_none() { self.active.scale.max(1) } else { self.scale };
        if scale != self.scale || self.active.layout != self.layout || self.active.orientation != self.orientation || self.active.top_shape != self.top_shape {
            self.scale = scale;
            self.layout = self.active.layout;
            self.orientation = self.active.orientation;
            self.top_shape = self.active.top_shape;
            if let Some(backend) = &mut self.backend {
                backend.set_layout(self.arrangement);
                backend.set_orientation(self.orientation.screen_orientation());
            }
            // a full screen or maximized window keeps its size, resizing it would take it out of that, full screen fits it on leaving
            match &self.window {
                Some(window) if window.fullscreen().is_some() => self.resize_after_full_screen = true,
                Some(window) if !window.is_maximized() => {
                    let _ = window.request_inner_size(self.window_size());
                }
                _ => {}
            }
        }
    }

    /// local: a layout as the presenter takes it, the overlay w/ its size and corner
    fn arrangement_for(&self, layout: Screens) -> ScreenLayout {
        match layout {
            Screens::Overlay => ScreenLayout::Overlay {
                percent: if self.touch_hidden { 0 } else { self.active.touch_size.clamp(10, 60) },
                corner: self.active.touch_corner as u8,
                swapped: self.screens_swapped,
            },
            other => other.screens(),
        }
    }

    /// the window size that fits the screens at the chosen scale
    fn window_size(&self) -> winit::dpi::Size {
        if let Some((width, height)) = self.window_fixed {
            return winit::dpi::PhysicalSize::new(width.max(320), height.max(240)).into();
        }
        let (width, height) = self.layout.screens().size(self.top_shape.width());
        let (width, height) = match self.orientation.screen_orientation().is_portrait() {
            true => (height, width),
            false => (width, height)
        };
        // scaled by whole numbers, a desktop scaled by 125% say would leave a border,
        // so the window gets whole multiples of the screens' pixels
        if let (true, Some(window)) = (self.active.integer_scale, &self.window) {
            let times = (self.scale as f64 * window.scale_factor()).round().max(1.0) as u32;
            return winit::dpi::PhysicalSize::new(width * times, height * times).into();
        }
        winit::dpi::LogicalSize::new(width * self.scale, height * self.scale).into()
    }

    /// what to recompile w/, the computer's C compiler, or the Zig Zakuro downloaded,
    /// or else Zig downloaded first when the player said yes to it
    /// w/ none of those there's none, it asks whether to download Zig for games, or says what's missing
    fn toolchain(&mut self, games: &[Wanted]) -> Option<Toolchain> {
        let tools = zig::tools_dir(self.data_dir.as_deref());
        let error = match recomp3ds::compile::check(None) {
            Ok(compiler) => return Some(Toolchain::Ready(compiler)),
            Err(error) => error,
        };
        if let Some(compiler) = tools.as_deref().and_then(zig::installed) {
            return Some(Toolchain::Ready(compiler));
        }
        match tools {
            Some(tools) if self.download_compiler && zig::download_size().is_some() && zig::can_download() => return Some(Toolchain::Download(tools)),
            Some(_) if zig::download_size().is_some() && zig::can_download() => self.menus.compiler_offer = Some(games.to_vec()),
            Some(_) if zig::download_size().is_some() => {
                self.menus.message = Some(format!("Recompiling needs a C compiler, gcc or clang, or curl or wget for Zakuro to download one: {error}."));
            }
            _ => self.menus.message = Some(format!("Recompiling needs a C compiler: {error}.")),
        }
        None
    }

    /// puts games in line to recompile after the ones already there, each getting its turn once the one b4 it is done
    /// download says the player agreed to download a compiler if there's none
    fn recompile(&mut self, games: Vec<Wanted>, download: bool) {
        self.download_compiler = download;
        if self.toolchain(&games).is_none() {
            return;
        }
        for game in games {
            let running = self.jobs.iter().any(|job| job.program_id == game.program_id && !job.stage().finished());
            if !running && !self.waiting.iter().any(|waiting| waiting.program_id == game.program_id) {
                self.waiting.push(game);
            }
        }
        self.next_recompile();
    }

    /// starts the game next in line, when none is recompiling
    fn next_recompile(&mut self) {
        if self.waiting.is_empty() || self.jobs.iter().any(|job| !job.stage().finished()) {
            return;
        }
        // a compiler can have stopped being there (its download failed or got cancelled), and it asks again for the ones left
        let Some(toolchain) = self.toolchain(&self.waiting.clone()) else {
            self.waiting.clear();
            return;
        };
        self.download_compiler = false;
        let wanted = self.waiting.remove(0);
        self.jobs.retain(|job| job.program_id != wanted.program_id);
        // a scan may have taken it out of the library meanwhile
        if let Some(game) = self.library.games.iter().find(|game| game.path == wanted.path) {
            let update = game.update.as_ref().map(|update| update.path.as_path());
            self.jobs.push(Job::start(&game.path, update, game.program_id, &game.name, self.data_dir.as_deref(), toolchain));
        }
    }

    /// tells about recompiles as they finish, and starts the next
    fn poll_jobs(&mut self) {
        let mut finished = Vec::new();
        for job in &mut self.jobs {
            if !job.announced && job.stage().finished() {
                job.announced = true;
                finished.push((job.program_id, job.name.clone(), job.stage()));
            }
        }
        for (program_id, name, stage) in finished {
            match stage {
                Stage::Done => {
                    self.library.recompiled(program_id);
                    // a game told to run on the interpreter stays on it
                    let playing = self.game.as_ref().is_some_and(|game| {
                        game.system.config.find_recompiled && game.system.title.as_ref().is_some_and(|title| title.program_id() == program_id)
                    });
                    let installed = zakuro_core::recompiled::installed(program_id);
                    if let (true, Some(game), Some(path)) = (playing, self.game.as_mut(), installed) {
                        // from here on the game runs on the new code, no reset needed
                        match zakuro_core::loader::swap_recompiled(&mut game.system, &path) {
                            Ok(()) => self.menus.message = Some(format!("{name} is recompiled, and it runs on the new code now.")),
                            Err(error) => {
                                log::warn!("could not switch {name} to its new code, {error}");
                                self.menus.message = Some(format!("{name} is recompiled. Reset it from the menu, Esc, to run it on the new code."));
                            }
                        }
                    }
                }
                // others can fail b4 anyone reads this, in a long line
                Stage::Failed(error) if error != "cancelled" => {
                    let failed = format!("Recompiling {name} failed, {error}");
                    self.menus.message = Some(self.menus.message.take().map_or(failed.clone(), |earlier| format!("{earlier}\n\n{failed}")));
                }
                _ => {}
            }
        }
        self.next_recompile();
    }

    fn act(&mut self, action: Action, event_loop: &ActiveEventLoop) {
        match action {
            Action::Play(path) => {
                if let Err(error) = self.play(&path) {
                    self.menus.message = Some(error);
                }
            }
            Action::Recompile(games) => self.recompile(games, false),
            Action::DownloadCompiler(games) => self.recompile(games, true),
            Action::Mods(program_id) => {
                if let Some(data_dir) = &self.data_dir {
                    let folder = zakuro_core::mods::dir(data_dir, program_id);
                    let made = std::fs::create_dir_all(folder.join("romfs")).and_then(|()| std::fs::create_dir_all(folder.join("textures")));
                    match made {
                        Ok(()) => show_folder(&folder),
                        Err(error) => self.menus.message = Some(format!("The mods folder can't be made: {error}")),
                    }
                }
            }
            Action::CancelRecompile(program_id) => {
                self.waiting.retain(|waiting| waiting.program_id != program_id);
                for job in self.jobs.iter().filter(|job| job.program_id == program_id) {
                    job.cancel();
                }
            }
            Action::CancelWaiting => self.waiting.clear(),
            Action::ChooseFolder => {
                if let Some(folder) = rfd::FileDialog::new().set_title("Where your games are").pick_folder() {
                    self.settings.games = Some(folder.clone());
                    self.settings.save();
                    self.library.scan(&folder);
                }
            }
            Action::SaveState => self.save_state(),
            Action::LoadState => self.load_state(),
            Action::HostRoom => self.host_room(),
            Action::JoinRoom => {
                let address = self.settings.room_address.clone();
                self.join_room(&address);
            }
            Action::LeaveRoom => self.leave_room(),
            Action::DlpJoin(index) => self.join_download_play(index),
            Action::DlpLeave => {
                if let Some(guest) = &mut self.dlp_guest {
                    guest.leave();
                }
                self.dlp_own = None;
            }
            Action::ChooseCameraPicture => {
                let picked = rfd::FileDialog::new()
                    .set_title("A picture for the cameras")
                    .add_filter("Pictures", &["png", "jpg", "jpeg", "webp", "bmp"])
                    .pick_file();
                if let Some(file) = picked {
                    self.settings.camera = CameraSource::Picture;
                    self.settings.camera_picture = Some(file);
                    self.apply_settings();
                }
            }
            Action::ChooseBackground => {
                let picked = rfd::FileDialog::new()
                    .set_title("A picture for the library")
                    .add_filter("Pictures", &["png", "jpg", "jpeg", "webp", "bmp"])
                    .pick_file();
                if let Some(file) = picked {
                    self.settings.background = Some(file);
                    self.settings.save();
                }
            }
            Action::Rescan => {
                if let Some(folder) = self.settings.games.clone() {
                    self.library.scan(&folder);
                }
            }
            Action::Resume => {
                self.menus.menu_open = false;
                self.keyboard.release();
            }
            Action::Reset => {
                if let Some(path) = self.game.as_ref().map(|game| game.path.clone()) {
                    if let Err(error) = self.play(&path) {
                        self.menus.message = Some(error);
                    }
                }
            }
            Action::Library => self.back_to_library(),
            Action::Fullscreen => self.toggle_fullscreen(),
            Action::CopyReport => {
                if let (Some(game), Some(gui)) = (&self.game, &self.gui) {
                    gui.ctx.copy_text(report::text(&game.name, &game.system));
                    self.menus.message = Some(i18n::tr("The details and the end of the log are copied. Paste them in your report and say what happens.").to_owned());
                }
            }
            Action::Cheat(index, on) => {
                let Some(game) = &mut self.game else { return };
                let program_id = game.system.title.as_ref().map_or(0, |title| title.program_id());
                let Some(cheat) = game.system.cheats.get_mut(index) else { return };
                if cheat.is_managed() { return; }
                cheat.enabled = on;
                log::info!("{} {} {}", if cheat.builtin { "enhancement" } else { "cheat" }, cheat.name, if on { "on" } else { "off" });
                if cheat.builtin {
                    // an enhancement stays on for the game in the settings
                    let names = self.settings.enhancements.entry(format!("{program_id:016X}")).or_default();
                    names.retain(|name| *name != cheat.name);
                    if on {
                        names.push(cheat.name.clone());
                    }
                    self.settings.save();
                } else {
                    self.save_cheats();
                }
            }
            Action::AddCheat(name, code) => {
                let lines: Vec<String> = code.lines().map(str::trim).filter(|line| !line.is_empty()).map(str::to_owned).collect();
                if lines.iter().any(|line| !zakuro_core::cheats::is_code(line)) {
                    self.menus.message = Some("Some of those lines aren't codes like 00000000 00000000, the cheat skips them.".into());
                }
                if let Some(game) = &mut self.game {
                    let name = match name.trim() {
                        "" => format!("Cheat {}", game.system.cheats.len() + 1),
                        name => name.to_owned(),
                    };
                    let mut cheat = zakuro_core::cheats::Cheat::new(&name, lines, Vec::new());
                    cheat.enabled = true;
                    game.system.cheats.push(cheat);
                }
                self.save_cheats();
            }
            Action::ReloadCheats => {
                if let (Some(path), Some(game)) = (self.cheats_path(), &mut self.game) {
                    let enhancements: Vec<_> = game.system.cheats.drain(..).filter(|cheat| cheat.builtin).collect();
                    game.system.cheats = zakuro_core::cheats::load(&path);
                    game.system.cheats.extend(enhancements);
                }
            }
            Action::CheatsFolder => {
                if let Some(folder) = self.cheats_path().and_then(|path| path.parent().map(Path::to_owned)) {
                    match std::fs::create_dir_all(&folder) {
                        Ok(()) => show_folder(&folder),
                        Err(error) => self.menus.message = Some(format!("The cheats folder can't be made: {error}")),
                    }
                }
            }
            Action::TexturesFolder => {
                let folder = self.data_dir.as_ref().zip(self.program_id())
                    .map(|(dir, id)| zakuro_core::mods::textures(dir, id));
                if let Some(folder) = folder {
                    match std::fs::create_dir_all(&folder) {
                        Ok(()) => show_folder(&folder),
                        Err(error) => self.menus.message = Some(format!("The textures folder can't be made: {error}")),
                    }
                }
            }
            Action::DumpFolder => {
                if let Some(folder) = self.dump_folder() {
                    match std::fs::create_dir_all(&folder) {
                        Ok(()) => show_folder(&folder),
                        Err(error) => self.menus.message = Some(format!("The dump folder can't be made: {error}")),
                    }
                }
            }
            Action::Quit => event_loop.exit(),
            Action::Settings => self.apply_settings(),
            Action::Keyboard(text, button) => {
                if let Some(game) = &mut self.game {
                    game.system.answer_keyboard(&text, button);
                }
            }
        }
    }

    fn step(&mut self, event_loop: &ActiveEventLoop) {
        if self.stop {
            event_loop.exit();
            return;
        }
        let now = Instant::now();
        if now > self.next_frame + CATCH_UP_LIMIT {
            self.next_frame = now;
        }
        self.library.poll();
        self.poll_jobs();
        self.poll_gamepads();
        // a room that went away takes the game's local wireless w/ it
        if self.room.as_ref().is_some_and(|room| !room.open()) {
            self.leave_room();
            self.menus.message = Some("The room closed, or the connection to it was lost.".into());
        }
        self.download_play();

        // a game waiting on its keyboard waits for the user, not running
        let typing = self.game.as_ref().is_some_and(|game| game.system.keyboard_request().is_some());
        let playing = self.game.is_some() && !self.paused && !self.menus.over_game() && !typing;
        // local: the fast forward shortcut's controller combination (Settings > Shortcuts, R3 by default)
        let pad = self.focused || !self.options.focus_pad;
        let held = self.pad_shortcuts_held.contains(&settings::ShortcutAction::FastForward) && self.menus.rebinding_shortcut.is_none();
        let fast = self.fast_forward.update(playing && !self.menus.cheats_open, pad, held);
        if fast != self.fast_forwarding {
            self.fast_forwarding = fast;
            // local: the first fast forwarded frame shows right away
            self.next_shown = Instant::now();
            // local: fast forward doesn't wait for the display, w/ VSync on the game was held to its refresh on some maps
            if let Some(backend) = &mut self.backend {
                backend.set_vsync(self.settings.vsync && !fast, self.settings.vsync_classic);
            }
            if !fast {
                // back at the console's pace; the sound goes on, its speed easing back to the game's
                self.next_frame = Instant::now();
            }
        }
        if playing {
            let start = Instant::now();
            self.emulate();
            self.spent.emulating.add(start.elapsed());
        } else if let Some(audio) = &self.audio {
            // the sound stops w/ the game, which isn't falling behind
            audio.hold();
        }

        let frame_time = self.game.as_ref().map_or(FRAME_TIME, |game| frame_time(&game.system));
        if fast {
            let percent = self.fast_forward.limit(self.settings.fast_forward_percent, self.options.fast_forward);
            // local: a percent of the frame rate the game runs at (75 a second at 200% is 150)
            let interval = fast_forward_interval(percent, frame_time);
            self.next_frame = (self.next_frame + interval).max(Instant::now() - FRAME_TIME);
        } else {
            self.next_frame += frame_time;
        }
        // behind the schedule, showing the frame would wait on the display, so it goes unshown, a few at most
        // a presenter that doesn't wait (mailbox mode) shows them all, a game that couldn't keep up showed a fifth of its frames
        // fast forward shows them at the console's frame rate, waiting on the display for no more
        let behind = Instant::now() > self.next_frame;
        let waits = self.backend.as_ref().is_some_and(Backend::waits_for_display);
        // local: refreshing faster than the display, the frames between two of its refreshes go unshown, like fast forward's
        // With either kind of VSync, not only a waiting presenter: "latest ready" doesn't count as waiting, but a driver
        // still held every present past the display's rate, and the game w/ it (90 a second ran slow at 75 Hz)
        let faster = (waits || self.settings.vsync) && frame_time < self.display_refresh;
        // One independent presentation deadline per display refresh. Select the
        // emulated frame whose time interval contains that deadline.
        let paced = playing && !fast && faster && self.settings.vsync;
        let grid = paced.then_some((frame_time, self.display_refresh));
        if self.pacing_grid != grid {
            self.pacing_grid = grid;
            self.next_shown = Instant::now();
            if paced {
                log::info!("pacing-grid: enabled, interval {:.3} ms", self.display_refresh.as_secs_f64()*1000.);
            }
        }
        let unshown = if paced {
            self.next_shown > self.next_frame
        } else if fast || faster { Instant::now() < self.next_shown } else { skips_showing(playing, behind, waits, self.skipped) };
        if unshown {
            self.skipped += 1;
        } else {
            self.skipped = 0;
            if paced {
                let slack = self.next_shown.saturating_duration_since(Instant::now());
                let coarse = slack.saturating_sub(Duration::from_micros(400));
                if !coarse.is_zero() {
                    std::thread::sleep(coarse);
                }
                while Instant::now() < self.next_shown {
                    std::hint::spin_loop();
                }
            }
            let start = Instant::now();
            self.present(event_loop);
            // the next one a frame later, or right away after falling behind, at the console's rate on average
            // just under the display's rate when presents wait for it: at exactly its rate the queue stays full
            let every = match (faster, waits) {
                (true, _) => self.display_refresh + self.display_refresh / 200,
                _ => FRAME_TIME,
            };
            // local: never more than one showing ahead of now: shown 75 times a second w/ a 60th added each time, it ran
            // ahead of the clock (half a minute after a couple of minutes) and fast forward, waiting for it, showed nothing
            let now = Instant::now();
            if paced {
                // Recover from stalls without a burst of back-to-back presents.
                self.next_shown += self.display_refresh;
                if self.next_shown <= now {
                    self.next_shown = now + self.display_refresh;
                }
            } else {
                self.next_shown = (self.next_shown + every).clamp(now - every, now + every);
            }
            self.spent.showing.add(start.elapsed());
            self.shown += 1;
        }

        if self.last_title_update.elapsed() >= Duration::from_millis(500) {
            let shown = self.shown as f32 / self.last_title_update.elapsed().as_secs_f32();
            self.shown = 0;
            self.last_title_update = Instant::now();
            if let Some(game) = &self.game {
                let Spent { emulating, showing } = std::mem::take(&mut self.spent);
                // local: w/ a game faster than the display, its real speed goes to the log every 5 seconds
                static TICKS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
                if frame_time < self.display_refresh && TICKS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % 10 == 9 {
                    log::info!(
                        "pacing: {:.1} frames emulated (target {:.1}) and {shown:.1} shown a second, display {:.1} Hz, VSync {}",
                        game.fps,
                        1.0 / frame_time.as_secs_f64(),
                        1.0 / self.display_refresh.as_secs_f64(),
                        match (self.settings.vsync, self.settings.vsync_classic) { (false, _) => "off", (true, true) => "classic", _ => "new" }
                    );
                }
                log::debug!(
                    target: "zakuro::fps",
                    "{:.1} frames emulated and {shown:.1} shown a second, emulating took {emulating}, showing {showing}",
                    game.fps
                );
            }
            if let Some(window) = &self.window {
                let portable = std::env::var("ZAKURO_WINDOW_TITLE").ok();
                let title = match (&self.game, portable) {
                    (Some(game), Some(title)) => format!("{title} - {:.1} fps", game.fps),
                    (None, Some(title)) => title,
                    (Some(game), None) => format!("Zakuro - {} - {}", game.name, game.system.status_line()),
                    (None, None) => "Zakuro".to_owned(),
                };
                window.set_title(&title);
            }
            let underruns = self.audio.as_ref().map_or(0, |audio| audio.take_underruns());
            if underruns > 0 && playing {
                log::warn!("the sound ran dry {underruns} times, the emulation is falling behind");
            }
        }

        let now = Instant::now();
        // Allow bounded preparation time when a deadline falls near the
        // beginning of the next frame. Never change the simulation clock.
        let wake = if paced {
            let period = frame_time;
            let lead = Duration::from_millis(6).min(period);
            // A skipped frame also costs CPU time, e.g. two steps in 13.33 ms.
            let steps = self.next_shown.saturating_duration_since(self.next_frame)
                .as_nanos().div_ceil(period.as_nanos()).clamp(1, 8) as u32;
            self.next_frame.min(self.next_shown - lead * steps)
        } else {
            self.next_frame
        };
        if now < wake {
            std::thread::sleep(wake - now);
        }
    }

    /// runs one frame of the game
    fn emulate(&mut self) {
        let Some(game) = &mut self.game else { return };
        let input = match &mut game.replay {
            Some(replay) => replay.input(game.frame),
            // with --focus-pad, a window in front of the game keeps the controller
            None if self.options.focus_pad && !self.focused => self.keyboard.state(),
            None => {
                let mapping = game.system.title.as_ref().map_or_else(settings::RightStickDpad::default, |title| {
                    self.settings.right_stick_for(title.program_id(), game.system.game_profile())
                });
                self.nav.for_game(self.gamepads.apply_to_game(self.keyboard.state(), mapping))
            },
        };
        game.frame += 1;
        if let Some(recorder) = &mut game.recorder {
            recorder.record(input);
        }
        game.system.set_input(input);
        let outcome = game.system.run_frame();
        // the overlay reads the game the program was built on, not another one its library opened
        let ours = self.linked.as_ref().is_none_or(|linked| game.system.title.as_ref().is_some_and(|title| title.program_id() == linked.program_id()));
        if let Some(overlay) = self.overlay.as_mut().filter(|_| ours) {
            let text = overlay.frame(&mut game.system.memory);
            self.overlay_corner = text.corner;
            if let Some(notice) = text.notice {
                self.menus.toast = Some((notice, Instant::now()));
            }
        }
        game.count_frame();
        let sound = game.system.take_audio();
        // local: fast forward plays its sound sped up as much as the game is (2x at 200%), at the same pitch
        let speed = if self.fast_forwarding {
            self.fast_forward.limit(self.settings.fast_forward_percent, self.options.fast_forward) as f64 / 100.0
        } else {
            1.0
        };
        if let Some(audio) = &self.audio {
            audio.push(&sound, speed);
        }
        match outcome {
            FrameOutcome::Completed => {}
            FrameOutcome::Exited => {
                log::info!("the title exited");
                self.back_to_library();
            }
            FrameOutcome::Faulted => {
                log::error!("the title stopped on a fault");
                let errors = game.system.fatal_errors.join("; ");
                if !errors.is_empty() {
                    log::error!("{errors}");
                }
                let message = format!("The game stopped on a fault. {errors}");
                self.menus.report = Some((message.clone(), report::text(&game.name, &game.system)));
                self.menus.message = Some(message);
                self.back_to_library();
            }
        }
    }

    /// the name the player goes by, the console's too
    fn nickname(&self) -> String {
        match self.settings.nickname.trim() {
            "" => "Player".into(),
            name => name.chars().take(10).collect(),
        }
    }

    /// gives the running game the room the player's in, and tells the room the game
    fn link_room(&mut self) {
        let Some(game) = &mut self.game else { return };
        game.system.room = self.room.as_ref().map(|room| room.link());
        if let Some(room) = &self.room {
            room.playing(&game.name);
        }
    }

    /// opens a room on the port chosen, and joins it
    fn host_room(&mut self) {
        let name = match self.settings.room_name.trim() {
            "" => format!("{}'s room", self.nickname()),
            name => name.to_owned(),
        };
        let password = self.menus.room_password.clone();
        match zakuro_core::room::Server::start(self.settings.room_port, &name, &password, 16) {
            Ok(server) => {
                let address = format!("127.0.0.1:{}", server.port());
                self.room_server = Some(server);
                self.join_room(&address);
                if self.room.is_none() {
                    self.room_server = None;
                }
            }
            Err(error) => self.menus.message = Some(format!("The room could not be opened on port {}, {error}", self.settings.room_port)),
        }
    }

    /// joins the room at address
    fn join_room(&mut self, address: &str) {
        let password = self.menus.room_password.clone();
        match zakuro_core::room::Connection::join(address.trim(), &self.nickname(), &password) {
            Ok(room) => {
                self.room = Some(room);
                self.link_room();
            }
            Err(error) => self.menus.message = Some(format!("Could not join the room, {error}.")),
        }
    }

    /// leaves the room, and closes it when it's this program's
    fn leave_room(&mut self) {
        self.dlp_guest = None;
        self.room = None;
        self.room_server = None;
        if let Some(game) = &mut self.game {
            game.system.room = None;
        }
    }

    /// Download Play as a guest, hears the offers in the room while no game runs and starts the child once the host's game begins
    fn download_play(&mut self) {
        let Some(room) = self.room.as_ref().filter(|_| self.game.is_none()) else {
            self.dlp_guest = None;
            return;
        };
        let guest = self.dlp_guest.get_or_insert_with(|| zakuro_core::download_play::Guest::new(room.link()));
        guest.poll();
        match guest.end() {
            Some(zakuro_core::download_play::Phase::Begun { child, reboot }) => {
                let own = self.dlp_own.take();
                let path = match child {
                    Some(child) => self.keep_child(&child),
                    None => own.ok_or_else(|| "the game to download went missing".to_owned()),
                };
                let started = path.and_then(|path| {
                    self.wireless_reboot = Some(reboot);
                    self.play(&path)
                });
                if let Err(error) = started {
                    self.wireless_reboot = None;
                    self.menus.message = Some(format!("Download Play could not start the game, {error}."));
                }
            }
            Some(zakuro_core::download_play::Phase::Failed(why)) => {
                self.dlp_own = None;
                self.menus.message = Some(format!("Download Play stopped, {why}."));
            }
            _ => {}
        }
    }

    /// takes part in the Download Play offer at index, w/ the player's own copy of the child when the folder has one
    fn join_download_play(&mut self, index: usize) {
        let node = zakuro_core::download_play::node(self.settings.console_id, &self.nickname());
        let Some(guest) = &mut self.dlp_guest else { return };
        let Some(heard) = guest.offers().get(index) else { return };
        let (host, child) = (heard.host, heard.offer.child);
        self.dlp_own = self.library.children.iter().find(|own| own.title_id == child).map(|own| own.path.clone());
        guest.join(host, node, self.dlp_own.is_some());
    }

    /// keeps a child the host sent, for it to run from
    fn keep_child(&self, child: &[u8]) -> Result<PathBuf, String> {
        let cia = zakuro_fs::Cia::read(child).map_err(|_| "the host sent something that isn't a game".to_owned())?;
        let folder = self.data_dir.clone().unwrap_or_else(std::env::temp_dir).join("dlp");
        let path = folder.join(format!("{:016X}.cia", cia.title_id));
        std::fs::create_dir_all(&folder).and_then(|()| std::fs::write(&path, child)).map_err(|error| error.to_string())?;
        Ok(path)
    }

    /// the file of a slot of the running game's save states
    fn state_path(&self, slot: u8) -> Option<PathBuf> {
        let program_id = self.game.as_ref()?.system.title.as_ref()?.program_id();
        Some(self.data_dir.as_ref()?.join("states").join(format!("{program_id:016X}")).join(format!("{slot}.state")))
    }

    /// saves the running game's state to the slot chosen
    fn save_state(&mut self) {
        let slot = self.menus.slot;
        let Some(path) = self.state_path(slot) else { return };
        let Some(game) = &mut self.game else { return };
        let started = Instant::now();
        let saved = game.system.save_state().and_then(|bytes| {
            let parent = path.parent().expect("a state's file is in a folder");
            std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
            // written beside it first, so a state cut short never replaces a whole one
            let partial = path.with_extension("state.new");
            std::fs::write(&partial, &bytes).and_then(|()| std::fs::rename(&partial, &path)).map_err(|error| error.to_string())
        });
        match saved {
            Ok(()) => {
                log::info!("saved the state to {} in {:?}", path.display(), started.elapsed());
                self.menus.toast = Some((i18n::trf("Saved to slot {n}", &[("n", &slot.to_string())]), Instant::now()));
            }
            Err(error) => self.menus.toast = Some((i18n::trf("The state could not be saved, {error}", &[("error", &error.to_string())]), Instant::now())),
        }
        // the time it took isn't the game's to make up
        self.next_frame = Instant::now();
    }

    /// loads the running game's state from the slot chosen
    fn load_state(&mut self) {
        let slot = self.menus.slot;
        let Some(path) = self.state_path(slot) else { return };
        let Some(game) = &mut self.game else { return };
        let loaded = std::fs::read(&path)
            .map_err(|error| match error.kind() {
                std::io::ErrorKind::NotFound => format!("Slot {slot} is empty"),
                _ => format!("The state could not be read, {error}"),
            })
            .and_then(|bytes| game.system.load_state(&bytes).map_err(|error| format!("The state could not be loaded, {error}.")));
        match loaded {
            Ok(()) => {
                log::info!("loaded the state from {}", path.display());
                self.next_shown = Instant::now();
                self.pacing_grid = None;
                self.menus.toast = Some((i18n::trf("Loaded slot {n}", &[("n", &slot.to_string())]), Instant::now()));
                self.menus.menu_open = false;
                // the overlay's line was about the memory b4, the next frame gives the one about the state
                self.overlay_corner = None;
                if let Some(audio) = &self.audio {
                    audio.clear();
                }
            }
            // local: a toast like the others, not a box to close
            Err(error) => self.menus.toast = Some((error.trim_end_matches('.').to_owned(), Instant::now())),
        }
        self.next_frame = Instant::now();
    }

    /// the file of the running game's cheats
    fn cheats_path(&self) -> Option<PathBuf> {
        let program_id = self.game.as_ref()?.system.title.as_ref()?.program_id();
        Some(zakuro_core::cheats::path(self.data_dir.as_ref()?, program_id))
    }

    /// writes the running game's cheats to their file
    fn save_cheats(&mut self) {
        let (Some(path), Some(game)) = (self.cheats_path(), &self.game) else { return };
        if let Err(error) = zakuro_core::cheats::save(&path, &game.system.cheats) {
            self.menus.message = Some(format!("The cheats can't be saved: {error}"));
        }
    }

    /// the menus, and the actions they asked for, done
    fn interface(&mut self, event_loop: &ActiveEventLoop) -> Overlay {
        // local: the pause menu lists the shortcuts as they're set
        self.menus.shortcuts = self.settings.shortcuts.clone();
        // local: what the keyboard and the controllers hold, for the Controls tab
        if self.menus.settings_open {
            let mut names: Vec<&str> = Vec::new();
            let mut keys = self.settings.keys.clone();
            for (name, key) in keys.all_mut() {
                if self.held_keys.contains(key) && !names.contains(&name) {
                    names.push(name);
                }
            }
            let pad = self.gamepads.apply(Default::default()).buttons;
            let mut buttons = self.settings.pad.clone();
            for (name, _) in buttons.all_mut() {
                let bit = buttons_bit(name);
                if bit.is_some_and(|bit| pad.contains(bit)) && !names.contains(&name) {
                    names.push(name);
                }
            }
            self.menus.input_now = names.join(", ");
        }
        // when the chosen slot was saved to, while the menu shows it
        let saved = self
            .menus
            .menu_open
            .then(|| self.state_path(self.menus.slot))
            .flatten()
            .and_then(|path| std::fs::metadata(path).ok()?.modified().ok())
            .map(ago);
        let program_id = self.program_id();
        self.menus.active_game = program_id.map(|id| (id, self.game.as_ref().and_then(|game| game.system.game_profile())));
        let (Some(gui), Some(window)) = (&mut self.gui, &self.window) else { return Overlay::default() };
        let show_fps = self.settings.show_fps;
        let game = self.game.as_ref().map(|game| (game.name.clone(), game.fps, game.system.recompiled.is_some()));
        let fast = self.fast_forwarding.then(|| self.fast_forward.limit(self.settings.fast_forward_percent, self.options.fast_forward));
        let keyboard = self.game.as_ref().and_then(|game| game.system.keyboard_request().cloned());
        let room = self.room.as_ref().filter(|_| self.menus.multiplayer_open).map(|connection| {
            let members = connection.members();
            menus::RoomView {
                name: connection.room().to_owned(),
                download_play: self.dlp_guest.as_ref().map(|guest| download_play_view(guest, &members, &self.library)),
                members: members.into_iter().map(|member| (member.nickname, member.game)).collect(),
                port: self.room_server.as_ref().map(|server| server.port()),
            }
        });
        let cheats = self.game.as_ref().filter(|_| self.menus.cheats_open).map(|game| {
            game.system.cheats.iter().enumerate().filter(|(_, cheat)| !cheat.is_managed())
                .map(|(index, cheat)| menus::CheatView {
                    index, name: cheat.name.clone(), enabled: cheat.enabled,
                    notes: cheat.notes.join("\n"), builtin: cheat.builtin,
                }).collect::<Vec<_>>()
        });
        let corner = self.overlay_corner.clone().filter(|_| game.is_some());
        let (menus, library, settings, jobs, waiting) = (&mut self.menus, &self.library, &mut self.settings, &self.jobs, &self.waiting);
        let mut actions = Vec::new();
        let overlay = gui.frame(window, |ui| {
            match &game {
                Some((name, fps, recompiled)) => {
                    actions.extend(menus.game(ui, name, program_id, show_fps.then_some(*fps), *recompiled, fast, jobs, waiting.len(), saved.as_deref()));
                    if let Some(text) = &corner {
                        menus::corner(ui.ctx(), text);
                    }
                }
                None => actions.extend(menus.library(ui, library, settings, jobs, waiting)),
            }
            let own = program_id.is_some_and(|id| settings.has_own(id));
            actions.extend(menus.settings(ui.ctx(), settings, own));
            actions.extend(menus.game_settings(ui.ctx(), settings));
            if menus.multiplayer_open {
                actions.extend(menus.multiplayer(ui.ctx(), settings, room.as_ref()));
            }
            if let Some(cheats) = &cheats {
                actions.extend(menus.cheats(ui.ctx(), cheats));
            }
            if let Some(request) = &keyboard {
                actions.extend(menus.keyboard(ui.ctx(), request));
            }
            actions.extend(menus.compiler_offer(ui.ctx()));
            menus.message(ui.ctx());
        });
        self.library.changed = false;
        for action in actions {
            self.act(action, event_loop);
        }
        overlay
    }

    fn present(&mut self, event_loop: &ActiveEventLoop) {
        let overlay = self.interface(event_loop);
        let blank = |screen: Screen| ((std::sync::Arc::new(Vec::new()), screen.width(), screen.height()), None);
        // the right eye's picture only while the 3D shows
        let stereo = self.active.stereo != settings::Stereo3d::Off;
        let (top, bottom, right) = match &mut self.game {
            Some(game) => (
                shown(&mut game.system, Screen::Top),
                shown(&mut game.system, Screen::Bottom),
                stereo.then(|| shown_right(&mut game.system)).flatten(),
            ),
            None => (blank(Screen::Top), blank(Screen::Bottom), None),
        };
        let right = right.unwrap_or_else(|| blank(Screen::Top));
        let Some(backend) = &mut self.backend else { return };
        let (((top, top_width, top_height), top_gpu), ((bottom, bottom_width, bottom_height), bottom_gpu)) = (top, bottom);
        let ((right, right_width, right_height), right_gpu) = right;
        let result = backend.present(
            ScreenImage { width: top_width, height: top_height, pixels: &top, gpu: top_gpu },
            ScreenImage { width: bottom_width, height: bottom_height, pixels: &bottom, gpu: bottom_gpu },
            ScreenImage { width: right_width, height: right_height, pixels: &right, gpu: right_gpu },
            &overlay,
        );
        match result {
            Ok(()) | Err(PresentError::OutOfDate) => {}
            Err(error) => {
                log::error!("presentation failed: {error}");
                event_loop.exit();
            }
        }
    }
}

/// what the multiplayer window shows of Download Play, the offers in the room and where the guest is
fn download_play_view(guest: &zakuro_core::download_play::Guest, members: &[zakuro_core::room::Member], library: &Library) -> menus::DlpView {
    use zakuro_core::download_play::Phase;
    let offers = guest
        .offers()
        .iter()
        .map(|heard| {
            let offer = &heard.offer;
            let smdh = library::Smdh::parse(&offer.smdh);
            let own = library.children.iter().any(|own| own.title_id == offer.child);
            let blocked = if offer.guests >= offer.most {
                Some("The host's game takes no more guests.".to_owned())
            } else if !offer.sends_child && !own {
                Some(
                    "The game to download is encrypted on the card, so either player needs a decrypted copy of it: \
                     decrypt the .cia in the card's Download Play partition with GodMode9 and put it in the games folder."
                        .to_owned(),
                )
            } else {
                None
            };
            menus::OfferView {
                child: offer.child,
                title: smdh.as_ref().map(|smdh| smdh.name.clone()).filter(|name| !name.is_empty()).unwrap_or_else(|| format!("{:016X}", offer.child)),
                host: members.iter().find(|member| member.mac == heard.host).map(|member| member.nickname.clone()).unwrap_or_default(),
                icon: smdh.map(|smdh| smdh.icon),
                guests: offer.guests,
                most: offer.most,
                blocked,
            }
        })
        .collect();
    let doing = guest.phase().map(|phase| match phase {
        Phase::Asking => ("Asking the host to join.".to_owned(), None),
        Phase::Waiting => ("Joined. The game downloads once the host starts it.".to_owned(), None),
        Phase::Receiving { got, total } => ("Downloading the game.".to_owned(), Some(*got as f32 / (*total).max(1) as f32)),
        Phase::Ready => ("Ready. Waiting for the host to start the game.".to_owned(), None),
        Phase::Begun { .. } => ("Starting the game.".to_owned(), None),
        Phase::Failed(why) => (why.clone(), None),
    });
    menus::DlpView { offers, doing }
}

/// a screen as the presenter takes it, straight from the GPU when it shares the renderer's device and the GPU drew
/// what the screen shows, otherwise its pixels
fn shown(system: &mut System, screen: Screen) -> (zakuro_core::Screen, Option<GpuScreen>) {
    if let Some(gpu) = system.gpu_screen(screen) {
        let scale = system.gpu.scale();
        return ((std::sync::Arc::new(Vec::new()), screen.width() * scale, screen.height() * scale), Some(gpu));
    }
    (system.read_screen_scaled(screen), None)
}

/// the top screen's picture for the right eye, like shown gives the screens, when the game draws in 3D
fn shown_right(system: &mut System) -> Option<(zakuro_core::Screen, Option<GpuScreen>)> {
    if let Some(gpu) = system.gpu_right_eye() {
        let scale = system.gpu.scale();
        return Some(((std::sync::Arc::new(Vec::new()), Screen::Top.width() * scale, Screen::Top.height() * scale), Some(gpu)));
    }
    system.read_right_eye_scaled().map(|screen| (screen, None))
}

/// keeps the renderer kind referenced even when a backend feature is off
const _: RendererKind = RendererKind::Software;

#[cfg(test)]
mod tests {
    use super::*;

    /// a frame only goes unshown while the game runs behind w/ a presenter that waits for the display, a few in a row at most
    #[test]
    fn frames_go_unshown_only_when_showing_would_wait() {
        assert!(skips_showing(true, true, true, 0));
        assert!(skips_showing(true, true, true, MAX_SKIPPED - 1));
        assert!(!skips_showing(true, true, true, MAX_SKIPPED), "a few in a row at most");
        assert!(!skips_showing(true, true, false, 0), "mailbox shows every frame");
        assert!(!skips_showing(true, false, true, 0), "on time");
        assert!(!skips_showing(false, true, true, 0), "paused");
    }
}

/// local: the console button a binding's name stands for
fn buttons_bit(name: &str) -> Option<zakuro_core::services::hid::PadState> {
    use zakuro_core::services::hid::PadState;
    Some(match name {
        "A" => PadState::A,
        "B" => PadState::B,
        "X" => PadState::X,
        "Y" => PadState::Y,
        "L" => PadState::L,
        "R" => PadState::R,
        "Start" => PadState::START,
        "Select" => PadState::SELECT,
        "D-pad up" => PadState::UP,
        "D-pad down" => PadState::DOWN,
        "D-pad left" => PadState::LEFT,
        "D-pad right" => PadState::RIGHT,
        "ZL" => PadState::ZL,
        "ZR" => PadState::ZR,
        _ => return None,
    })
}
