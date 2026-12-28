//! local: a frame pacing tracer, to find where a game holds itself at 30 FPS.
//! On with the environment variable ZAKURO_TRACE_FRAMES=1. Every 300 refreshes (5 seconds) the log gets:
//!   - how many refreshes (vblanks) went by and how many new pictures the top screen got: 60 a second is 60 FPS,
//!     30 a second means the game shows each picture for two refreshes
//!   - the waits the game made (svcWaitSynchronization1/N, svcSleepThread), counted by the code that made them:
//!     pc is the system call, lr the code that called it. A 30 FPS game usually waits twice per picture somewhere,
//!     and the caller that waits about 60 times a second is the frame limiter's way in
//!   - the changes to the words a cheat or a setting may hold, when ZAKURO_TRACE_WATCH lists addresses
//!     (hex, comma separated): each one is read every refresh and every new value is logged
//! What to do with it is in the kit's CONTEXT.md, "Finding a 30 FPS lock".

use std::collections::HashMap;
use std::sync::Mutex;

struct Trace {
    vblanks: u32,
    pictures: u32,
    last_top: u32,
    /// (kind, pc, lr, the next two return addresses found on the stack, the address an arbiter waits on)
    waits: HashMap<(&'static str, u32, u32, u32, u32, u32), u32>,
    watch: Vec<(u32, Option<u32>)>,
}

static TRACE: Mutex<Option<Trace>> = Mutex::new(None);
static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();

/// is the tracer on
pub fn on() -> bool {
    *ON.get_or_init(|| {
        let on = std::env::var("ZAKURO_TRACE_FRAMES").is_ok_and(|v| v == "1");
        if on {
            let watch = std::env::var("ZAKURO_TRACE_WATCH")
                .unwrap_or_default()
                .split(',')
                .filter_map(|word| u32::from_str_radix(word.trim().trim_start_matches("0x"), 16).ok())
                .map(|addr| (addr, None))
                .collect();
            *TRACE.lock().unwrap() = Some(Trace { vblanks: 0, pictures: 0, last_top: 0, waits: HashMap::new(), watch });
            // ZAKURO_TRACE_PCS: up to 4 guest functions whose calls get counted by caller (interpreter only)
            let pcs: Vec<u32> = std::env::var("ZAKURO_TRACE_PCS")
                .unwrap_or_default()
                .split(',')
                .filter_map(|word| u32::from_str_radix(word.trim().trim_start_matches("0x"), 16).ok())
                .collect();
            for (slot, pc) in zakuro_cpu::watch::PCS.iter().zip(&pcs) {
                slot.store(*pc, std::sync::atomic::Ordering::Relaxed);
            }
            // ZAKURO_TRACE_WRITES: a word whose writes get counted by the instr writing it
            let writes = std::env::var("ZAKURO_TRACE_WRITES").ok().and_then(|word| u32::from_str_radix(word.trim().trim_start_matches("0x"), 16).ok());
            if let Some(at) = writes {
                zakuro_cpu::watch::WRITE_AT.store(at, std::sync::atomic::Ordering::Relaxed);
            }
            let reads = std::env::var("ZAKURO_TRACE_READS").ok().and_then(|word| u32::from_str_radix(word.trim().trim_start_matches("0x"), 16).ok());
            if let Some(at) = reads {
                zakuro_cpu::watch::READ_AT.store(at, std::sync::atomic::Ordering::Relaxed);
            }
            zakuro_cpu::watch::ON.store(!pcs.is_empty() || writes.is_some() || reads.is_some(), std::sync::atomic::Ordering::Relaxed);
            log::info!("frame trace on");
        }
        if let Some(hz) = std::env::var("ZAKURO_REFRESH").ok().and_then(|v| v.parse().ok()) {
            crate::set_refresh_hz(hz);
        }
        on
    })
}

/// a wait the game made, w/ the system call's address, its caller, the callers before it (return addresses
/// found on the stack: words right after a BL or BLX) and, for an address arbiter, the address it waits on
pub fn wait(kind: &'static str, system: &mut crate::System, address: u32) {
    if !on() {
        return;
    }
    let (pc, lr, sp) = (system.cpu.regs[15], system.cpu.regs[14], system.cpu.regs[13]);
    let mut found = [0u32; 2];
    let mut n = 0;
    for i in 0..64u32 {
        if n == 2 {
            break;
        }
        let word = system.memory.peek32(sp.wrapping_add(i * 4));
        if !(0x0010_0000..0x0100_0000).contains(&word) || word & 3 != 0 || word == lr {
            continue;
        }
        let before = system.memory.peek32(word - 4);
        // BL / BLX imm (cond 0..E or F), BLX reg
        let bl = (before & 0x0F00_0000) == 0x0B00_0000 || (before & 0xFE00_0000) == 0xFA00_0000;
        let blx = (before & 0x0FFF_FFF0) == 0x012F_FF30;
        if bl || blx {
            found[n] = word;
            n += 1;
        }
    }
    if let Some(trace) = TRACE.lock().unwrap().as_mut() {
        *trace.waits.entry((kind, pc, lr, found[0], found[1], address)).or_default() += 1;
    }
}

/// the top screen shows the picture at left
pub fn picture(screen: u32, left: u32) {
    if screen != 0 || !on() {
        return;
    }
    if let Some(trace) = TRACE.lock().unwrap().as_mut() {
        if left != trace.last_top {
            trace.last_top = left;
            trace.pictures += 1;
        }
    }
}

/// a refresh went by; read reads a word of the game's memory, for the watched addresses
pub fn vblank(mut read: impl FnMut(u32) -> u32) {
    if !on() {
        return;
    }
    let mut guard = TRACE.lock().unwrap();
    let Some(trace) = guard.as_mut() else { return };
    trace.vblanks += 1;
    for (addr, last) in trace.watch.iter_mut() {
        let value = read(*addr);
        if *last != Some(value) {
            log::info!("frame trace: [{addr:08X}] = {value:08X} at refresh {}", trace.vblanks);
            *last = Some(value);
        }
    }
    if trace.vblanks % 300 != 0 {
        return;
    }
    let seconds = 5.0;
    let mut waits: Vec<_> = trace.waits.drain().collect();
    waits.sort_by(|a, b| b.1.cmp(&a.1));
    let list: Vec<String> = waits
        .iter()
        .take(14)
        .map(|((kind, pc, lr, c1, c2, address), n)| {
            let at = if *address != 0 { format!(" on {address:08X}") } else { String::new() };
            format!("{kind}{at} pc {pc:08X} lr {lr:08X} < {c1:08X} < {c2:08X}: {:.1}/s", *n as f32 / seconds)
        })
        .collect();
    log::info!(
        "frame trace: {:.1} pictures a second on the top screen, {} refreshes; waits: {}",
        trace.pictures as f32 / seconds,
        300,
        list.join("; ")
    );
    trace.pictures = 0;
    drop(guard);
    // local: the watched functions' calls by caller, w/ the float at +8 of the last r0 (an animation's step)
    let mut hits = zakuro_cpu::watch::take();
    hits.sort();
    for ((pc, lr), (n, r0)) in hits {
        let word = read(r0.wrapping_add(8));
        log::info!(
            "frame trace: call {pc:08X} from {lr:08X}: {:.1}/s, last r0 {r0:08X}, [r0+8] {:.4}",
            n as f32 / seconds,
            f32::from_bits(word)
        );
    }
}
