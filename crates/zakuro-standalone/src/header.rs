//! Some dumps carry a decrypted game under a header that still says encrypted (no NoCrypto flag, a newer key named).
//! Emulators and the recompiler refuse them. When the contents prove readable, the copy kept by the program gets the
//! two header bytes corrected; the player's file is never written.

use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::Path;

use sha2::{Digest, Sha256};

const UNIT: u64 = 0x200;

fn read_at(file: &mut File, offset: u64, len: usize) -> io::Result<Vec<u8>> {
    let mut bytes = vec![0; len];
    file.seek(SeekFrom::Start(offset))?;
    file.read_exact(&mut bytes)?;
    Ok(bytes)
}

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

/// a decrypted game under an "encrypted" header: where its NCCH starts, and its title id.
/// None for a copy that says it is decrypted, for a truly encrypted one, and for anything else.
pub fn mislabelled(path: &Path) -> Option<(u64, String)> {
    let mut file = File::open(path).ok()?;
    let start = read_at(&mut file, 0, 0x200).ok()?;
    let ncch = match &start[0x100..0x104] {
        b"NCSD" => word(&start, 0x120) as u64 * UNIT,
        b"NCCH" => 0,
        _ => return None,
    };
    let header = read_at(&mut file, ncch, 0x200).ok()?;
    if &header[0x100..0x104] != b"NCCH" || header[0x18F] & 0x04 != 0 {
        return None;
    }
    // the proof: .code matches the hash the ExeFS keeps of its decrypted bytes
    let exefs = ncch + word(&header, 0x1A0) as u64 * UNIT;
    let table = read_at(&mut file, exefs, 0x200).ok()?;
    let index = (0..10).find(|i| table[i * 16..i * 16 + 8] == *b".code\0\0\0")?;
    let (offset, size) = (word(&table, index * 16 + 8) as u64, word(&table, index * 16 + 12) as usize);
    if size == 0 || size > 64 << 20 {
        return None;
    }
    let code = read_at(&mut file, exefs + 0x200 + offset, size).ok()?;
    if Sha256::digest(&code)[..] != table[0x200 - (index + 1) * 32..0x200 - index * 32] {
        return None;
    }
    // and the RomFS, which can be encrypted on its own, starts as one
    if word(&header, 0x1B4) != 0 && header[0x18F] & 0x02 == 0 {
        let romfs = ncch + word(&header, 0x1B0) as u64 * UNIT;
        if read_at(&mut file, romfs, 4).ok()? != b"IVFC" {
            return None;
        }
    }
    Some((ncch, format!("{:016X}", u64::from_le_bytes(header[0x118..0x120].try_into().unwrap()))))
}

/// marks the NCCH at `ncch` as not encrypted, the way decryption tools leave it
pub fn mark_decrypted(path: &Path, ncch: u64) -> io::Result<()> {
    let mut file = OpenOptions::new().read(true).write(true).open(path)?;
    let flags = read_at(&mut file, ncch + 0x188, 8)?;
    for (at, value) in [(3, 0), (7, (flags[7] & !0x21) | 0x04)] {
        file.seek(SeekFrom::Start(ncch + 0x188 + at))?;
        file.write_all(&[value])?;
    }
    file.sync_all()
}
