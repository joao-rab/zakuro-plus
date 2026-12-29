//! game controllers, any the system knows, read thru gilrs,
//! plus the Switch's Pro Controller via SDL3 on Windows and HID on macOS, see pro_controller

use gilrs::{Axis, Button, EventType, Gamepad, Gilrs};
use zakuro_core::services::hid::{InputState, PadState};

use crate::pro_controller::{is_pro_controller, Report};
use crate::settings::{PadButtons, RightStickDpad};
#[cfg(not(windows))]
use crate::pro_controller::Controllers;
#[cfg(windows)]
use crate::switch_windows::Controllers;

/// how far a stick has to lean b4 it counts, some rest a bit off center
const DEADZONE: f32 = 0.15;

pub struct Gamepads {
    /// none when the system couldn't be asked for controllers
    gilrs: Option<Gilrs>,
    buttons: PadButtons,
    /// Pro Controllers handled separately from gilrs
    pro: Controllers,
    /// the buttons they held at the last poll, to tell which got pressed since
    pro_held: Vec<Button>,
    /// local: the buttons held at the last poll, read from the controllers' state, for presses no event told of
    state_held: Vec<(Button, u32)>,
    /// local: buttons a held shortcut combination has, kept from the game while it's held
    suppressed: Vec<Button>,
}

/// local: every button a controller can have, to read from its state
const ALL: [Button; 19] = [
    Button::South, Button::East, Button::North, Button::West, Button::C, Button::Z,
    Button::LeftTrigger, Button::LeftTrigger2, Button::RightTrigger, Button::RightTrigger2,
    Button::Select, Button::Start, Button::Mode, Button::LeftThumb, Button::RightThumb,
    Button::DPadUp, Button::DPadDown, Button::DPadLeft, Button::DPadRight,
];

/// Avoid duplicate input when a dedicated Pro Controller reader is active.
fn left_out(pad: &Gamepad, reports: &[Report]) -> bool {
    // local: Windows also lists the Pro Controller as a nameless HID pad (no vendor, all zero uuid), a second
    // copy of it that SDL already reads
    let nameless = pad.vendor_id().is_none_or(|id| id == 0) && pad.uuid() == [0; 16];
    !reports.is_empty() && (nameless || is_pro_controller(pad.vendor_id(), pad.product_id(), pad.name()))
}

impl Gamepads {
    pub fn new(buttons: PadButtons) -> Gamepads {
        let gilrs = Gilrs::new()
            .inspect_err(|error| log::warn!("controllers are not available, {error}"))
            .ok();
        Gamepads { gilrs, buttons, pro: Controllers::new(), pro_held: Vec::new(), state_held: Vec::new(), suppressed: Vec::new() }
    }

    pub fn set_buttons(&mut self, buttons: PadButtons) {
        self.buttons = buttons;
    }

    /// takes in what the controllers did since the last call and returns the buttons pressed meanwhile
    /// local: the buttons pressed since the last poll, each w/ the controller's own number for it when the system
    /// knows no name for it (Unknown), read from the events and from the controllers' state both, once each
    pub fn poll(&mut self) -> Vec<(Button, Option<u32>)> {
        let mut pressed: Vec<(Button, Option<u32>)> = Vec::new();
        #[cfg(windows)]
        self.pro.poll();
        let reports = self.pro.reports();
        if let Some(gilrs) = &mut self.gilrs {
            while let Some(event) = gilrs.next_event() {
                match event.event {
                    EventType::Connected => {
                        let pad = gilrs.gamepad(event.id);
                        log::info!("controller connected, {} (mapping: {:?}, uuid {:02x?})", pad.name(), pad.mapping_source(), pad.uuid());
                    }
                    EventType::Disconnected => log::info!("controller disconnected"),
                    _ => {}
                }
            }
            // what each controller holds now, by its own button numbers, w/ the name the system gives each
            let mut held = Vec::new();
            for (_, pad) in gilrs.gamepads() {
                if left_out(&pad, &reports) {
                    continue;
                }
                for (code, data) in pad.state().buttons() {
                    if !data.is_pressed() {
                        continue;
                    }
                    let button = match pad.axis_or_btn_name(code) {
                        Some(gilrs::ev::AxisOrBtn::Btn(button)) => button,
                        _ => Button::Unknown,
                    };
                    held.push((button, code.into_u32()));
                }
                // buttons the system reads as named, some come only as a value past halfway
                for button in ALL {
                    if pad.is_pressed(button) && !held.iter().any(|(named, _)| *named == button) {
                        held.push((button, u32::MAX));
                    }
                }
            }
            for &(button, code) in &held {
                if !self.state_held.iter().any(|&(_, was)| was == code && code != u32::MAX)
                    && !(code == u32::MAX && self.state_held.iter().any(|&(was, _)| was == button))
                {
                    pressed.push((button, (button == Button::Unknown).then_some(code)));
                }
            }
            self.state_held = held;
        }
        let mut seen: Vec<(Button, Option<u32>)> = Vec::new();
        pressed.retain(|press| !seen.contains(press) && (press.0 != Button::Unknown || press.1.is_some()) && {
            seen.push(*press);
            true
        });
        let held: Vec<Button> = reports.iter().flat_map(|report| report.buttons.iter().copied()).collect();
        pressed.extend(held.iter().filter(|button| !self.pro_held.contains(button)).map(|&button| (button, None)));
        self.pro_held = held;
        pressed
    }

    /// local: the named buttons any controller holds now
    pub fn held(&self) -> Vec<Button> {
        let mut held: Vec<Button> = Vec::new();
        for button in ALL {
            if self.holding(button) {
                held.push(button);
            }
        }
        held
    }

    /// local: buttons kept from the game (a shortcut combination held), none to give them all back
    pub fn suppress(&mut self, buttons: Vec<Button>) {
        self.suppressed = buttons;
    }

    /// does a controller hold button down
    pub fn holding(&self, button: Button) -> bool {
        let reports = self.pro.reports();
        reports.iter().any(|report| report.buttons.contains(&button))
            || self.gilrs.as_ref().is_some_and(|gilrs| {
                gilrs.gamepads().any(|(_, pad)| !left_out(&pad, &reports) && pad.is_pressed(button))
            })
    }

    /// what the controllers hold down, over what the keyboard does
    pub fn apply(&self, state: InputState) -> InputState {
        self.apply_to_game(state, RightStickDpad::default())
    }

    pub fn apply_to_game(&self, mut state: InputState, dpad: RightStickDpad) -> InputState {
        let reports = self.pro.reports();
        for report in reports.iter() {
            for (button, bound) in self.buttons.map() {
                if report.buttons.contains(&bound) && !self.suppressed.contains(&bound) {
                    state.buttons.set(button, true);
                }
            }
            sticks(&mut state, report.left, report.right, dpad);
        }
        let Some(gilrs) = &self.gilrs else { return state };
        for (_, pad) in gilrs.gamepads() {
            if left_out(&pad, &reports) {
                continue;
            }
            let raw = self.buttons.raw_map();
            for (button, bound) in self.buttons.map() {
                if bound != Button::Unknown && pad.is_pressed(bound) && !self.suppressed.contains(&bound) {
                    state.buttons.set(button, true);
                }
            }
            // local: the bindings to a button the system has no name for, by its number
            if !raw.is_empty() {
                for (code, data) in pad.state().buttons() {
                    if data.is_pressed() {
                        for &(button, number) in &raw {
                            if number == code.into_u32() {
                                state.buttons.set(button, true);
                            }
                        }
                    }
                }
            }
            // the d pad of some controllers is a pair of axes
            let axis_dpad = [
                (PadState::RIGHT, pad.value(Axis::DPadX) > 0.5),
                (PadState::LEFT, pad.value(Axis::DPadX) < -0.5),
                (PadState::UP, pad.value(Axis::DPadY) > 0.5),
                (PadState::DOWN, pad.value(Axis::DPadY) < -0.5),
            ];
            for (button, held) in axis_dpad {
                if held {
                    state.buttons.set(button, true);
                }
            }
            let left = [pad.value(Axis::LeftStickX), pad.value(Axis::LeftStickY)];
            let right = [pad.value(Axis::RightStickX), pad.value(Axis::RightStickY)];
            sticks(&mut state, left, right, dpad);
        }
        state
    }
}

/// the left stick is the circle pad and the right one the C stick, up positive like the console has it,
/// each once it leans past the deadzone
fn sticks(state: &mut InputState, [x, y]: [f32; 2], [cx, cy]: [f32; 2], dpad: RightStickDpad) {
    if x.hypot(y) > DEADZONE {
        state.circle_x = x.clamp(-1.0, 1.0);
        state.circle_y = y.clamp(-1.0, 1.0);
    }
    if cx.hypot(cy) > DEADZONE {
        state.c_stick_x = cx.clamp(-1.0, 1.0);
        state.c_stick_y = cy.clamp(-1.0, 1.0);
    }
    if dpad.enabled {
        let x = if dpad.invert_x { -cx } else { cx };
        let y = if dpad.invert_y { -cy } else { cy };
        for (button, pressed) in [
            (PadState::RIGHT, x > 0.5), (PadState::LEFT, x < -0.5),
            (PadState::UP, y > 0.5), (PadState::DOWN, y < -0.5),
        ] {
            if pressed {
                state.buttons.insert(button);
            }
        }
    }
}

/// local: a controller button in a word or two, for combinations (L2 + R2)
pub fn short_name(button: Button) -> &'static str {
    match button {
        Button::South => "Face down",
        Button::East => "Face right",
        Button::North => "Face up",
        Button::West => "Face left",
        Button::LeftTrigger => "L1",
        Button::RightTrigger => "R1",
        Button::LeftTrigger2 => "L2",
        Button::RightTrigger2 => "R2",
        Button::Select => "Select",
        Button::Start => "Start",
        Button::Mode => "Home",
        Button::LeftThumb => "L3",
        Button::RightThumb => "R3",
        Button::DPadUp => "D-pad up",
        Button::DPadDown => "D-pad down",
        Button::DPadLeft => "D-pad left",
        Button::DPadRight => "D-pad right",
        Button::C => "C",
        Button::Z => "Z",
        Button::Unknown => "?",
    }
}

/// local: a combination as the Shortcuts tab shows it, "L2 + R2", or "unbound"
pub fn combo_name(buttons: &[Button]) -> String {
    if buttons.is_empty() {
        "unbound".to_owned()
    } else {
        buttons.iter().map(|&button| short_name(button)).collect::<Vec<_>>().join(" + ")
    }
}

/// a controller button as a person would call it
pub fn button_name(button: Button) -> &'static str {
    match button {
        Button::South => "Bottom face",
        Button::East => "Right face",
        Button::North => "Top face",
        Button::West => "Left face",
        Button::LeftTrigger => "LB / L1",
        Button::RightTrigger => "RB / R1",
        Button::LeftTrigger2 => "ZL / LT / L2",
        Button::RightTrigger2 => "ZR / RT / R2",
        Button::Select => "Select / Back / -",
        Button::Start => "Start / +",
        Button::Mode => "Home",
        Button::LeftThumb => "L3 / Left click",
        Button::RightThumb => "R3 / Right click",
        Button::DPadUp => "D-pad up",
        Button::DPadDown => "D-pad down",
        Button::DPadLeft => "D-pad left",
        Button::DPadRight => "D-pad right",
        Button::C => "C",
        Button::Z => "Z",
        Button::Unknown => "unknown",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn switch_press_is_captured_once_and_applied_until_release() {
        let mut pads = Gamepads {
            gilrs: None, buttons: PadButtons::default(), pro: Controllers::simulated(vec![]),
            pro_held: vec![], state_held: vec![], suppressed: vec![],
        };
        for physical in [Button::LeftThumb, Button::RightThumb, Button::LeftTrigger,
                         Button::RightTrigger, Button::LeftTrigger2, Button::RightTrigger2,
                         Button::Select, Button::Start, Button::DPadUp] {
            pads.pro = Controllers::simulated(vec![physical]);
            let presses = pads.poll();
            assert_eq!(presses, [(physical, None)]);
            assert!(pads.poll().is_empty());
            let mut bindings = PadButtons::default();
            bindings.start = presses[0].0;
            pads.set_buttons(bindings);
            assert!(pads.apply(InputState::default()).buttons.contains(PadState::START));
            pads.pro = Controllers::simulated(vec![]);
            assert!(pads.poll().is_empty());
            assert!(!pads.apply(InputState::default()).buttons.contains(PadState::START));
        }
    }

    #[test]
    fn physical_right_stick_mapping_is_optional_and_invertible() {
        for (mapping, expected) in [
            (RightStickDpad::default(), PadState::empty()),
            (RightStickDpad { enabled: true, ..RightStickDpad::default() }, PadState::RIGHT | PadState::UP),
            (RightStickDpad { enabled: true, invert_x: true, invert_y: true }, PadState::LEFT | PadState::DOWN),
        ] {
            let mut state = InputState::default();
            sticks(&mut state, [0.0, 0.0], [0.8, 0.7], mapping);
            assert_eq!(state.buttons, expected);
            assert_eq!((state.c_stick_x, state.c_stick_y), (0.8, 0.7));
        }
    }

    /// w/ no controller, or no way to ask for one, the keyboard's input goes thru as it was
    #[test]
    fn no_controller_leaves_the_keyboard_alone() {
        let gamepads = Gamepads::new(PadButtons::default());
        if gamepads.gilrs.as_ref().is_some_and(|gilrs| gilrs.gamepads().next().is_some()) {
            return;
        }
        let state = InputState { buttons: PadState::A, circle_x: 1.0, circle_y: 0.0, touch: Some((1, 2)), ..InputState::default() };
        let applied = gamepads.apply(state);
        assert_eq!(applied.buttons, PadState::A);
        assert_eq!((applied.circle_x, applied.circle_y, applied.touch), (1.0, 0.0, Some((1, 2))));
    }
}
