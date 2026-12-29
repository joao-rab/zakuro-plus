//! Standalone setup. The same portable program prepares and plays the game.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use recomp3ds::build::{self, Event, Options};
use recomp3ds::compile::Compiler;
use recomp3ds::rom::Title;

// Bump this when the recompiler or the data it builds changes.
const BUILD_VERSION: &str = "1";

pub fn run(bin: &Path, data: &Path, input: Option<&Path>) -> Result<(), String> {
    // Both readers detect the container by its header, including a decrypted CIA.
    let kept = data.join("game/game.3ds");
    let stamp = data.join("prepared-version");
    let cache = data.join("cache");
    let work = cache.join("prepare");
    fs::create_dir_all(&cache).map_err(fs_error)?;
    let lock = OpenOptions::new().read(true).write(true).create(true).truncate(false)
        .open(cache.join("prepare.lock")).map_err(fs_error)?;
    lock.try_lock().map_err(|err| format!("Could not lock the build. If another setup is running, wait for it to finish. {err}"))?;
    // An interrupted setup can leave scratch files behind.
    remove_work(&work).map_err(|err| format!("Could not clean previous build files: {err}"))?;
    println!("progress 0.02 Checking the game copy");
    let mut source = input.unwrap_or(&kept);
    // A decrypted game whose header says encrypted: work on a copy with the header corrected.
    let staged_rom = work.join("game.3ds");
    if let Some((ncch, id)) = crate::header::mislabelled(source).filter(|(_, id)| crate::accepts(id)) {
        println!("The header of this copy says encrypted, but {id} is already decrypted: correcting the header in the kept copy");
        fs::create_dir_all(&work).map_err(fs_error)?;
        fs::copy(source, &staged_rom).map_err(fs_error)?;
        crate::header::mark_decrypted(&staged_rom, ncch).map_err(fs_error)?;
        source = &staged_rom;
    }
    let check = |path: &Path| {
        let title = Title::load(path).map_err(|err| format!("Choose a readable, decrypted 3DS copy. {err}"))?;
        let id = format!("{:016X}", title.program_id());
        if !crate::accepts(&id) {
            return Err(format!("Unsupported title ID {id}. Expected {}.", crate::CONFIG.title_ids.join(", ")));
        }
        Ok(id)
    };
    let id = check(source)?;
    // (the library and the hints are named after the copy's own title id)
    let lib = data.join("recompiled").join(format!("{id}.{}", std::env::consts::DLL_EXTENSION));

    let same_copy = source == kept || kept.is_file() && same_file_contents(source, &kept).unwrap_or(false);
    if same_copy && lib.is_file() && fs::read_to_string(&stamp).as_deref().ok() == Some(BUILD_VERSION) {
        remove_work(&work).map_err(fs_error)?;
        println!("progress 1 Already built");
        return Ok(());
    }

    fs::create_dir_all(work.join("data/3dsrecomp")).map_err(fs_error)?;
    let hints = data.join("recompiled").join(format!("{id}.hints"));
    if hints.is_file() && same_copy {
        fs::copy(&hints, work.join("data/3dsrecomp").join(hints.file_name().unwrap())).map_err(fs_error)?;
    }
    // This process only prepares. The compiler, its temp files and its caches all stay in scratch.
    unsafe {
        for name in ["APPDATA", "XDG_DATA_HOME", "XDG_CONFIG_HOME", "XDG_STATE_HOME"] {
            std::env::set_var(name, work.join("data"));
        }
        for name in ["LOCALAPPDATA", "XDG_CACHE_HOME", "TMPDIR", "TEMP", "TMP"] {
            std::env::set_var(name, &work);
        }
        std::env::set_var("ZIG_GLOBAL_CACHE_DIR", work.join("zig-global"));
        std::env::set_var("ZIG_LOCAL_CACHE_DIR", work.join("zig-local"));
    }
    // A Zig placed beside the program, else a C compiler on this computer, else Zig downloaded into scratch for this
    // build only (the releases don't carry it: it is about 100 MB). Zig is pinned, checked against its SHA-256.
    let zig = match bundled_zig(bin) {
        bundled if bundled.is_file() => Some(bundled),
        _ => None,
    };
    // The Windows setup passes the compiler the player picked (gcc, clang or zig)
    let picked = std::env::var_os("ZAKURO_PREPARE_CC").filter(|path| !path.is_empty()).map(PathBuf::from);
    let compiler = match (picked, zig) {
        (Some(picked), _) => picked_compiler(picked)?,
        (None, Some(zig)) => zig_compiler(zig)?,
        (None, None) => match Compiler::find() {
            Some(compiler) => compiler,
            None => {
                let size = zakuro::zig::download_size().ok_or("No C compiler found, and there is no Zig download for this system. Install gcc or clang, or set CC.")?;
                println!("progress 0.06 Downloading the C compiler (Zig, {} MB)", size / 1_000_000);
                let shown = std::cell::Cell::new(0u32);
                let progress = |done: f32| {
                    let percent = (done * 100.0) as u32;
                    if percent > shown.get() {
                        shown.set(percent);
                        println!("progress {:.3} Downloading the C compiler (Zig, {percent}%)", 0.06 + 0.04 * done);
                    }
                };
                let tools = work.join("tools");
                zakuro::zig::download(&tools, &progress, &AtomicBool::new(false))
                    .map_err(|err| format!("No C compiler found, and Zig could not be downloaded: {err}. Check the connection, or install gcc or clang, or set CC."))?;
                zig_compiler(downloaded_zig(&tools))?
            }
        },
    };
    let rom = if same_copy {
        &kept
    } else {
        println!("progress 0.05 Keeping a copy for future updates");
        // (a corrected copy is staged already)
        if source != staged_rom {
            fs::copy(source, &staged_rom).map_err(fs_error)?;
        }
        &staged_rom
    };
    println!("progress 0.1 Analyzing the game");
    let out = work.join("out");
    let options = Options { dir: Some(&out), compiler: Some(compiler), ..Options::default() };
    let built = build::build(rom, &options, &|event| match event {
        Event::Generated { .. } => println!("progress 0.2 Compiling native code"),
        Event::Compiled { done, total } => println!("progress {:.3} Compiling native code ({done}/{total})", 0.2 + 0.7 * done as f32 / total.max(1) as f32),
        Event::Built { .. } => println!("progress 0.92 Installing the compiled library"),
        Event::Note(note) => println!("{note}"),
        Event::Installed(_) => (),
    })?;

    // Install only complete files. Until the final stamp is written, a retry builds again.
    fs::create_dir_all(kept.parent().unwrap()).map_err(fs_error)?;
    fs::create_dir_all(lib.parent().unwrap()).map_err(fs_error)?;
    if stamp.exists() {
        fs::remove_file(&stamp).map_err(fs_error)?;
    }
    fs::rename(built, &lib).map_err(fs_error)?;
    if !same_copy {
        fs::rename(&staged_rom, &kept).map_err(fs_error)?;
        if hints.exists() {
            fs::remove_file(hints).map_err(fs_error)?;
        }
    }
    fs::write(work.join("prepared-version"), BUILD_VERSION).map_err(fs_error)?;
    fs::rename(work.join("prepared-version"), stamp).map_err(fs_error)?;
    remove_work(&work).map_err(fs_error)?;
    println!("progress 1 Ready to play");
    Ok(())
}

fn remove_work(path: &Path) -> io::Result<()> {
    match fs::remove_dir_all(path) {
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

fn zig_name() -> &'static str {
    if cfg!(windows) { "zig.exe" } else { "zig" }
}

fn bundled_zig(bin: &Path) -> PathBuf {
    bin.join("tools/zig").join(zig_name())
}

fn downloaded_zig(tools: &Path) -> PathBuf {
    tools.join("zig-0.17.0").join(zig_name())
}

/// the compiler the player picked in the setup; zig as zig cc, gcc and clang as they are
fn picked_compiler(path: PathBuf) -> Result<Compiler, String> {
    if !path.is_file() {
        return Err(format!("The C compiler {} was not found.", path.display()));
    }
    let name = path.file_stem().map(|stem| stem.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    if name == "zig" {
        return zig_compiler(path);
    }
    println!("C compiler: {}", path.display());
    if cfg!(windows) {
        let program = path.to_str().ok_or("The compiler's path is not valid Unicode.")?.to_owned();
        Ok(Compiler::new(std::env::current_exe().map_err(fs_error)?, &["--compiler-run", &program]))
    } else {
        Ok(Compiler::new(path, &[]))
    }
}

/// zig cc; on Windows through this program, so compiling opens no console window per C file
fn zig_compiler(zig: PathBuf) -> Result<Compiler, String> {
    if cfg!(windows) {
        let zig = zig.to_str().ok_or("The compiler's path is not valid Unicode.")?.to_owned();
        Ok(Compiler::new(std::env::current_exe().map_err(fs_error)?, &["--compiler-child", &zig]))
    } else {
        Ok(Compiler::new(zig, &["cc"]))
    }
}

#[cfg(windows)]
pub fn compiler_child(mut args: impl Iterator<Item = std::ffi::OsString>, zig_cc: bool) -> ! {
    use std::os::windows::process::CommandExt;

    // Compilers are console programs. Recompiling from the GUI must not open a console per C file.
    // --compiler-child runs zig as zig cc, --compiler-run runs gcc or clang as it is.
    let Some(program) = args.next() else {
        eprintln!("--compiler-child needs the compiler's path");
        std::process::exit(2);
    };
    let mut command = std::process::Command::new(program);
    if zig_cc {
        command.arg("cc");
    }
    let status = command
        .args(args)
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .status();
    match status {
        Ok(status) => std::process::exit(status.code().unwrap_or(1)),
        Err(err) => {
            eprintln!("Could not run the bundled C compiler: {err}");
            std::process::exit(1);
        }
    }
}

fn fs_error(err: io::Error) -> String {
    format!("Could not prepare the game's data folder: {err}")
}

fn same_file_contents(a: &Path, b: &Path) -> io::Result<bool> {
    let (mut a, mut b) = (File::open(a)?, File::open(b)?);
    let mut remaining = a.metadata()?.len();
    if remaining != b.metadata()?.len() {
        return Ok(false);
    }
    let (mut lhs, mut rhs) = (vec![0; 65536], vec![0; 65536]);
    while remaining != 0 {
        let size = remaining.min(lhs.len() as u64) as usize;
        a.read_exact(&mut lhs[..size])?;
        b.read_exact(&mut rhs[..size])?;
        if lhs[..size] != rhs[..size] {
            return Ok(false);
        }
        remaining -= size as u64;
    }
    Ok(true)
}
