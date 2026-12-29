# Zakuro Plus

Zakuro Plus is an experimental fork of [Zakuro](https://github.com/fearkov/zakuro), a Rust Nintendo 3DS emulator that supports ahead-of-time recompilation. It provides a shared runtime for game mods and standalone recompilation projects. The runtime uses upstream [3dsrecomp](https://github.com/fearkov/3dsrecomp) at the revision pinned in Cargo.lock.

## What's new

- Vulkan compute scaling for depth buffers when depth blits are unavailable, plus GPU transfers between compatible depth surfaces over the same guest memory.
- Live internal resolution changes, texture-pack switching and dumping, and orientation settings for individual pack folders.
- Configurable VSync, presentation pacing above the monitor refresh rate, and fast-forward with pitch-preserving audio.
- Rebindable shortcuts, controller navigation, Windows Switch Pro support through SDL3, and configurable window settings.
- CPU clock control, frame and memory tracing, and revalidation of recompiled code when loading save states.
- Infrastructure for verified game profiles, per-title settings and independent virtual refresh rates. This fork registers no built-in FPS profiles.

## Build and run

Clone this repository and build from its root with Rust and Cargo.

    cargo build --locked --release -p zakuro
    cargo run --locked --release -p zakuro -- /path/to/game.3ds

Use your own decrypted game copy. Run without a game path to open the library. Choose **Recompile** next to a title to build its native library with 3dsrecomp and a C compiler.

Windows testing used Rust 1.100.1 for x86-64 Windows GNU and external WinLibs MinGW GCC 16.2.0. The standalone Windows build that passed an in-game fast-forward retest used optimization level 3, full LTO, one codegen unit, and external linking. To reproduce those build settings, use PowerShell with that toolchain on PATH.

    $env:RUSTFLAGS = "-C link-self-contained=no"
    $env:CARGO_PROFILE_RELEASE_OPT_LEVEL = "3"
    $env:CARGO_PROFILE_RELEASE_LTO = "fat"
    $env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS = "1"
    cargo build --locked --release -p zakuro

Linux builds need pkg-config and the ALSA and udev development headers. macOS builds need the Xcode command-line tools. Vulkan on macOS also needs the Vulkan loader and MoltenVK.

## Create a game profile with an LLM

Texture packs and compatible mods can use the standard mod folders below. Add a Rust profile when the runtime itself needs to manage game-specific behavior, such as switching FPS targets.

1. **Establish a baseline.** Run your copy at its original rate. Record the title ID, region, update, and the behavior you want to change. Gather short traces or save states that make the behavior repeatable. See the [frame and memory tracer](crates/zakuro-core/src/trace.rs).
2. **Give the LLM the source and evidence.** Point it at the [profile registry](crates/zakuro-core/src/game_profile.rs) and its synthetic profile in the tests. Supply the title ID, verified instruction words from your local executable, and the trace that supports each proposed change.
3. **Register the profile.** Add a module in your port's source tree and register it in `PROFILES`. Match the title ID and verify expected executable instructions before enabling patches. Define the supported FPS targets, the virtual refresh for each target, and how the original behavior is restored.
4. **Validate in play.** Check movement, timers, animations, menus, and input at each supported rate. Switch rates in both directions and load a save state made at another rate. Verify that other titles and incompatible builds retain their defaults. Review the generated code before distributing it.

Example prompt

> Read the profile registry and an example profile. Use the title ID, verified instruction words and timing trace I supplied to propose a profile for this build. Explain each patch, guard it against mismatched builds, and include a way to restore stock behavior. Leave unverified addresses and rates out of the implementation. List the gameplay and save-state checks needed before release.

## Standalone ports

Use the [standalone template](templates/standalone) to build a dedicated executable with shared `--prepare` support. It accepts a decrypted game copy and prepares the native library in the player's data folder.

## Validation status

- **Windows x86-64:** compilation checks and automated tests passed for the frontend, core, interpreter and Vulkan renderer during fork development. Profile tests cover refresh isolation, build matching and save-state reapplication.
- **Standalone Windows:** preparation and recompilation passed with synthetic inputs. One standalone game was tested in play, including the full-LTO fast-forward retest.
- **Linux and macOS:** native builds and gameplay remain unverified for this fork.

[COMPATIBILITY.md](COMPATIBILITY.md) records upstream compatibility.

## Recompilation and mods

Games run faster with their code recompiled ahead of time by [3dsrecomp](https://github.com/fearkov/3dsrecomp), which comes with Zakuro: press Recompile next to a game in the library, once per game. It takes around ten minutes and needs a C compiler. If your computer has gcc or clang, Zakuro uses it, and if it has neither, Zakuro offers to download Zig, which comes with one and needs no installing, into its own folder. From then on Zakuro runs the recompiled code on its own, and anything it doesn't cover still goes through the interpreter. When a new version of Zakuro improves the recompiled code, the library shows a Recompile outdated button, which recompiles those games one after the other while you keep playing.

3dsrecomp also works on its own, from the terminal:

    cargo install --git https://github.com/fearkov/3dsrecomp --rev 730fbac3b104a904d1a3d2faab8b3c903fad7a09 --locked recomp3ds
    3dsrecomp build path/to/rom.3ds

--recompiled points it at another library, and --interpreter runs everything in the interpreter.

You can use mods too. Zakuro uses a layout compatible with many Luma3DS and Azahar mods. Each game has its own folder, `mods/<title ID>/`, inside Zakuro's data folder (`~/.local/share/zakuro/mods/` on Linux, `~/Library/Application Support/zakuro/mods/` on macOS, `%APPDATA%\zakuro\mods\` on Windows), and the Mods button next to the game in the library opens it for you:

- `romfs/` is for files that replace the game's own, or add new ones.
- `romfs_ext/` is for .ips and .bps patches to the game's files, and .stub files to remove one.
- `code.bin`, `code.ips` or `code.bps`, in the folder or in `exefs/`, change the game's code.
- `exheader.bin`, in the game's folder, replaces the game's exheader, which code mods that make the game's code longer come with.
- `textures/` is for texture packs made for Citra or Azahar. Put in it what the pack puts in `load/textures/<title ID>/`, its pack.json and its folders of PNGs.

If your mod changes the game's code, recompile the game with the mod already in its folder, and everything keeps running at full speed. Otherwise the parts the mod touches go through the interpreter and run slower, and if you recompiled the game before 0.2.19, the whole game goes through it until you recompile it again.

Texture packs need "Draw the 3D on the GPU", which is on by default. Their pictures load in the background, so the first time something shows up you may see the game's own texture for a moment. Only PNGs are read for now, which is what almost every pack uses.

Got updates or DLC for a game? Just drop them in the same folder as your games and Zakuro figures out which game they belong to, and uses them when you play it. They need to be decrypted, same as the games. If you have more than one update for the same game, it picks the newest. And if you recompiled the game before adding its update, recompile it again, or the parts the update changed will run slower.

Cheats work too, the same files Citra and Azahar use, so if you already have them there, just copy them over to the cheats folder in Zakuro's data folder. You can also turn them on and off, or paste a new one, from the Cheats button in the menu while you're playing.

For some games, the Cheats window also has a 60 FPS switch. It's a code someone from the community made (their name is right there), and the code is listed for a specific build, so it might not show up for your copy. One thing to know: most of these games count time in frames, so with 60 FPS on, the whole game runs twice as fast too. Great for grinding in Pokémon, maybe less so for everything else.

Controls:

| 3DS | Keyboard | Controller |
|---|---|---|
| A / B / X / Y | X / Z / S / A | Right / bottom / top / left face buttons |
| L / R | Q / W | LB / RB (L1 / R1) |
| Start / Select | Enter / Backspace | Start / Back (Select) |
| D-pad | Arrow keys | D-pad |
| Circle pad | I / J / K / L | Left stick |
| Touch screen | Mouse (click) | |
| Menu / Pause / Fullscreen | Esc / F1 / F11 | Home |

Keys and controller buttons can be changed in the settings. Xbox, PlayStation, Switch Pro and most other controllers work.

AI-assisted contributions need human review.

The runtime is MIT-licensed. See [LICENSE](LICENSE). The optional standalone crate carries its [own license](crates/zakuro-standalone/LICENSE).
