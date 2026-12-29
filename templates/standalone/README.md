# Standalone template

Edit [game.toml](game.toml) with your title name, version and verified title IDs. The IDs in the example are synthetic fixtures. Build from the workspace root with `cargo build --release --locked -p zakuro-standalone`.

Distribute the resulting executable with the applicable notices. On Windows, place SDL3.dll beside the executable if you want SDL3 controller support. A graphical installer can call the same preparation command.

    zakuro-standalone --prepare --game="/path/to/your/game.3ds" --data-dir "/path/to/port"
    zakuro-standalone --data-dir "/path/to/port"

The default data directory is beside the executable. Use a writable directory with packaged read-only files. Run `--prepare` again without `--game` to reuse the kept copy. Preparation uses an installed C compiler or downloads Zig if needed. Set `ZAKURO_PREPARE_CC` to select a compiler by path.

The template builds no title-specific behavior. Add a game profile separately if your release needs one. The standalone preparation code was adapted from the standalone game kit and is GPL-3.0-or-later. See the license in the standalone crate and the workspace license for the runtime.

Run `python templates/standalone/test-prepare.py /path/to/zakuro-standalone` with the example config to test the setup without launching a game.

Archive a compiled executable with the notices using `python templates/standalone/package.py path/to/executable dist/my-port`. The archive contains binaries and notices. Publish the matching sources and your kit configuration alongside it.
