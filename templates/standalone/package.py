"""Archive a compiled standalone game and its license notices."""
import argparse
from pathlib import Path
import shutil
import tempfile

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("binary", type=Path)
parser.add_argument("output", type=Path, help="Archive path without the .zip or .tar.gz suffix")
parser.add_argument("--sdl3", type=Path, help="Optional directory containing SDL3.dll and SDL3-LICENSE.txt")
args = parser.parse_args()
root = Path(__file__).resolve().parents[2]
fmt = "zip" if args.binary.suffix.lower() == ".exe" else "gztar"
with tempfile.TemporaryDirectory() as directory:
    stage = Path(directory) / args.output.name
    stage.mkdir()
    shutil.copy2(args.binary, stage)
    shutil.copyfile(root / "LICENSE", stage / "Zakuro-LICENSE.txt")
    shutil.copyfile(root / "crates/zakuro-standalone/LICENSE", stage / "Standalone-LICENSE.txt")
    shutil.copyfile(Path(__file__).with_name("game.toml"), stage / "game.toml")
    if args.sdl3:
        for file in ("SDL3.dll", "SDL3-LICENSE.txt"):
            shutil.copyfile(args.sdl3 / file, stage / file)
    args.output.parent.mkdir(parents=True, exist_ok=True)
    print(shutil.make_archive(str(args.output.resolve()), fmt, directory, stage.name))
