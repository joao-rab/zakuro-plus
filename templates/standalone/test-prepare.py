"""Test standalone preparation with synthetic NCCH headers and one ARM return."""
import hashlib
import os
from pathlib import Path
import struct
import subprocess
import sys
import tempfile


def fixture(path, title, decrypted):
    rom = bytearray(0x804)
    rom[0x100:0x104] = b"NCCH"
    struct.pack_into("<Q", rom, 0x118, title)
    rom[0x18B] = 1
    rom[0x18F] = 4 if decrypted else 0
    struct.pack_into("<I", rom, 0x1A0, 3)
    struct.pack_into("<III", rom, 0x210, 0x100000, 1, 4)
    rom[0x600:0x608] = b".code\0\0\0"
    struct.pack_into("<I", rom, 0x60C, 4)
    struct.pack_into("<I", rom, 0x800, 0xE12FFF1E)
    path.write_bytes(rom)
    return rom


program = Path(sys.argv[1]).resolve(strict=True)
help_output = subprocess.run([program, "--help"], capture_output=True, text=True, check=True, timeout=15)
assert "zakuro-standalone --prepare" in help_output.stdout
with tempfile.TemporaryDirectory(prefix="standalone fixtures ") as temporary:
    root = Path(temporary)
    data = root / "standalone data"
    env = os.environ.copy()
    suffix = "dll" if os.name == "nt" else "so"

    def prepare(*args, ok=True):
        result = subprocess.run([program, "--prepare", "--data-dir", data, *args],
                                cwd=root, env=env, capture_output=True, text=True, timeout=180)
        print(result.stdout, end="")
        print(result.stderr, end="")
        assert (result.returncode == 0) == ok, result
        return result

    wrong = root / "wrong title.cxi"
    encrypted = root / "encrypted.cxi"
    fixture_a = root / "Fixture A.cxi"
    fixture_b = root / "Fixture B.cxi"
    labelled = root / "already decrypted.cxi"
    fixture(wrong, 0x0004000000FFF300, True)
    fixture(encrypted, 0x0004000000FFF100, False)
    fixture(fixture_a, 0x0004000000FFF100, True)
    fixture(fixture_b, 0x0004000000FFF200, True)
    clear = fixture(labelled, 0x0004000000FFF200, False)
    clear[0x7E0:0x800] = hashlib.sha256(clear[0x800:0x804]).digest()
    labelled.write_bytes(clear)
    prepare(f"--game={wrong}", ok=False)
    prepare("--game", encrypted, ok=False)
    assert not (data / "prepared-version").exists()
    prepare("--game", fixture_b)
    assert (data / f"recompiled/0004000000FFF200.{suffix}").is_file()

    prepare("--game", labelled)
    kept = data / "game/game.3ds"
    assert kept.read_bytes()[0x18F] == 4 and labelled.read_bytes() == clear
    stale = data / "cache/prepare/interrupted"
    stale.parent.mkdir(parents=True)
    stale.write_text("abandoned work")
    prepare("--game", fixture_a)
    assert not stale.exists() and kept.read_bytes() == fixture_a.read_bytes()
    library = data / f"recompiled/0004000000FFF100.{suffix}"
    assert library.is_file()
    cheat = data / "cheats/0004000000FFF100.txt"
    assert not cheat.exists()
    cheat.parent.mkdir(exist_ok=True)
    cheat.write_text("custom cheat")
    assert "Already built" in prepare().stdout
    (data / "prepared-version").write_text("obsolete")
    assert "Ready to play" in prepare().stdout
    assert library.is_file() and cheat.read_text() == "custom cheat"
print("Standalone preparation passed for both synthetic title IDs.")
