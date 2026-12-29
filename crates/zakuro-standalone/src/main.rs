//! Standalone game program and setup entry point.
#![windows_subsystem = "windows"]

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

mod header;
mod prepare;

#[derive(serde::Deserialize)]
struct Config {
    name: String,
    version: String,
    title_ids: Vec<String>,
}

static CONFIG: std::sync::LazyLock<Config> = std::sync::LazyLock::new(|| {
    toml::from_str(include_str!("../../../templates/standalone/game.toml"))
        .expect("invalid standalone game.toml")
});

fn accepts(id: &str) -> bool {
    CONFIG.title_ids.iter().any(|allowed| allowed.eq_ignore_ascii_case(id))
}

fn title_of(path: &Path) -> Option<String> {
    recomp3ds::rom::Title::load(path).ok().map(|title| format!("{:016X}", title.program_id()))
}

fn saved_game(dir: &Path) -> Option<PathBuf> {
    let games = dir.join("game");
    let prepared = games.join("game.3ds");
    if prepared.is_file() {
        return Some(prepared);
    }
    std::fs::read_dir(games).ok()?.filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.is_file() && path.extension().and_then(OsStr::to_str)
            .is_some_and(|ext| ["cci", "3ds", "cxi", "cia"].iter().any(|candidate| ext.eq_ignore_ascii_case(candidate))))
        .min()
}

fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|error| error.to_string())?;
    let bin = exe.parent().ok_or("Could not locate the program's folder.")?;
    let mut cli = std::env::args_os().skip(1).peekable();

    #[cfg(windows)]
    if let Some(mode) = cli.peek().and_then(|arg| match arg.to_str()? {
        "--compiler-child" => Some(true),
        "--compiler-run" => Some(false),
        _ => None,
    }) {
        prepare::compiler_child(cli.skip(1), mode);
    }

    let mut dir = bin.to_owned();
    let mut preparing = false;
    let mut copy = None;
    let mut extra = Vec::new();
    while let Some(arg) = cli.next() {
        match arg.to_str() {
            Some("--help" | "-h") => {
                println!("{game} Recomp v{version}\n\
                    zakuro-standalone --prepare [--game=PATH] [--data-dir PATH]\n\
                    zakuro-standalone [--data-dir PATH] [--fullscreen] [--interpreter]", game = CONFIG.name, version = CONFIG.version);
                return Ok(());
            }
            Some("--prepare") => preparing = true,
            Some("--game") => copy = Some(PathBuf::from(cli.next().ok_or("--game requires a path.")?)),
            Some("--data-dir") => dir = PathBuf::from(cli.next().ok_or("--data-dir requires a path.")?),
            Some(arg) if arg.starts_with("--game=") => copy = Some(PathBuf::from(&arg[7..])),
            _ => extra.push(arg),
        }
    }
    let dir = std::path::absolute(dir).map_err(|error| error.to_string())?;
    if preparing {
        if !extra.is_empty() {
            return Err("Use --prepare with --game and --data-dir.".into());
        }
        return prepare::run(bin, &dir, copy.as_deref());
    }

    let Some(rom) = copy.or_else(|| saved_game(&dir)) else {
        let error = format!("No game in {}. Run the setup or use --prepare --game=PATH.", dir.join("game").display());
        message(&error);
        return Ok(());
    };
    let title = title_of(&rom).filter(|id| accepts(id)).ok_or("Choose a readable, decrypted copy with a supported title ID.")?;
    let lib = dir.join("recompiled").join(format!("{title}.{}", std::env::consts::DLL_EXTENSION));
    for sub in ["game", "recompiled", "saves", "textures", "cheats", "states", "logs", "data"] {
        std::fs::create_dir_all(dir.join(sub)).map_err(|error| format!("Could not create {sub}: {error}"))?;
    }

    // This runs on the main thread before starting any Zakuro or compiler threads.
    unsafe {
        let data = dir.join("data");
        std::env::set_var("APPDATA", &data);
        std::env::set_var("LOCALAPPDATA", data.join("cache"));
        if !cfg!(windows) {
            std::env::set_var("XDG_DATA_HOME", &data);
            std::env::set_var("XDG_CONFIG_HOME", &data);
            std::env::set_var("XDG_STATE_HOME", &data);
            std::env::set_var("XDG_CACHE_HOME", data.join("cache"));
        }
        std::env::set_var("ZAKURO_GAME_LAYOUT", "1");
        std::env::set_var("ZAKURO_WINDOW_TITLE", format!("{} Recomp v{}", CONFIG.name, CONFIG.version));
    }

    let mut args = vec![rom.into_os_string(), "--data".into(), dir.into_os_string()];
    if lib.is_file() {
        args.extend(["--recompiled".into(), lib.into_os_string()]);
    }
    args.extend(extra);
    let args = args.into_iter().map(|arg| arg.into_string().map_err(|_| "Zakuro requires Unicode arguments."))
        .collect::<Result<Vec<_>, _>>()?;
    zakuro::run_args(None, None, args.into_iter());
    Ok(())
}

#[cfg(windows)]
fn message(text: &str) {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn MessageBoxW(hwnd: *mut core::ffi::c_void, text: *const u16, caption: *const u16, flags: u32) -> i32;
    }
    let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    unsafe { MessageBoxW(core::ptr::null_mut(), wide(text).as_ptr(), wide(&CONFIG.name).as_ptr(), 0x30) };
}

#[cfg(not(windows))]
fn message(text: &str) {
    eprintln!("{text}");
}
