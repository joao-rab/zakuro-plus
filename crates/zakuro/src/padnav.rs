//! local: the menus driven by a controller: d pad and left stick move the focus, A presses what it is on, B goes
//! back, L and R change tabs. This turns what the controller holds into presses, the directions repeating while held.

use std::time::{Duration, Instant};

use zakuro_core::services::hid::{InputState, PadState};

/// how long a direction is held before it repeats, and how often it does then
const FIRST: Duration = Duration::from_millis(400);
const AGAIN: Duration = Duration::from_millis(110);
/// how far the left stick leans to count as a direction
const LEAN: f32 = 0.5;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Press {
    Up,
    Down,
    Left,
    Right,
    Confirm,
    Back,
    PreviousTab,
    NextTab,
}

const DIRECTIONS: [(PadState, Press); 4] =
    [(PadState::UP, Press::Up), (PadState::DOWN, Press::Down), (PadState::LEFT, Press::Left), (PadState::RIGHT, Press::Right)];
const BUTTONS: [(PadState, Press); 4] =
    [(PadState::A, Press::Confirm), (PadState::B, Press::Back), (PadState::L, Press::PreviousTab), (PadState::R, Press::NextTab)];

impl Press {
    /// confirm for back and back for confirm, the others as they are
    pub fn swapped(self) -> Press {
        match self {
            Press::Confirm => Press::Back,
            Press::Back => Press::Confirm,
            other => other,
        }
    }
}

#[derive(Default)]
pub struct PadNav {
    held: PadState,
    repeat: Option<Instant>,
    /// buttons held while a menu was up, kept from the game until let go
    kept: PadState,
}

/// what counts for the menus of what a controller holds, the left stick being a d pad too
pub fn held(state: &InputState) -> PadState {
    let mut held = state.buttons;
    for (leans, direction) in [
        (state.circle_y > LEAN, PadState::UP),
        (state.circle_y < -LEAN, PadState::DOWN),
        (state.circle_x < -LEAN, PadState::LEFT),
        (state.circle_x > LEAN, PadState::RIGHT),
    ] {
        if leans {
            held |= direction;
        }
    }
    held
}

impl PadNav {
    /// the presses since the last step
    pub fn step(&mut self, held: PadState, now: Instant) -> Vec<Press> {
        let new = held - self.held;
        self.held = held;
        let mut presses: Vec<Press> = BUTTONS.iter().filter(|(button, _)| new.contains(*button)).map(|&(_, press)| press).collect();
        let direction = DIRECTIONS.iter().find(|(button, _)| held.contains(*button));
        match direction {
            Some(&(button, press)) if new.contains(button) => {
                self.repeat = Some(now + FIRST);
                presses.push(press);
            }
            Some(&(_, press)) if self.repeat.is_some_and(|at| now >= at) => {
                self.repeat = Some(now + AGAIN);
                presses.push(press);
            }
            Some(_) => {}
            None => self.repeat = None,
        }
        presses
    }

    /// while a menu is up: what's held goes to it
    pub fn keep(&mut self, buttons: PadState) {
        self.kept = buttons;
    }

    /// what the game gets: not the buttons still held since the menu, like the B that closed it
    pub fn for_game(&mut self, mut state: InputState) -> InputState {
        self.kept &= state.buttons;
        state.buttons -= self.kept;
        state
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_press_counts_once_and_a_direction_repeats() {
        let mut nav = PadNav::default();
        let start = Instant::now();
        assert_eq!(nav.step(PadState::A | PadState::DOWN, start), [Press::Confirm, Press::Down]);
        assert_eq!(nav.step(PadState::A | PadState::DOWN, start + AGAIN), []);
        assert_eq!(nav.step(PadState::A | PadState::DOWN, start + FIRST), [Press::Down]);
        assert_eq!(nav.step(PadState::empty(), start + FIRST), []);
    }

    #[test]
    fn what_closed_the_menu_stays_from_the_game_until_let_go() {
        let mut nav = PadNav::default();
        let pressing = |buttons| InputState { buttons, ..InputState::default() };
        nav.keep(PadState::B);
        assert_eq!(nav.for_game(pressing(PadState::B | PadState::A)).buttons, PadState::A);
        assert_eq!(nav.for_game(pressing(PadState::empty())).buttons, PadState::empty());
        assert_eq!(nav.for_game(pressing(PadState::B)).buttons, PadState::B);
    }
}
