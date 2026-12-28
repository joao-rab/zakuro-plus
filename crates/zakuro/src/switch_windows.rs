//! Switch Pro on Windows. Only load the SDL3 library next to the executable.
//! The same snapshot feeds rebinding, the Controls preview and gameplay.
use crate::pro_controller::{Report, NINTENDO, PRO_CONTROLLER};
use gilrs::Button;
use libloading::Library;
use std::{ffi::c_void, time::{Instant, Duration}};

type Pad = *mut c_void;
const GAMEPAD: u32 = 0x2000;
const BUTTONS: [Button; 16] = [
    Button::South, Button::East, Button::West, Button::North,
    Button::Select, Button::Mode, Button::Start, Button::LeftThumb,
    Button::RightThumb, Button::LeftTrigger, Button::RightTrigger,
    Button::DPadUp, Button::DPadDown, Button::DPadLeft, Button::DPadRight, Button::C,
];

struct Sdl {
    pump: unsafe extern "C" fn(),
    flush: unsafe extern "C" fn(u32, u32),
    list: unsafe extern "C" fn(*mut i32) -> *mut u32,
    free: unsafe extern "C" fn(*mut c_void),
    vendor: unsafe extern "C" fn(u32) -> u16,
    product: unsafe extern "C" fn(u32) -> u16,
    open: unsafe extern "C" fn(u32) -> Pad,
    connected: unsafe extern "C" fn(Pad) -> bool,
    button: unsafe extern "C" fn(Pad, i32) -> bool,
    axis: unsafe extern "C" fn(Pad, i32) -> i16,
    close: unsafe extern "C" fn(Pad),
    quit: unsafe extern "C" fn(u32),
    _library: Library,
}

impl Sdl {
    fn load() -> Option<Self> {
        let path = std::env::current_exe().ok()?.with_file_name("SDL3.dll");
        // Resolve every SDL3 symbol before initialization. Keep the module alive until Drop.
        unsafe {
            let lib = Library::new(path).ok()?;
            let init = *lib.get::<unsafe extern "C" fn(u32) -> bool>(b"SDL_InitSubSystem").ok()?;
            let api = Sdl {
                pump: *lib.get(b"SDL_PumpEvents").ok()?,
                flush: *lib.get(b"SDL_FlushEvents").ok()?,
                list: *lib.get(b"SDL_GetGamepads").ok()?,
                free: *lib.get(b"SDL_free").ok()?,
                vendor: *lib.get(b"SDL_GetGamepadVendorForID").ok()?,
                product: *lib.get(b"SDL_GetGamepadProductForID").ok()?,
                open: *lib.get(b"SDL_OpenGamepad").ok()?,
                connected: *lib.get(b"SDL_GamepadConnected").ok()?,
                button: *lib.get(b"SDL_GetGamepadButton").ok()?,
                axis: *lib.get(b"SDL_GetGamepadAxis").ok()?,
                close: *lib.get(b"SDL_CloseGamepad").ok()?,
                quit: *lib.get(b"SDL_QuitSubSystem").ok()?,
                _library: lib,
            };
            init(GAMEPAD).then_some(api)
        }
    }
}

pub struct Controllers {
    api: Option<Sdl>,
    pads: Vec<(u32, Pad)>,
    next_scan: Instant,
    current: Vec<Report>,
}

impl Controllers {
    pub fn new() -> Self {
        let api = Sdl::load();
        if api.is_none() {
            log::warn!("SDL3 gamepad support unavailable, using gilrs");
        }
        Self { api, pads: Vec::new(), next_scan: Instant::now(), current: Vec::new() }
    }

    #[cfg(test)]
    pub fn simulated(buttons: Vec<Button>) -> Self {
        let report = Report { buttons, ..Default::default() };
        Self { api: None, pads: Vec::new(), next_scan: Instant::now(), current: vec![report] }
    }

    pub fn reports(&self) -> &[Report] {
        &self.current
    }

    pub fn poll(&mut self) {
        let Some(api) = &self.api else { return };
        // Winit owns the window. SDL is only used here, on the main thread.
        unsafe {
            (api.pump)();
            (api.flush)(0, 0xffff);
            self.pads.retain(|&(_, pad)| {
                if (api.connected)(pad) { return true; }
                (api.close)(pad);
                log::info!("SDL3 Switch Pro disconnected");
                false
            });
            let now = Instant::now();
            if now >= self.next_scan {
                self.next_scan = now + Duration::from_millis(500);
                let mut count = 0;
                let ids = (api.list)(&mut count);
                if !ids.is_null() {
                    for &id in std::slice::from_raw_parts(ids, count.max(0) as usize) {
                        if self.pads.iter().any(|&(known, _)| known == id)
                            || (api.vendor)(id) != NINTENDO || (api.product)(id) != PRO_CONTROLLER {
                            continue;
                        }
                        let pad = (api.open)(id);
                        if !pad.is_null() {
                            self.pads.push((id, pad));
                            log::info!("SDL3 Switch Pro connected (057e:2009)");
                        }
                    }
                    (api.free)(ids.cast());
                }
            }
            self.current.clear();
            for &(_, pad) in &self.pads {
                self.current.push(snapshot(|i| (api.button)(pad, i), |i| (api.axis)(pad, i)));
            }
        }
    }
}

impl Drop for Controllers {
    fn drop(&mut self) {
        if let Some(api) = &self.api {
            unsafe {
                for &(_, pad) in &self.pads { (api.close)(pad); }
                (api.quit)(GAMEPAD);
            }
        }
    }
}

fn snapshot(down: impl Fn(i32) -> bool, axis: impl Fn(i32) -> i16) -> Report {
    let mut buttons = Vec::new();
    for (i, button) in BUTTONS.into_iter().enumerate() {
        if down(i as i32) { buttons.push(button); }
    }
    if axis(4) > 16383 { buttons.push(Button::LeftTrigger2); }
    if axis(5) > 16383 { buttons.push(Button::RightTrigger2); }
    let stick = |i| [axis(i) as f32 / 32768.0, -(axis(i+1) as f32) / 32768.0];
    Report { buttons, left: stick(0), right: stick(2) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::PadButtons;
    use zakuro_core::services::hid::PadState;

    #[test]
    fn shoulders_stick_clicks_and_directions() {
        let report = snapshot(|i| (7..=14).contains(&i), |i| [16384,-16384,-16384,16384,32767,32767][i as usize]);
        assert_eq!(report.buttons, [
            Button::LeftThumb, Button::RightThumb, Button::LeftTrigger, Button::RightTrigger,
            Button::DPadUp, Button::DPadDown, Button::DPadLeft, Button::DPadRight,
            Button::LeftTrigger2, Button::RightTrigger2,
        ]);
        assert_eq!(report.left, [0.5, 0.5]);
        assert_eq!(report.right, [-0.5, -0.5]);
        assert_eq!(snapshot(|_| false, |_| 0), Report::default());
    }

    #[test]
    #[ignore = "requires SDL3.dll beside the test binary and a connected Switch Pro"]
    fn connected_switch_pro() {
        let mut pads = Controllers::new();
        assert!(pads.api.is_some(), "SDL3 initialization failed");
        for _ in 0..30 {
            pads.poll();
            if !pads.reports().is_empty() { return; }
            std::thread::sleep(Duration::from_millis(100));
        }
        panic!("No Switch Pro report received");
    }

    #[test]
    fn switch_defaults_and_rebinding() {
        let mut bindings = PadButtons::default();
        for (i, expected) in [(1, PadState::A), (0, PadState::B), (3, PadState::X),
                              (2, PadState::Y), (6, PadState::START), (4, PadState::SELECT)] {
            let report = snapshot(|n| n == i, |_| 0);
            let mapped = bindings.map().into_iter().find(|(_, b)| report.buttons.contains(b)).unwrap();
            assert_eq!(mapped.0, expected);
        }
        bindings.start = snapshot(|i| i == 4, |_| 0).buttons[0];
        bindings.select = snapshot(|i| i == 6, |_| 0).buttons[0];
        let saved = toml::to_string(&bindings).unwrap();
        let restored: PadButtons = toml::from_str(&saved).unwrap();
        assert_eq!((restored.start, restored.select), (Button::Select, Button::Start));
    }
}
