//! Per-title settings backed by a verified guest executable.
use serde::{Deserialize, Serialize};

use crate::{cheats, memory::Memory, refresh_cycles, System};

/// One supported game FPS target and the virtual display rate it requires.
#[derive(Clone, Copy)]
pub struct Rate {
    pub fps: u32,
    pub refresh_hz: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RightStickDpad {
    pub enabled: bool,
    pub invert_x: bool,
    pub invert_y: bool,
}

pub struct Profile {
    pub rates: &'static [Rate],
    pub default_fps: u32,
    pub right_stick_dpad: RightStickDpad,
    patch_name: &'static str,
    patch: fn(u32) -> Vec<String>,
}

impl Profile {
    pub fn select(&self, requested: Option<u32>) -> Rate {
        self.rates.iter().copied().find(|rate| Some(rate.fps) == requested)
            .unwrap_or_else(|| self.rates.iter().copied().find(|rate| rate.fps == self.default_fps).expect("profile default is supported"))
    }
}

struct Registration {
    title_ids: &'static [u64],
    expected_words: &'static [(u32, u32)],
    profile: &'static Profile,
}

// Ports can register their own verified builds in their source tree.
const PROFILES: &[Registration] = &[];

fn detect_in(registrations: &[Registration], program_id: u64, memory: &mut Memory) -> Option<&'static Profile> {
    registrations.iter().find(|entry| {
        entry.title_ids.contains(&program_id)
            && !entry.expected_words.is_empty()
            && entry.expected_words.iter().all(|&(address, word)| memory.peek32(address) == word)
    }).map(|entry| entry.profile)
}

pub(crate) fn detect(program_id: u64, memory: &mut Memory) -> Option<&'static Profile> {
    detect_in(PROFILES, program_id, memory)
}

impl System {
    pub fn game_profile(&self) -> Option<&'static Profile> {
        self.game_profile
    }

    /// Apply a supported target or the profile's default, without changing other systems.
    pub fn set_frame_rate(&mut self, saved: Option<u32>) -> Option<u32> {
        let profile = self.game_profile?;
        let rate = profile.select(saved);
        let existing = self.cheats.iter().position(cheats::Cheat::is_managed);
        if self.frame_rate == Some(rate.fps) && existing.is_some() {
            return Some(rate.fps);
        }

        let mut cheat = cheats::Cheat::new(profile.patch_name, (profile.patch)(rate.fps), Vec::new());
        cheat.builtin = true;
        cheat.managed = true;
        cheat.enabled = true;
        if let Some(index) = existing {
            cheat.overwrote = std::mem::take(&mut self.cheats[index].overwrote);
            self.cheats[index] = cheat;
        } else {
            self.cheats.push(cheat);
        }
        let cycles = refresh_cycles(rate.refresh_hz);
        if self.frame_cycles != cycles {
            self.frame_cycles = cycles;
            self.next_frame_boundary = self.cpu.cycles.saturating_add(cycles);
        }
        self.frame_rate = Some(rate.fps);
        cheats::run_managed(self);
        log::info!("frame rate {}: virtual display at {} Hz", rate.fps, rate.refresh_hz);
        Some(rate.fps)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::{MemoryRegion, MemoryState, Permission};
    use crate::services::tests::system_with_thread;

    const WORD: u32 = 0x0800_0000;
    static PROFILE: Profile = Profile {
        rates: &[Rate { fps: 30, refresh_hz: 60 }, Rate { fps: 120, refresh_hz: 120 }],
        default_fps: 30,
        right_stick_dpad: RightStickDpad { enabled: false, invert_x: false, invert_y: false },
        patch_name: "Frame rate (Zakuro)",
        patch: |fps| vec![format!("{WORD:08X} {fps:08X}")],
    };

    #[test]
    fn profiles_require_a_matching_title_and_executable_words() {
        let (mut system, _) = system_with_thread();
        let page = system.memory.phys.allocate(MemoryRegion::Application, 0x1000).unwrap();
        system.memory.map(WORD, page.addr, 0x1000, Permission::RW, MemoryState::Private);
        const TITLE: u64 = 0x0004_0000_00FF_F100;
        const GUARD: u32 = 0xE1A0_0000;
        let entries = [Registration {
            title_ids: &[TITLE],
            expected_words: &[(WORD, GUARD)],
            profile: &PROFILE,
        }];
        assert!(detect_in(&entries, TITLE, &mut system.memory).is_none());
        system.memory.write_bytes(WORD, &GUARD.to_le_bytes());
        assert!(detect_in(&entries, 0, &mut system.memory).is_none());
        assert!(detect(TITLE, &mut system.memory).is_none());
        let profile = detect_in(&entries, TITLE, &mut system.memory).unwrap();
        assert_eq!(profile.select(None).fps, 30);
        assert_eq!(profile.select(Some(120)).refresh_hz, 120);
    }

    #[test]
    fn loading_a_state_keeps_the_current_rate_and_reapplies_only_managed_code() {
        let (mut system, _) = system_with_thread();
        let (other, _) = system_with_thread();
        let other_cycles = other.cycles_per_frame();
        system.game_profile = Some(&PROFILE);
        let page = system.memory.phys.allocate(MemoryRegion::Application, 0x1000).unwrap();
        system.memory.map(WORD, page.addr, 0x1000, Permission::RW, MemoryState::Private);
        let mut player = cheats::Cheat::new(PROFILE.patch_name, vec!["08000004 0000ABCD".into()], Vec::new());
        player.enabled = true;
        system.cheats.push(player);

        assert_eq!(system.set_frame_rate(Some(120)), Some(120));
        assert_eq!(system.cycles_per_frame(), refresh_cycles(120));
        assert_eq!(other.cycles_per_frame(), other_cycles);
        assert_eq!(system.memory.peek32(WORD), 120);
        assert_eq!(system.memory.peek32(WORD + 4), 0);
        assert!(!system.cheats[0].is_managed());

        let saved = system.save_state().unwrap();
        assert_eq!(system.set_frame_rate(Some(30)), Some(30));
        system.load_state(&saved).unwrap();
        assert_eq!(system.memory.peek32(WORD), 30);
        assert_eq!(system.memory.peek32(WORD + 4), 0);
        assert_eq!(system.next_frame_boundary - system.cpu.cycles, refresh_cycles(60));
        cheats::run(&mut system);
        assert_eq!(system.memory.peek32(WORD + 4), 0xABCD);
    }
}
