use bl_runtime::rom::RomImage;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InsnFlow {
    Fallthrough,
    /// Conditional branch: either jumps to `target` or falls through to `next`.
    Branch { target: u32 },
    /// Unconditional jump to `target`.
    Jump { target: u32 },
    /// Static subroutine call; returns to `next`.
    Call { target: u32 },
    /// SEP / REP with known immediate mask: transitions mx_state deterministically.
    StateChange { next_state: u8 },
    /// XCE / PLP / RTI / RTS / RTL / indirect jump / WAI / STP / BRK / COP / MVN / MVP.
    Terminal,
}

#[derive(Debug, Clone, Copy)]
pub struct DecodedInsn {
    pub pc24: u32,
    pub op: u8,
    pub len: u8,
    pub imm: [u8; 3],
    pub flow: InsnFlow,
}

#[inline]
pub fn state_m(mx: u8) -> bool {
    (mx & 0b100) != 0 || (mx & 0b010) != 0
}

#[inline]
pub fn state_x(mx: u8) -> bool {
    (mx & 0b100) != 0 || (mx & 0b001) != 0
}

#[inline]
pub fn state_e(mx: u8) -> bool {
    (mx & 0b100) != 0
}

pub fn insn_len(op: u8, mx: u8) -> u8 {
    let m8 = state_m(mx);
    let x8 = state_x(mx);
    match op {
        // 1-byte implied / accumulator / stack / flag
        0x08 | 0x0A | 0x0B | 0x18 | 0x1A | 0x1B | 0x28 | 0x2A | 0x2B | 0x38 | 0x3A | 0x3B
        | 0x40 | 0x48 | 0x4A | 0x4B | 0x58 | 0x5A | 0x5B | 0x60 | 0x68 | 0x6A | 0x6B | 0x78
        | 0x7A | 0x7B | 0x88 | 0x8A | 0x8B | 0x98 | 0x9A | 0x9B | 0xA8 | 0xAA | 0xAB | 0xB8
        | 0xBA | 0xBB | 0xC8 | 0xCA | 0xCB | 0xD8 | 0xDA | 0xDB | 0xE8 | 0xEA | 0xEB | 0xF8
        | 0xFA | 0xFB => 1,

        // Immediate M-dependent (2 if M=1 else 3)
        0x09 | 0x29 | 0x49 | 0x69 | 0x89 | 0xA9 | 0xC9 | 0xE9 => {
            if m8 { 2 } else { 3 }
        }

        // Immediate X-dependent (2 if X=1 else 3)
        0xA0 | 0xA2 | 0xC0 | 0xE0 => {
            if x8 { 2 } else { 3 }
        }

        // 2-byte instructions (DP, SR, branches, REP/SEP, BRK/COP/WDM, PEI)
        0x00 | 0x01 | 0x02 | 0x03 | 0x04 | 0x05 | 0x06 | 0x07 | 0x10 | 0x11 | 0x12 | 0x13
        | 0x14 | 0x15 | 0x16 | 0x17 | 0x21 | 0x23 | 0x24 | 0x25 | 0x26 | 0x27 | 0x30 | 0x31
        | 0x32 | 0x33 | 0x34 | 0x35 | 0x36 | 0x37 | 0x41 | 0x42 | 0x43 | 0x45 | 0x46 | 0x47
        | 0x50 | 0x51 | 0x52 | 0x53 | 0x55 | 0x56 | 0x57 | 0x61 | 0x63 | 0x64 | 0x65 | 0x66
        | 0x67 | 0x70 | 0x71 | 0x72 | 0x73 | 0x74 | 0x75 | 0x76 | 0x77 | 0x80 | 0x81 | 0x83
        | 0x84 | 0x85 | 0x86 | 0x87 | 0x90 | 0x91 | 0x92 | 0x93 | 0x94 | 0x95 | 0x96 | 0x97
        | 0xA1 | 0xA3 | 0xA4 | 0xA5 | 0xA6 | 0xA7 | 0xB0 | 0xB1 | 0xB2 | 0xB3 | 0xB4 | 0xB5
        | 0xB6 | 0xB7 | 0xC1 | 0xC2 | 0xC3 | 0xC4 | 0xC5 | 0xC6 | 0xC7 | 0xD0 | 0xD1 | 0xD2
        | 0xD3 | 0xD4 | 0xD5 | 0xD6 | 0xD7 | 0xE1 | 0xE2 | 0xE3 | 0xE4 | 0xE5 | 0xE6 | 0xE7
        | 0xF0 | 0xF1 | 0xF2 | 0xF3 | 0xF5 | 0xF6 | 0xF7 => 2,

        // 4-byte instructions (Long, Long,X, JSL, JML)
        0x0F | 0x1F | 0x22 | 0x2F | 0x3F | 0x4F | 0x5C | 0x5F | 0x6F | 0x7F | 0x8F | 0x9F
        | 0xAF | 0xBF | 0xCF | 0xDF | 0xEF | 0xFF => 4,

        // All remaining are 3-byte (Abs, Abs,X, Abs,Y, JSR, JMP, BRL, PER, PEA, MVN, MVP)
        _ => 3,
    }
}

pub fn decode_at(rom: &RomImage, pc24: u32, mx: u8) -> DecodedInsn {
    let bank = (pc24 >> 16) as u8;
    let pc = pc24 as u16;
    let op = rom.read_hirom(bank, pc);
    let len = insn_len(op, mx);
    let mut imm = [0u8; 3];
    for i in 1..len {
        imm[(i - 1) as usize] = rom.read_hirom(bank, pc.wrapping_add(i as u16));
    }
    let next_pc = pc.wrapping_add(len as u16);

    let flow = match op {
        // Conditional 8-bit branches
        0x10 | 0x30 | 0x50 | 0x70 | 0x90 | 0xB0 | 0xD0 | 0xF0 => {
            let rel = imm[0] as i8;
            let tgt = next_pc.wrapping_add(rel as i16 as u16);
            InsnFlow::Branch {
                target: ((bank as u32) << 16) | (tgt as u32),
            }
        }
        // BRA
        0x80 => {
            let rel = imm[0] as i8;
            let tgt = next_pc.wrapping_add(rel as i16 as u16);
            InsnFlow::Jump {
                target: ((bank as u32) << 16) | (tgt as u32),
            }
        }
        // BRL
        0x82 => {
            let rel = i16::from_le_bytes([imm[0], imm[1]]);
            let tgt = next_pc.wrapping_add(rel as u16);
            InsnFlow::Jump {
                target: ((bank as u32) << 16) | (tgt as u32),
            }
        }
        // JMP abs
        0x4C => {
            let tgt = u16::from_le_bytes([imm[0], imm[1]]);
            InsnFlow::Jump {
                target: ((bank as u32) << 16) | (tgt as u32),
            }
        }
        // JML long
        0x5C => {
            let tgt = u16::from_le_bytes([imm[0], imm[1]]);
            let tbank = imm[2];
            InsnFlow::Jump {
                target: ((tbank as u32) << 16) | (tgt as u32),
            }
        }
        // JSR abs
        0x20 => {
            let tgt = u16::from_le_bytes([imm[0], imm[1]]);
            InsnFlow::Call {
                target: ((bank as u32) << 16) | (tgt as u32),
            }
        }
        // JSL long
        0x22 => {
            let tgt = u16::from_le_bytes([imm[0], imm[1]]);
            let tbank = imm[2];
            InsnFlow::Call {
                target: ((tbank as u32) << 16) | (tgt as u32),
            }
        }
        // REP imm
        0xC2 => {
            if state_e(mx) {
                InsnFlow::StateChange { next_state: 0b111 }
            } else {
                let mut ns = mx;
                if (imm[0] & 0x20) != 0 { ns &= !0b010; }
                if (imm[0] & 0x10) != 0 { ns &= !0b001; }
                InsnFlow::StateChange { next_state: ns }
            }
        }
        // SEP imm
        0xE2 => {
            if state_e(mx) {
                InsnFlow::StateChange { next_state: 0b111 }
            } else {
                let mut ns = mx;
                if (imm[0] & 0x20) != 0 { ns |= 0b010; }
                if (imm[0] & 0x10) != 0 { ns |= 0b001; }
                InsnFlow::StateChange { next_state: ns }
            }
        }
        // Terminals (unknown target or unknown next mx_state)
        0x00 | 0x02 | 0x28 | 0x40 | 0x44 | 0x54 | 0x60 | 0x6B | 0x6C | 0x7C | 0xCB | 0xDB
        | 0xDC | 0xFB | 0xFC => InsnFlow::Terminal,
        _ => InsnFlow::Fallthrough,
    };

    DecodedInsn {
        pc24,
        op,
        len,
        imm,
        flow,
    }
}
