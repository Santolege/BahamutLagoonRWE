/// Lightweight native Windows XInput gamepad poller (loads xinput1_4.dll dynamically).
#[repr(C)]
#[derive(Default)]
struct XInputGamepad {
    buttons: u16,
    left_trigger: u8,
    right_trigger: u8,
    thumb_lx: i16,
    thumb_ly: i16,
    thumb_rx: i16,
    thumb_ry: i16,
}

#[repr(C)]
#[derive(Default)]
struct XInputState {
    packet_number: u32,
    gamepad: XInputGamepad,
}

type XInputGetStateFn = unsafe extern "system" fn(u32, *mut XInputState) -> u32;

#[cfg(target_os = "windows")]
extern "system" {
    fn LoadLibraryA(name: *const u8) -> *mut std::ffi::c_void;
    fn GetProcAddress(
        module: *mut std::ffi::c_void,
        name: *const u8,
    ) -> *mut std::ffi::c_void;
}

pub struct GamepadReader {
    get_state: Option<XInputGetStateFn>,
}

impl GamepadReader {
    pub fn new() -> Self {
        #[cfg(target_os = "windows")]
        unsafe {
            let mut h = LoadLibraryA(b"xinput1_4.dll\0".as_ptr());
            if h.is_null() {
                h = LoadLibraryA(b"xinput9_1_0.dll\0".as_ptr());
            }
            if !h.is_null() {
                let p = GetProcAddress(h, b"XInputGetState\0".as_ptr());
                if !p.is_null() {
                    let f: XInputGetStateFn = std::mem::transmute(p);
                    return Self { get_state: Some(f) };
                }
            }
        }
        Self { get_state: None }
    }

    /// Returns SNES joypad bitmask (B, Y, Select, Start, Up, Down, Left, Right, A, X, L, R).
    pub fn poll_snes_buttons(&self) -> u16 {
        let Some(get_state) = self.get_state else {
            return 0;
        };
        let mut st = XInputState::default();
        let rc = unsafe { get_state(0, &mut st) };
        if rc != 0 {
            return 0;
        }
        let g = &st.gamepad;
        let mut out = 0u16;
        if (g.buttons & 0x0001) != 0 || g.thumb_ly > 12000 { out |= 1 << 11; } // Up
        if (g.buttons & 0x0002) != 0 || g.thumb_ly < -12000 { out |= 1 << 10; } // Down
        if (g.buttons & 0x0004) != 0 || g.thumb_lx < -12000 { out |= 1 << 9; } // Left
        if (g.buttons & 0x0008) != 0 || g.thumb_lx > 12000 { out |= 1 << 8; } // Right
        if (g.buttons & 0x0010) != 0 { out |= 1 << 12; } // Start
        if (g.buttons & 0x0020) != 0 { out |= 1 << 13; } // Back -> Select
        if (g.buttons & 0x0100) != 0 { out |= 1 << 5; } // LB -> L
        if (g.buttons & 0x0200) != 0 { out |= 1 << 4; } // RB -> R
        if (g.buttons & 0x1000) != 0 { out |= 1 << 15; } // Xbox A -> SNES B
        if (g.buttons & 0x2000) != 0 { out |= 1 << 7; } // Xbox B -> SNES A
        if (g.buttons & 0x4000) != 0 { out |= 1 << 14; } // Xbox X -> SNES Y
        if (g.buttons & 0x8000) != 0 { out |= 1 << 6; } // Xbox Y -> SNES X
        out
    }
}
