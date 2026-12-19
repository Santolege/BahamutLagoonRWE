use crate::dsp::SnesDsp;

/// Standard 64-byte SNES SPC700 IPL Boot ROM ($FFC0..$FFFF).
#[cfg(feature = "portable")]
static LOCAL_IPL: std::sync::OnceLock<[u8; 64]> = std::sync::OnceLock::new();

#[cfg(feature = "portable")]
pub fn load_ipl() -> Result<(), String> {
    use sha2::{Digest, Sha256};
    let path = std::env::var_os("BL_SPC700_IPL").map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::env::current_exe().unwrap().with_file_name("spc700-ipl.bin"));
    let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    if bytes.len() != 64 || format!("{:x}", Sha256::digest(&bytes)) != "c95f88b299030d5afa55b1031e2b5ef2dff650c4b4e6bb6f8b1359436521278f" {
        return Err("Invalid SPC700 IPL".into());
    }
    LOCAL_IPL.get_or_init(|| bytes.try_into().unwrap());
    Ok(())
}

#[cfg(not(feature = "portable"))]
const IPL_ROM: &[u8; 64] = include_bytes!(concat!(env!("OUT_DIR"), "/spc700-ipl.bin"));

const PSW_N: u8 = 0x80;
const PSW_V: u8 = 0x40;
const PSW_P: u8 = 0x20;
const PSW_B: u8 = 0x10;
const PSW_H: u8 = 0x08;
const PSW_I: u8 = 0x04;
const PSW_Z: u8 = 0x02;
const PSW_C: u8 = 0x01;

#[derive(Default)]
struct Timer {
    enabled: bool,
    target: u8,
    stage1: u32,
    stage2: u8,
    counter: u8,
}

pub struct Spc700 {
    pub aram: Box<[u8; 0x10000]>,
    pub dsp: SnesDsp,
    pub a: u8,
    pub x: u8,
    pub y: u8,
    pub sp: u8,
    pub pc: u16,
    pub psw: u8,

    // I/O ports
    pub cpu_to_apu: [u8; 4],
    pub apu_to_cpu: [u8; 4],
    pub ipl_enabled: bool,
    pub dsp_addr: u8,
    timers: [Timer; 3],
    pub cycles: u64,
    pub sleeping: bool,
}

impl Default for Spc700 {
    fn default() -> Self {
        Self::new()
    }
}

impl Spc700 {
    pub fn new() -> Self {
        Self {
            aram: Box::new([0u8; 0x10000]),
            dsp: SnesDsp::new(),
            a: 0,
            x: 0,
            y: 0,
            sp: 0xEF,
            pc: 0xFFC0,
            psw: 0x02,
            cpu_to_apu: [0; 4],
            apu_to_cpu: [0; 4],
            ipl_enabled: true,
            dsp_addr: 0,
            timers: [Timer::default(), Timer::default(), Timer::default()],
            cycles: 0,
            sleeping: false,
        }
    }

    pub fn cpu_read_port(&self, port: usize) -> u8 {
        self.apu_to_cpu[port & 3]
    }

    pub fn cpu_write_port(&mut self, port: usize, val: u8) {
        self.cpu_to_apu[port & 3] = val;
    }

    #[inline]
    fn dp(&self, off: u8) -> u16 {
        if (self.psw & PSW_P) != 0 {
            0x0100 | (off as u16)
        } else {
            off as u16
        }
    }

    #[inline]
    fn fetch_dp(&mut self) -> u16 {
        let off = self.fetch8();
        self.dp(off)
    }

    #[inline]
    fn fetch_dp_x(&mut self) -> u16 {
        let off = self.fetch8().wrapping_add(self.x);
        self.dp(off)
    }

    #[inline]
    fn fetch_dp_y(&mut self) -> u16 {
        let off = self.fetch8().wrapping_add(self.y);
        self.dp(off)
    }

    #[inline]
    fn flag(&self, m: u8) -> bool {
        (self.psw & m) != 0
    }

    #[inline]
    fn set_flag(&mut self, m: u8, c: bool) {
        if c { self.psw |= m; } else { self.psw &= !m; }
    }

    #[inline]
    fn set_nz(&mut self, v: u8) {
        self.set_flag(PSW_Z, v == 0);
        self.set_flag(PSW_N, (v & 0x80) != 0);
    }

    #[inline]
    fn set_nz16(&mut self, v: u16) {
        self.set_flag(PSW_Z, v == 0);
        self.set_flag(PSW_N, (v & 0x8000) != 0);
    }

    #[inline]
    fn ya(&self) -> u16 {
        ((self.y as u16) << 8) | (self.a as u16)
    }

    #[inline]
    fn set_ya(&mut self, v: u16) {
        self.a = v as u8;
        self.y = (v >> 8) as u8;
    }

    pub fn read(&mut self, addr: u16) -> u8 {
        match addr {
            0x00F0 | 0x00F1 => 0,
            0x00F2 => self.dsp_addr,
            0x00F3 => self.dsp.read(self.dsp_addr),
            0x00F4..=0x00F7 => self.cpu_to_apu[(addr - 0x00F4) as usize],
            0x00F8 | 0x00F9 => self.aram[addr as usize],
            0x00FA..=0x00FC => 0,
            0x00FD..=0x00FF => {
                let idx = (addr - 0x00FD) as usize;
                let v = self.timers[idx].counter & 0x0F;
                self.timers[idx].counter = 0;
                v
            }
            0xFFC0..=0xFFFF if self.ipl_enabled => {
                #[cfg(feature = "portable")]
                let ipl = LOCAL_IPL.get().expect("SPC700 IPL not initialized");
                #[cfg(not(feature = "portable"))]
                let ipl = IPL_ROM;
                ipl[(addr - 0xFFC0) as usize]
            },
            _ => self.aram[addr as usize],
        }
    }

    pub fn write(&mut self, addr: u16, val: u8) {
        self.aram[addr as usize] = val;
        match addr {
            0x00F1 => {
                for i in 0..3 {
                    let en = (val & (1 << i)) != 0;
                    if en && !self.timers[i].enabled {
                        self.timers[i].stage2 = 0;
                        self.timers[i].counter = 0;
                    }
                    self.timers[i].enabled = en;
                }
                if (val & 0x10) != 0 {
                    self.cpu_to_apu[0] = 0;
                    self.cpu_to_apu[1] = 0;
                }
                if (val & 0x20) != 0 {
                    self.cpu_to_apu[2] = 0;
                    self.cpu_to_apu[3] = 0;
                }
                self.ipl_enabled = (val & 0x80) != 0;
            }
            0x00F2 => self.dsp_addr = val,
            0x00F3 => self.dsp.write(self.dsp_addr, val, &self.aram),
            0x00F4..=0x00F7 => self.apu_to_cpu[(addr - 0x00F4) as usize] = val,
            0x00FA..=0x00FC => self.timers[(addr - 0x00FA) as usize].target = val,
            _ => {}
        }
    }

    #[inline]
    fn fetch8(&mut self) -> u8 {
        let v = self.read(self.pc);
        self.pc = self.pc.wrapping_add(1);
        v
    }

    #[inline]
    fn fetch16(&mut self) -> u16 {
        let lo = self.fetch8();
        let hi = self.fetch8();
        u16::from_le_bytes([lo, hi])
    }

    #[inline]
    fn read16_dp(&mut self, off: u8) -> u16 {
        let lo = self.read(self.dp(off));
        let hi = self.read(self.dp(off.wrapping_add(1)));
        u16::from_le_bytes([lo, hi])
    }

    #[inline]
    fn push8(&mut self, v: u8) {
        self.write(0x0100 | (self.sp as u16), v);
        self.sp = self.sp.wrapping_sub(1);
    }

    #[inline]
    fn pull8(&mut self) -> u8 {
        self.sp = self.sp.wrapping_add(1);
        self.read(0x0100 | (self.sp as u16))
    }

    #[inline]
    fn push16(&mut self, v: u16) {
        self.push8((v >> 8) as u8);
        self.push8(v as u8);
    }

    #[inline]
    fn pull16(&mut self) -> u16 {
        let lo = self.pull8();
        let hi = self.pull8();
        u16::from_le_bytes([lo, hi])
    }

    fn branch(&mut self, cond: bool) -> u32 {
        let rel = self.fetch8() as i8;
        if cond {
            self.pc = self.pc.wrapping_add(rel as i16 as u16);
            4
        } else {
            2
        }
    }

    fn adc(&mut self, a: u8, b: u8) -> u8 {
        let c = if self.flag(PSW_C) { 1u16 } else { 0 };
        let sum = a as u16 + b as u16 + c;
        let res = sum as u8;
        self.set_flag(PSW_C, sum > 0xFF);
        self.set_flag(PSW_V, ((!(a ^ b) & (a ^ res)) & 0x80) != 0);
        self.set_flag(PSW_H, ((a & 0x0F) + (b & 0x0F) + c as u8) > 0x0F);
        self.set_nz(res);
        res
    }

    fn sbc(&mut self, a: u8, b: u8) -> u8 {
        let c = if self.flag(PSW_C) { 0i16 } else { 1 };
        let diff = a as i16 - b as i16 - c;
        let res = diff as u8;
        self.set_flag(PSW_C, diff >= 0);
        self.set_flag(PSW_V, (((a ^ b) & (a ^ res)) & 0x80) != 0);
        self.set_flag(PSW_H, (a & 0x0F) as i16 - (b & 0x0F) as i16 - c >= 0);
        self.set_nz(res);
        res
    }

    fn cmp(&mut self, a: u8, b: u8) {
        self.set_flag(PSW_C, a >= b);
        self.set_nz(a.wrapping_sub(b));
    }

    fn asl(&mut self, v: u8) -> u8 {
        self.set_flag(PSW_C, (v & 0x80) != 0);
        let r = v << 1;
        self.set_nz(r);
        r
    }

    fn lsr(&mut self, v: u8) -> u8 {
        self.set_flag(PSW_C, (v & 1) != 0);
        let r = v >> 1;
        self.set_nz(r);
        r
    }

    fn rol(&mut self, v: u8) -> u8 {
        let c = if self.flag(PSW_C) { 1 } else { 0 };
        self.set_flag(PSW_C, (v & 0x80) != 0);
        let r = (v << 1) | c;
        self.set_nz(r);
        r
    }

    fn ror(&mut self, v: u8) -> u8 {
        let c = if self.flag(PSW_C) { 0x80 } else { 0 };
        self.set_flag(PSW_C, (v & 1) != 0);
        let r = (v >> 1) | c;
        self.set_nz(r);
        r
    }

    fn tick_timers(&mut self, cyc: u32) {
        const DIVS: [u32; 3] = [128, 128, 16]; // 8 kHz, 8 kHz, 64 kHz at 1.024 MHz
        for i in 0..3 {
            let t = &mut self.timers[i];
            t.stage1 += cyc;
            while t.stage1 >= DIVS[i] {
                t.stage1 -= DIVS[i];
                if t.enabled {
                    t.stage2 = t.stage2.wrapping_add(1);
                    if t.stage2 == t.target {
                        t.stage2 = 0;
                        t.counter = (t.counter + 1) & 0x0F;
                    }
                }
            }
        }
    }

    pub fn run_cycles(&mut self, target_cycles: u32) {
        let mut ran = 0u32;
        while ran < target_cycles {
            let c = self.step();
            ran += c;
            self.tick_timers(c);
            self.dsp.tick(c, &self.aram);
        }
    }

    fn alu_binary(&mut self, group: u8, lhs: u8, rhs: u8) -> Option<u8> {
        match group {
            0 => { let r = lhs | rhs; self.set_nz(r); Some(r) } // OR
            1 => { let r = lhs & rhs; self.set_nz(r); Some(r) } // AND
            2 => { let r = lhs ^ rhs; self.set_nz(r); Some(r) } // EOR
            3 => { self.cmp(lhs, rhs); None }                   // CMP
            4 => Some(self.adc(lhs, rhs)),                      // ADC
            5 => Some(self.sbc(lhs, rhs)),                      // SBC
            _ => None,
        }
    }

    pub fn step(&mut self) -> u32 {
        if self.sleeping {
            self.cycles += 2;
            return 2;
        }
        let op = self.fetch8();
        let lo = op & 0x0F;
        let hi = op >> 4;

        let cyc: u32 = match op {
            0x00 => 2, // NOP
            // TCALL 0..15 (0x01, 0x11, ..., 0xF1)
            x if (x & 0x0F) == 0x01 => {
                let n = (x >> 4) as u16;
                let vec = 0xFFDE - n * 2;
                let target = u16::from_le_bytes([self.read(vec), self.read(vec + 1)]);
                self.push16(self.pc);
                self.pc = target;
                8
            }
            // SET1 dp.b (0x02, 0x22, ..., 0xE2)
            x if (x & 0x1F) == 0x02 => {
                let b = x >> 5;
                let a = self.fetch_dp();
                let v = self.read(a) | (1 << b);
                self.write(a, v);
                4
            }
            // CLR1 dp.b (0x12, 0x32, ..., 0xF2)
            x if (x & 0x1F) == 0x12 => {
                let b = x >> 5;
                let a = self.fetch_dp();
                let v = self.read(a) & !(1 << b);
                self.write(a, v);
                4
            }
            // BBS dp.b, rel (0x03, 0x23, ..., 0xE3)
            x if (x & 0x1F) == 0x03 => {
                let b = x >> 5;
                let a = self.fetch_dp();
                let cond = (self.read(a) & (1 << b)) != 0;
                self.branch(cond) + 3
            }
            // BBC dp.b, rel (0x13, 0x33, ..., 0xF3)
            x if (x & 0x1F) == 0x13 => {
                let b = x >> 5;
                let a = self.fetch_dp();
                let cond = (self.read(a) & (1 << b)) == 0;
                self.branch(cond) + 3
            }

            // Standard ALU groups: OR(0), AND(1), EOR(2), CMP(3), ADC(4), SBC(5)
            0x04..=0x09 | 0x14..=0x19
            | 0x24..=0x29 | 0x34..=0x39
            | 0x44..=0x49 | 0x54..=0x59
            | 0x64..=0x69 | 0x74..=0x79
            | 0x84..=0x89 | 0x94..=0x99
            | 0xA4..=0xA9 | 0xB4..=0xB9 => {
                let grp = hi >> 1;
                let odd = (hi & 1) != 0;
                match (odd, lo) {
                    (false, 0x4) => {
                        let a = self.fetch_dp();
                        let rhs = self.read(a);
                        if let Some(r) = self.alu_binary(grp, self.a, rhs) { self.a = r; }
                        3
                    }
                    (false, 0x5) => {
                        let a = self.fetch16();
                        let rhs = self.read(a);
                        if let Some(r) = self.alu_binary(grp, self.a, rhs) { self.a = r; }
                        4
                    }
                    (false, 0x6) => {
                        let a = self.dp(self.x);
                        let rhs = self.read(a);
                        if let Some(r) = self.alu_binary(grp, self.a, rhs) { self.a = r; }
                        3
                    }
                    (false, 0x7) => {
                        let off = self.fetch8().wrapping_add(self.x);
                        let a = self.read16_dp(off);
                        let rhs = self.read(a);
                        if let Some(r) = self.alu_binary(grp, self.a, rhs) { self.a = r; }
                        6
                    }
                    (false, 0x8) => {
                        let rhs = self.fetch8();
                        if let Some(r) = self.alu_binary(grp, self.a, rhs) { self.a = r; }
                        2
                    }
                    (false, 0x9) => {
                        let src = self.fetch_dp();
                        let dst = self.fetch_dp();
                        let rhs = self.read(src);
                        let lhs = self.read(dst);
                        if let Some(r) = self.alu_binary(grp, lhs, rhs) { self.write(dst, r); }
                        6
                    }
                    (true, 0x4) => {
                        let a = self.fetch_dp_x();
                        let rhs = self.read(a);
                        if let Some(r) = self.alu_binary(grp, self.a, rhs) { self.a = r; }
                        4
                    }
                    (true, 0x5) => {
                        let a = self.fetch16().wrapping_add(self.x as u16);
                        let rhs = self.read(a);
                        if let Some(r) = self.alu_binary(grp, self.a, rhs) { self.a = r; }
                        5
                    }
                    (true, 0x6) => {
                        let a = self.fetch16().wrapping_add(self.y as u16);
                        let rhs = self.read(a);
                        if let Some(r) = self.alu_binary(grp, self.a, rhs) { self.a = r; }
                        5
                    }
                    (true, 0x7) => {
                        let off = self.fetch8();
                        let a = self.read16_dp(off).wrapping_add(self.y as u16);
                        let rhs = self.read(a);
                        if let Some(r) = self.alu_binary(grp, self.a, rhs) { self.a = r; }
                        6
                    }
                    (true, 0x8) => {
                        let imm = self.fetch8();
                        let dst = self.fetch_dp();
                        let lhs = self.read(dst);
                        if let Some(r) = self.alu_binary(grp, lhs, imm) { self.write(dst, r); }
                        5
                    }
                    (true, 0x9) => {
                        let dst = self.dp(self.x);
                        let src = self.dp(self.y);
                        let lhs = self.read(dst);
                        let rhs = self.read(src);
                        if let Some(r) = self.alu_binary(grp, lhs, rhs) { self.write(dst, r); }
                        5
                    }
                    _ => 2,
                }
            }

            // Branches
            0x2F => self.branch(true),
            0x10 => self.branch(!self.flag(PSW_N)),
            0x30 => self.branch(self.flag(PSW_N)),
            0x50 => self.branch(!self.flag(PSW_V)),
            0x70 => self.branch(self.flag(PSW_V)),
            0x90 => self.branch(!self.flag(PSW_C)),
            0xB0 => self.branch(self.flag(PSW_C)),
            0xD0 => self.branch(!self.flag(PSW_Z)),
            0xF0 => self.branch(self.flag(PSW_Z)),

            // Shifts / RMW / INC / DEC
            0x1C => { self.a = self.asl(self.a); 2 }
            0x0B => { let a = self.fetch_dp(); let v = self.read(a); let r = self.asl(v); self.write(a, r); 4 }
            0x1B => { let a = self.fetch_dp_x(); let v = self.read(a); let r = self.asl(v); self.write(a, r); 5 }
            0x0C => { let a = self.fetch16(); let v = self.read(a); let r = self.asl(v); self.write(a, r); 5 }

            0x3C => { self.a = self.rol(self.a); 2 }
            0x2B => { let a = self.fetch_dp(); let v = self.read(a); let r = self.rol(v); self.write(a, r); 4 }
            0x3B => { let a = self.fetch_dp_x(); let v = self.read(a); let r = self.rol(v); self.write(a, r); 5 }
            0x2C => { let a = self.fetch16(); let v = self.read(a); let r = self.rol(v); self.write(a, r); 5 }

            0x5C => { self.a = self.lsr(self.a); 2 }
            0x4B => { let a = self.fetch_dp(); let v = self.read(a); let r = self.lsr(v); self.write(a, r); 4 }
            0x5B => { let a = self.fetch_dp_x(); let v = self.read(a); let r = self.lsr(v); self.write(a, r); 5 }
            0x4C => { let a = self.fetch16(); let v = self.read(a); let r = self.lsr(v); self.write(a, r); 5 }

            0x7C => { self.a = self.ror(self.a); 2 }
            0x6B => { let a = self.fetch_dp(); let v = self.read(a); let r = self.ror(v); self.write(a, r); 4 }
            0x7B => { let a = self.fetch_dp_x(); let v = self.read(a); let r = self.ror(v); self.write(a, r); 5 }
            0x6C => { let a = self.fetch16(); let v = self.read(a); let r = self.ror(v); self.write(a, r); 5 }

            0x9C => { self.a = self.a.wrapping_sub(1); self.set_nz(self.a); 2 }
            0x8B => { let a = self.fetch_dp(); let r = self.read(a).wrapping_sub(1); self.write(a, r); self.set_nz(r); 4 }
            0x9B => { let a = self.fetch_dp_x(); let r = self.read(a).wrapping_sub(1); self.write(a, r); self.set_nz(r); 5 }
            0x8C => { let a = self.fetch16(); let r = self.read(a).wrapping_sub(1); self.write(a, r); self.set_nz(r); 5 }
            0x1D => { self.x = self.x.wrapping_sub(1); self.set_nz(self.x); 2 }
            0xDC => { self.y = self.y.wrapping_sub(1); self.set_nz(self.y); 2 }

            0xBC => { self.a = self.a.wrapping_add(1); self.set_nz(self.a); 2 }
            0xAB => { let a = self.fetch_dp(); let r = self.read(a).wrapping_add(1); self.write(a, r); self.set_nz(r); 4 }
            0xBB => { let a = self.fetch_dp_x(); let r = self.read(a).wrapping_add(1); self.write(a, r); self.set_nz(r); 5 }
            0xAC => { let a = self.fetch16(); let r = self.read(a).wrapping_add(1); self.write(a, r); self.set_nz(r); 5 }
            0x3D => { self.x = self.x.wrapping_add(1); self.set_nz(self.x); 2 }
            0xFC => { self.y = self.y.wrapping_add(1); self.set_nz(self.y); 2 }

            // 16-bit YA ops
            0x1A => {
                let off = self.fetch8();
                let v = self.read16_dp(off).wrapping_sub(1);
                let a0 = self.dp(off);
                let a1 = self.dp(off.wrapping_add(1));
                self.write(a0, v as u8);
                self.write(a1, (v >> 8) as u8);
                self.set_nz16(v);
                6
            }
            0x3A => {
                let off = self.fetch8();
                let v = self.read16_dp(off).wrapping_add(1);
                let a0 = self.dp(off);
                let a1 = self.dp(off.wrapping_add(1));
                self.write(a0, v as u8);
                self.write(a1, (v >> 8) as u8);
                self.set_nz16(v);
                6
            }
            0x5A => {
                let off = self.fetch8();
                let rhs = self.read16_dp(off);
                let lhs = self.ya();
                self.set_flag(PSW_C, lhs >= rhs);
                self.set_nz16(lhs.wrapping_sub(rhs));
                4
            }
            0x7A => {
                let off = self.fetch8();
                let rhs = self.read16_dp(off);
                let lhs = self.ya();
                let sum = lhs as u32 + rhs as u32;
                let res = sum as u16;
                self.set_flag(PSW_C, sum > 0xFFFF);
                self.set_flag(PSW_V, ((!(lhs ^ rhs) & (lhs ^ res)) & 0x8000) != 0);
                self.set_flag(PSW_H, ((lhs & 0x0FFF) + (rhs & 0x0FFF)) > 0x0FFF);
                self.set_ya(res);
                self.set_nz16(res);
                5
            }
            0x9A => {
                let off = self.fetch8();
                let rhs = self.read16_dp(off);
                let lhs = self.ya();
                let diff = lhs as i32 - rhs as i32;
                let res = diff as u16;
                self.set_flag(PSW_C, diff >= 0);
                self.set_flag(PSW_V, (((lhs ^ rhs) & (lhs ^ res)) & 0x8000) != 0);
                self.set_flag(PSW_H, (lhs & 0x0FFF) >= (rhs & 0x0FFF));
                self.set_ya(res);
                self.set_nz16(res);
                5
            }
            0xBA => {
                let off = self.fetch8();
                let v = self.read16_dp(off);
                self.set_ya(v);
                self.set_nz16(v);
                5
            }
            0xDA => {
                let off = self.fetch8();
                let a0 = self.dp(off);
                let a1 = self.dp(off.wrapping_add(1));
                self.write(a0, self.a);
                self.write(a1, self.y);
                5
            }

            // MOV loads & stores
            0xE8 => { self.a = self.fetch8(); self.set_nz(self.a); 2 }
            0xE4 => { let a = self.fetch_dp(); self.a = self.read(a); self.set_nz(self.a); 3 }
            0xF4 => { let a = self.fetch_dp_x(); self.a = self.read(a); self.set_nz(self.a); 4 }
            0xE5 => { let a = self.fetch16(); self.a = self.read(a); self.set_nz(self.a); 4 }
            0xF5 => { let a = self.fetch16().wrapping_add(self.x as u16); self.a = self.read(a); self.set_nz(self.a); 5 }
            0xF6 => { let a = self.fetch16().wrapping_add(self.y as u16); self.a = self.read(a); self.set_nz(self.a); 5 }
            0xE6 => { let a = self.dp(self.x); self.a = self.read(a); self.set_nz(self.a); 3 }
            0xBF => { let a = self.dp(self.x); self.a = self.read(a); self.x = self.x.wrapping_add(1); self.set_nz(self.a); 4 }
            0xE7 => { let off = self.fetch8().wrapping_add(self.x); let a = self.read16_dp(off); self.a = self.read(a); self.set_nz(self.a); 6 }
            0xF7 => { let off = self.fetch8(); let a = self.read16_dp(off).wrapping_add(self.y as u16); self.a = self.read(a); self.set_nz(self.a); 6 }

            0xCD => { self.x = self.fetch8(); self.set_nz(self.x); 2 }
            0xF8 => { let a = self.fetch_dp(); self.x = self.read(a); self.set_nz(self.x); 3 }
            0xF9 => { let a = self.fetch_dp_y(); self.x = self.read(a); self.set_nz(self.x); 4 }
            0xE9 => { let a = self.fetch16(); self.x = self.read(a); self.set_nz(self.x); 4 }

            0x8D => { self.y = self.fetch8(); self.set_nz(self.y); 2 }
            0xEB => { let a = self.fetch_dp(); self.y = self.read(a); self.set_nz(self.y); 3 }
            0xFB => { let a = self.fetch_dp_x(); self.y = self.read(a); self.set_nz(self.y); 4 }
            0xEC => { let a = self.fetch16(); self.y = self.read(a); self.set_nz(self.y); 4 }

            0xC4 => { let a = self.fetch_dp(); self.write(a, self.a); 4 }
            0xD4 => { let a = self.fetch_dp_x(); self.write(a, self.a); 5 }
            0xC5 => { let a = self.fetch16(); self.write(a, self.a); 5 }
            0xD5 => { let a = self.fetch16().wrapping_add(self.x as u16); self.write(a, self.a); 6 }
            0xD6 => { let a = self.fetch16().wrapping_add(self.y as u16); self.write(a, self.a); 6 }
            0xC6 => { let a = self.dp(self.x); self.write(a, self.a); 4 }
            0xAF => { let a = self.dp(self.x); self.write(a, self.a); self.x = self.x.wrapping_add(1); 4 }
            0xC7 => { let off = self.fetch8().wrapping_add(self.x); let a = self.read16_dp(off); self.write(a, self.a); 7 }
            0xD7 => { let off = self.fetch8(); let a = self.read16_dp(off).wrapping_add(self.y as u16); self.write(a, self.a); 7 }

            0xD8 => { let a = self.fetch_dp(); self.write(a, self.x); 4 }
            0xD9 => { let a = self.fetch_dp_y(); self.write(a, self.x); 5 }
            0xC9 => { let a = self.fetch16(); self.write(a, self.x); 5 }

            0xCB => { let a = self.fetch_dp(); self.write(a, self.y); 4 }
            0xDB => { let a = self.fetch_dp_x(); self.write(a, self.y); 5 }
            0xCC => { let a = self.fetch16(); self.write(a, self.y); 5 }

            0x8F => { let imm = self.fetch8(); let a = self.fetch_dp(); self.write(a, imm); 5 }
            0xFA => { let src = self.fetch_dp(); let dst = self.fetch_dp(); let v = self.read(src); self.write(dst, v); 5 }

            // Reg transfers
            0x7D => { self.a = self.x; self.set_nz(self.a); 2 }
            0xDD => { self.a = self.y; self.set_nz(self.a); 2 }
            0x5D => { self.x = self.a; self.set_nz(self.x); 2 }
            0xFD => { self.y = self.a; self.set_nz(self.y); 2 }
            0x9D => { self.x = self.sp; self.set_nz(self.x); 2 }
            0xBD => { self.sp = self.x; 2 }

            // CMP X / Y
            0xC8 => { let v = self.fetch8(); self.cmp(self.x, v); 2 }
            0x3E => { let a = self.fetch_dp(); let v = self.read(a); self.cmp(self.x, v); 3 }
            0x1E => { let a = self.fetch16(); let v = self.read(a); self.cmp(self.x, v); 4 }
            0xAD => { let v = self.fetch8(); self.cmp(self.y, v); 2 }
            0x7E => { let a = self.fetch_dp(); let v = self.read(a); self.cmp(self.y, v); 3 }
            0x5E => { let a = self.fetch16(); let v = self.read(a); self.cmp(self.y, v); 4 }

            // CBNE / DBNZ
            0x2E => { let a = self.fetch_dp(); let v = self.read(a); self.branch(self.a != v) + 3 }
            0xDE => { let a = self.fetch_dp_x(); let v = self.read(a); self.branch(self.a != v) + 4 }
            0x6E => {
                let a = self.fetch_dp();
                let v = self.read(a).wrapping_sub(1);
                self.write(a, v);
                self.branch(v != 0) + 3
            }
            0xFE => {
                self.y = self.y.wrapping_sub(1);
                self.branch(self.y != 0) + 2
            }

            // MUL / DIV / XCN / DAA / DAS
            0xCF => {
                let res = (self.y as u16) * (self.a as u16);
                self.set_ya(res);
                self.set_nz(self.y);
                9
            }
            0x9E => {
                let ya = self.ya();
                let x = self.x as u16;
                self.set_flag(PSW_H, (self.y & 0x0F) >= (self.x & 0x0F));
                self.set_flag(PSW_V, self.y >= self.x);
                if (self.y as u16) < (x << 1) {
                    if x == 0 {
                        self.a = 0xFF;
                        self.y = 0xFF;
                    } else {
                        self.a = (ya / x) as u8;
                        self.y = (ya % x) as u8;
                    }
                } else {
                    let denom = 256u16.wrapping_sub(x);
                    self.a = 255u8.wrapping_sub(((ya - (x << 9)) / denom.max(1)) as u8);
                    self.y = x.wrapping_add((ya - (x << 9)) % denom.max(1)) as u8;
                }
                self.set_nz(self.a);
                12
            }
            0x9F => {
                self.a = self.a.rotate_left(4);
                self.set_nz(self.a);
                5
            }
            0xDF => {
                if self.flag(PSW_C) || self.a > 0x99 {
                    self.a = self.a.wrapping_add(0x60);
                    self.set_flag(PSW_C, true);
                }
                if self.flag(PSW_H) || (self.a & 0x0F) > 0x09 {
                    self.a = self.a.wrapping_add(0x06);
                }
                self.set_nz(self.a);
                3
            }
            0xBE => {
                if !self.flag(PSW_C) || self.a > 0x99 {
                    self.a = self.a.wrapping_sub(0x60);
                    self.set_flag(PSW_C, false);
                }
                if !self.flag(PSW_H) || (self.a & 0x0F) > 0x09 {
                    self.a = self.a.wrapping_sub(0x06);
                }
                self.set_nz(self.a);
                3
            }

            // Bit ops (13-bit addr + 3-bit bit index)
            0x0A | 0x2A | 0x4A | 0x6A | 0x8A | 0xAA | 0xCA | 0xEA => {
                let raw = self.fetch16();
                let addr = raw & 0x1FFF;
                let bit = (raw >> 13) as u8;
                let v = self.read(addr);
                let b = ((v >> bit) & 1) != 0;
                match op {
                    0x0A => self.set_flag(PSW_C, self.flag(PSW_C) || b),
                    0x2A => self.set_flag(PSW_C, self.flag(PSW_C) || !b),
                    0x4A => self.set_flag(PSW_C, self.flag(PSW_C) && b),
                    0x6A => self.set_flag(PSW_C, self.flag(PSW_C) && !b),
                    0x8A => self.set_flag(PSW_C, self.flag(PSW_C) ^ b),
                    0xAA => self.set_flag(PSW_C, b),
                    0xCA => {
                        let nv = if self.flag(PSW_C) { v | (1 << bit) } else { v & !(1 << bit) };
                        self.write(addr, nv);
                    }
                    0xEA => {
                        self.write(addr, v ^ (1 << bit));
                    }
                    _ => {}
                }
                5
            }
            0x0E => {
                let a = self.fetch16();
                let v = self.read(a);
                self.set_nz(self.a.wrapping_sub(v));
                self.write(a, v | self.a);
                6
            }
            0x4E => {
                let a = self.fetch16();
                let v = self.read(a);
                self.set_nz(self.a.wrapping_sub(v));
                self.write(a, v & !self.a);
                6
            }

            // Stack
            0x2D => { self.push8(self.a); 4 }
            0x4D => { self.push8(self.x); 4 }
            0x6D => { self.push8(self.y); 4 }
            0x0D => { self.push8(self.psw); 4 }
            0xAE => { self.a = self.pull8(); 4 }
            0xCE => { self.x = self.pull8(); 4 }
            0xEE => { self.y = self.pull8(); 4 }
            0x8E => { self.psw = self.pull8(); 4 }

            // Flags
            0x60 => { self.set_flag(PSW_C, false); 2 }
            0x80 => { self.set_flag(PSW_C, true); 2 }
            0xED => { let c = self.flag(PSW_C); self.set_flag(PSW_C, !c); 3 }
            0xE0 => { self.set_flag(PSW_V | PSW_H, false); 2 }
            0x20 => { self.set_flag(PSW_P, false); 2 }
            0x40 => { self.set_flag(PSW_P, true); 2 }
            0xA0 => { self.set_flag(PSW_I, true); 2 }
            0xC0 => { self.set_flag(PSW_I, false); 2 }

            // Jumps / Calls / Returns
            0x5F => { self.pc = self.fetch16(); 3 }
            0x1F => {
                let ptr = self.fetch16().wrapping_add(self.x as u16);
                let lo = self.read(ptr);
                let hi = self.read(ptr.wrapping_add(1));
                self.pc = u16::from_le_bytes([lo, hi]);
                6
            }
            0x3F => {
                let target = self.fetch16();
                self.push16(self.pc);
                self.pc = target;
                8
            }
            0x4F => {
                let off = self.fetch8();
                self.push16(self.pc);
                self.pc = 0xFF00 | (off as u16);
                6
            }
            0x6F => { self.pc = self.pull16(); 5 }
            0x7F => { self.psw = self.pull8(); self.pc = self.pull16(); 6 }
            0x0F => {
                self.push16(self.pc);
                self.push8(self.psw);
                self.set_flag(PSW_B, true);
                self.set_flag(PSW_I, false);
                let lo = self.read(0xFFDE);
                let hi = self.read(0xFFDF);
                self.pc = u16::from_le_bytes([lo, hi]);
                8
            }
            0xEF | 0xFF => { self.sleeping = true; 3 }
            _ => 2,
        };

        self.cycles += cyc as u64;
        cyc
    }
}
