use crate::bus::SnesBus;

pub const FLAG_N: u8 = 0x80;
pub const FLAG_V: u8 = 0x40;
pub const FLAG_M: u8 = 0x20;
pub const FLAG_X: u8 = 0x10;
pub const FLAG_D: u8 = 0x08;
pub const FLAG_I: u8 = 0x04;
pub const FLAG_Z: u8 = 0x02;
pub const FLAG_C: u8 = 0x01;

#[derive(Debug, Clone)]
pub struct Cpu65816 {
    pub a: u16,
    pub x: u16,
    pub y: u16,
    pub s: u16,
    pub d: u16,
    pub dbr: u8,
    pub pbr: u8,
    pub pc: u16,
    pub p: u8,
    pub e: bool,
    pub waiting: bool,
    pub stopped: bool,
    pub cycles: u64,
}

impl Default for Cpu65816 {
    fn default() -> Self {
        Self::new()
    }
}

impl Cpu65816 {
    pub fn new() -> Self {
        Self {
            a: 0,
            x: 0,
            y: 0,
            s: 0x01FF,
            d: 0,
            dbr: 0,
            pbr: 0,
            pc: 0,
            p: FLAG_M | FLAG_X | FLAG_I,
            e: true,
            waiting: false,
            stopped: false,
            cycles: 0,
        }
    }

    pub fn reset(&mut self, bus: &mut SnesBus) {
        self.a = 0;
        self.x = 0;
        self.y = 0;
        self.s = 0x01FF;
        self.d = 0;
        self.dbr = 0;
        self.pbr = 0;
        self.p = FLAG_M | FLAG_X | FLAG_I;
        self.e = true;
        self.waiting = false;
        self.stopped = false;
        let lo = bus.read(0x00, 0xFFFC);
        let hi = bus.read(0x00, 0xFFFD);
        self.pc = u16::from_le_bytes([lo, hi]);
    }

    #[inline]
    pub fn pc24(&self) -> u32 {
        ((self.pbr as u32) << 16) | (self.pc as u32)
    }

    /// 3-bit processor width state: bit 2 = E, bit 1 = M, bit 0 = X.
    #[inline]
    pub fn mx_state(&self) -> u8 {
        if self.e {
            0b111
        } else {
            (((self.p & FLAG_M) != 0) as u8) << 1 | (((self.p & FLAG_X) != 0) as u8)
        }
    }

    #[inline]
    pub fn flag_m(&self) -> bool {
        self.e || (self.p & FLAG_M) != 0
    }

    #[inline]
    pub fn flag_x(&self) -> bool {
        self.e || (self.p & FLAG_X) != 0
    }

    #[inline]
    pub fn flag(&self, mask: u8) -> bool {
        (self.p & mask) != 0
    }

    #[inline]
    pub fn set_flag(&mut self, mask: u8, cond: bool) {
        if cond {
            self.p |= mask;
        } else {
            self.p &= !mask;
        }
        self.enforce_flags();
    }

    #[inline]
    pub fn set_p(&mut self, val: u8) {
        self.p = val;
        self.enforce_flags();
    }

    #[inline]
    pub fn enforce_flags(&mut self) {
        if self.e {
            self.p |= FLAG_M | FLAG_X;
            self.s = 0x0100 | (self.s & 0x00FF);
        }
        if self.flag_x() {
            self.x &= 0x00FF;
            self.y &= 0x00FF;
        }
    }

    #[inline]
    pub fn set_nz8(&mut self, val: u8) {
        self.set_flag(FLAG_Z, val == 0);
        self.set_flag(FLAG_N, (val & 0x80) != 0);
    }

    #[inline]
    pub fn set_nz16(&mut self, val: u16) {
        self.set_flag(FLAG_Z, val == 0);
        self.set_flag(FLAG_N, (val & 0x8000) != 0);
    }

    #[inline]
    pub fn push8(&mut self, bus: &mut SnesBus, val: u8) {
        bus.write(0x00, self.s, val);
        if self.e {
            self.s = 0x0100 | ((self.s.wrapping_sub(1)) & 0x00FF);
        } else {
            self.s = self.s.wrapping_sub(1);
        }
    }

    #[inline]
    pub fn push16(&mut self, bus: &mut SnesBus, val: u16) {
        self.push8(bus, (val >> 8) as u8);
        self.push8(bus, (val & 0xFF) as u8);
    }

    #[inline]
    pub fn pull8(&mut self, bus: &mut SnesBus) -> u8 {
        if self.e {
            self.s = 0x0100 | ((self.s.wrapping_add(1)) & 0x00FF);
        } else {
            self.s = self.s.wrapping_add(1);
        }
        bus.read(0x00, self.s)
    }

    #[inline]
    pub fn pull16(&mut self, bus: &mut SnesBus) -> u16 {
        let lo = self.pull8(bus);
        let hi = self.pull8(bus);
        u16::from_le_bytes([lo, hi])
    }

    #[inline]
    pub fn fetch8(&mut self, bus: &mut SnesBus) -> u8 {
        let v = bus.read(self.pbr, self.pc);
        self.pc = self.pc.wrapping_add(1);
        v
    }

    #[inline]
    pub fn fetch16(&mut self, bus: &mut SnesBus) -> u16 {
        let lo = self.fetch8(bus);
        let hi = self.fetch8(bus);
        u16::from_le_bytes([lo, hi])
    }

    #[inline]
    pub fn fetch24(&mut self, bus: &mut SnesBus) -> (u8, u16) {
        let lo = self.fetch8(bus);
        let hi = self.fetch8(bus);
        let bank = self.fetch8(bus);
        (bank, u16::from_le_bytes([lo, hi]))
    }

    #[inline]
    pub fn read16_bank(&self, bus: &mut SnesBus, bank: u8, addr: u16) -> u16 {
        let lo = bus.read(bank, addr);
        let hi = bus.read(bank, addr.wrapping_add(1));
        u16::from_le_bytes([lo, hi])
    }

    #[inline]
    pub fn read16_linear(&self, bus: &mut SnesBus, bank: u8, addr: u16) -> u16 {
        let full = ((bank as u32) << 16) | (addr as u32);
        let next = (full + 1) & 0xFF_FFFF;
        let lo = bus.read(bank, addr);
        let hi = bus.read((next >> 16) as u8, next as u16);
        u16::from_le_bytes([lo, hi])
    }

    #[inline]
    pub fn write16_linear(&self, bus: &mut SnesBus, bank: u8, addr: u16, val: u16) {
        let full = ((bank as u32) << 16) | (addr as u32);
        let next = (full + 1) & 0xFF_FFFF;
        bus.write(bank, addr, val as u8);
        bus.write((next >> 16) as u8, next as u16, (val >> 8) as u8);
    }

    #[inline]
    pub fn read16_dp(&self, bus: &mut SnesBus, dp_addr: u16) -> u16 {
        let lo = bus.read(0x00, dp_addr);
        let hi_addr = if self.e && (self.d & 0xFF) == 0 {
            (dp_addr & 0xFF00) | ((dp_addr.wrapping_add(1)) & 0x00FF)
        } else {
            dp_addr.wrapping_add(1)
        };
        let hi = bus.read(0x00, hi_addr);
        u16::from_le_bytes([lo, hi])
    }

    #[inline]
    pub fn read24_dp(&self, bus: &mut SnesBus, dp_addr: u16) -> (u8, u16) {
        let lo = bus.read(0x00, dp_addr);
        let hi = bus.read(0x00, dp_addr.wrapping_add(1));
        let bank = bus.read(0x00, dp_addr.wrapping_add(2));
        (bank, u16::from_le_bytes([lo, hi]))
    }

    #[inline]
    pub fn dp_addr(&self, offset: u8) -> u16 {
        if self.e && (self.d & 0xFF) == 0 {
            (self.d & 0xFF00) | (offset as u16)
        } else {
            self.d.wrapping_add(offset as u16)
        }
    }

    #[inline]
    pub fn dp_idx_addr(&self, offset: u8, idx: u16) -> u16 {
        if self.e && (self.d & 0xFF) == 0 {
            (self.d & 0xFF00) | (offset.wrapping_add(idx as u8) as u16)
        } else {
            self.d.wrapping_add(offset as u16).wrapping_add(idx)
        }
    }

    pub fn trigger_nmi(&mut self, bus: &mut SnesBus) {
        self.waiting = false;
        if !self.e {
            self.push8(bus, self.pbr);
        }
        self.push16(bus, self.pc);
        self.push8(bus, self.p);
        self.p |= FLAG_I;
        self.p &= !FLAG_D;
        self.pbr = 0x00;
        let vec = if self.e { 0xFFFA } else { 0xFFEA };
        self.pc = self.read16_bank(bus, 0x00, vec);
        self.cycles += 8;
    }

    pub fn trigger_irq(&mut self, bus: &mut SnesBus) {
        self.waiting = false;
        if self.flag(FLAG_I) {
            return;
        }
        if !self.e {
            self.push8(bus, self.pbr);
        }
        self.push16(bus, self.pc);
        self.push8(bus, self.p);
        self.p |= FLAG_I;
        self.p &= !FLAG_D;
        self.pbr = 0x00;
        let vec = if self.e { 0xFFFE } else { 0xFFEE };
        self.pc = self.read16_bank(bus, 0x00, vec);
        self.cycles += 8;
    }

    // ---- ALU helpers shared by static recompiled code and fallback ----

    pub fn adc8(&mut self, val: u8) {
        let a = (self.a & 0xFF) as u8;
        let c = if self.flag(FLAG_C) { 1u16 } else { 0u16 };
        if self.flag(FLAG_D) {
            let mut lo = (a & 0x0F) as u16 + (val & 0x0F) as u16 + c;
            if lo > 9 {
                lo += 6;
            }
            let mut hi = (a >> 4) as u16 + (val >> 4) as u16 + if lo > 0x0F { 1 } else { 0 };
            let bin = (lo & 0x0F) | ((hi & 0x0F) << 4);
            let ov = ((!(a ^ val) & (a ^ (bin as u8))) & 0x80) != 0;
            if hi > 9 {
                hi += 6;
            }
            let res = ((hi << 4) | (lo & 0x0F)) as u8;
            self.set_flag(FLAG_C, hi > 0x0F);
            self.set_flag(FLAG_V, ov);
            self.a = (self.a & 0xFF00) | (res as u16);
            self.set_nz8(res);
        } else {
            let sum = (a as u16) + (val as u16) + c;
            let res = sum as u8;
            self.set_flag(FLAG_C, sum > 0xFF);
            self.set_flag(FLAG_V, ((!(a ^ val) & (a ^ res)) & 0x80) != 0);
            self.a = (self.a & 0xFF00) | (res as u16);
            self.set_nz8(res);
        }
    }

    pub fn adc16(&mut self, val: u16) {
        let a = self.a;
        let c = if self.flag(FLAG_C) { 1u32 } else { 0u32 };
        if self.flag(FLAG_D) {
            let mut r = 0u32;
            let mut carry = c;
            for shift in [0u32, 4, 8, 12] {
                let da = ((a as u32) >> shift) & 0xF;
                let db = ((val as u32) >> shift) & 0xF;
                let mut d = da + db + carry;
                if shift == 12 {
                    let pre = r | ((d & 0xF) << 12);
                    let ov = ((!(a ^ val) & (a ^ (pre as u16))) & 0x8000) != 0;
                    self.set_flag(FLAG_V, ov);
                }
                if d > 9 {
                    d += 6;
                }
                carry = if d > 0xF { 1 } else { 0 };
                r |= (d & 0xF) << shift;
            }
            let res = r as u16;
            self.set_flag(FLAG_C, carry != 0);
            self.a = res;
            self.set_nz16(res);
        } else {
            let sum = (a as u32) + (val as u32) + c;
            let res = sum as u16;
            self.set_flag(FLAG_C, sum > 0xFFFF);
            self.set_flag(FLAG_V, ((!(a ^ val) & (a ^ res)) & 0x8000) != 0);
            self.a = res;
            self.set_nz16(res);
        }
    }

    pub fn sbc8(&mut self, val: u8) {
        let a = (self.a & 0xFF) as u8;
        let c = if self.flag(FLAG_C) { 1i32 } else { 0i32 };
        if self.flag(FLAG_D) {
            let mut lo = (a & 0x0F) as i32 - (val & 0x0F) as i32 - (1 - c);
            let mut borrow = 0;
            if lo < 0 {
                lo -= 6;
                borrow = 1;
            }
            let mut hi = (a >> 4) as i32 - (val >> 4) as i32 - borrow;
            let bin = (a as i32) - (val as i32) - (1 - c);
            self.set_flag(FLAG_V, (((a ^ val) & (a ^ (bin as u8))) & 0x80) != 0);
            if hi < 0 {
                hi -= 6;
                self.set_flag(FLAG_C, false);
            } else {
                self.set_flag(FLAG_C, true);
            }
            let res = (((hi & 0x0F) << 4) | (lo & 0x0F)) as u8;
            self.a = (self.a & 0xFF00) | (res as u16);
            self.set_nz8(res);
        } else {
            self.adc8(!val);
        }
    }

    pub fn sbc16(&mut self, val: u16) {
        let a = self.a;
        let c = if self.flag(FLAG_C) { 1i32 } else { 0i32 };
        if self.flag(FLAG_D) {
            let mut r = 0u16;
            let mut borrow = 1 - c;
            for shift in [0u32, 4, 8, 12] {
                let da = ((a >> shift) & 0xF) as i32;
                let db = ((val >> shift) & 0xF) as i32;
                let mut d = da - db - borrow;
                if d < 0 {
                    d -= 6;
                    borrow = 1;
                } else {
                    borrow = 0;
                }
                r |= ((d as u16) & 0xF) << shift;
            }
            let bin = (a as i32) - (val as i32) - (1 - c);
            self.set_flag(FLAG_V, (((a ^ val) & (a ^ (bin as u16))) & 0x8000) != 0);
            self.set_flag(FLAG_C, borrow == 0);
            self.a = r;
            self.set_nz16(r);
        } else {
            self.adc16(!val);
        }
    }

    #[inline]
    pub fn cmp8(&mut self, lhs: u8, rhs: u8) {
        self.set_flag(FLAG_C, lhs >= rhs);
        self.set_nz8(lhs.wrapping_sub(rhs));
    }

    #[inline]
    pub fn cmp16(&mut self, lhs: u16, rhs: u16) {
        self.set_flag(FLAG_C, lhs >= rhs);
        self.set_nz16(lhs.wrapping_sub(rhs));
    }

    #[inline]
    pub fn op_asl8(&mut self, v: u8) -> u8 {
        self.set_flag(FLAG_C, (v & 0x80) != 0);
        let r = v << 1;
        self.set_nz8(r);
        r
    }

    #[inline]
    pub fn op_asl16(&mut self, v: u16) -> u16 {
        self.set_flag(FLAG_C, (v & 0x8000) != 0);
        let r = v << 1;
        self.set_nz16(r);
        r
    }

    #[inline]
    pub fn op_lsr8(&mut self, v: u8) -> u8 {
        self.set_flag(FLAG_C, (v & 0x01) != 0);
        let r = v >> 1;
        self.set_nz8(r);
        r
    }

    #[inline]
    pub fn op_lsr16(&mut self, v: u16) -> u16 {
        self.set_flag(FLAG_C, (v & 0x0001) != 0);
        let r = v >> 1;
        self.set_nz16(r);
        r
    }

    #[inline]
    pub fn op_rol8(&mut self, v: u8) -> u8 {
        let old_c = if self.flag(FLAG_C) { 1 } else { 0 };
        self.set_flag(FLAG_C, (v & 0x80) != 0);
        let r = (v << 1) | old_c;
        self.set_nz8(r);
        r
    }

    #[inline]
    pub fn op_rol16(&mut self, v: u16) -> u16 {
        let old_c = if self.flag(FLAG_C) { 1 } else { 0 };
        self.set_flag(FLAG_C, (v & 0x8000) != 0);
        let r = (v << 1) | old_c;
        self.set_nz16(r);
        r
    }

    #[inline]
    pub fn op_ror8(&mut self, v: u8) -> u8 {
        let old_c = if self.flag(FLAG_C) { 0x80 } else { 0 };
        self.set_flag(FLAG_C, (v & 0x01) != 0);
        let r = (v >> 1) | old_c;
        self.set_nz8(r);
        r
    }

    #[inline]
    pub fn op_ror16(&mut self, v: u16) -> u16 {
        let old_c = if self.flag(FLAG_C) { 0x8000 } else { 0 };
        self.set_flag(FLAG_C, (v & 0x0001) != 0);
        let r = (v >> 1) | old_c;
        self.set_nz16(r);
        r
    }

    #[inline]
    pub fn op_bit8(&mut self, v: u8, imm: bool) {
        self.set_flag(FLAG_Z, ((self.a as u8) & v) == 0);
        if !imm {
            self.set_flag(FLAG_N, (v & 0x80) != 0);
            self.set_flag(FLAG_V, (v & 0x40) != 0);
        }
    }

    #[inline]
    pub fn op_bit16(&mut self, v: u16, imm: bool) {
        self.set_flag(FLAG_Z, (self.a & v) == 0);
        if !imm {
            self.set_flag(FLAG_N, (v & 0x8000) != 0);
            self.set_flag(FLAG_V, (v & 0x4000) != 0);
        }
    }

    // ---- Addressing mode helpers ----

    #[inline]
    fn addr_dp(&mut self, bus: &mut SnesBus) -> (u8, u16) {
        let off = self.fetch8(bus);
        (0x00, self.dp_addr(off))
    }

    #[inline]
    fn addr_dp_x(&mut self, bus: &mut SnesBus) -> (u8, u16) {
        let off = self.fetch8(bus);
        (0x00, self.dp_idx_addr(off, self.x))
    }

    #[inline]
    fn addr_dp_y(&mut self, bus: &mut SnesBus) -> (u8, u16) {
        let off = self.fetch8(bus);
        (0x00, self.dp_idx_addr(off, self.y))
    }

    #[inline]
    fn addr_dp_ind(&mut self, bus: &mut SnesBus) -> (u8, u16) {
        let off = self.fetch8(bus);
        let ptr = self.dp_addr(off);
        (self.dbr, self.read16_dp(bus, ptr))
    }

    #[inline]
    fn addr_dp_ind_long(&mut self, bus: &mut SnesBus) -> (u8, u16) {
        let off = self.fetch8(bus);
        let ptr = self.d.wrapping_add(off as u16);
        self.read24_dp(bus, ptr)
    }

    #[inline]
    fn addr_dp_x_ind(&mut self, bus: &mut SnesBus) -> (u8, u16) {
        let off = self.fetch8(bus);
        let ptr = self.dp_idx_addr(off, self.x);
        (self.dbr, self.read16_dp(bus, ptr))
    }

    #[inline]
    fn addr_dp_ind_y(&mut self, bus: &mut SnesBus) -> (u8, u16) {
        let off = self.fetch8(bus);
        let ptr = self.dp_addr(off);
        let base = self.read16_dp(bus, ptr);
        let full = (((self.dbr as u32) << 16) | (base as u32)).wrapping_add(self.y as u32) & 0xFF_FFFF;
        ((full >> 16) as u8, full as u16)
    }

    #[inline]
    fn addr_dp_ind_long_y(&mut self, bus: &mut SnesBus) -> (u8, u16) {
        let off = self.fetch8(bus);
        let ptr = self.d.wrapping_add(off as u16);
        let (b, base) = self.read24_dp(bus, ptr);
        let full = (((b as u32) << 16) | (base as u32)).wrapping_add(self.y as u32) & 0xFF_FFFF;
        ((full >> 16) as u8, full as u16)
    }

    #[inline]
    fn addr_sr(&mut self, bus: &mut SnesBus) -> (u8, u16) {
        let off = self.fetch8(bus);
        (0x00, self.s.wrapping_add(off as u16))
    }

    #[inline]
    fn addr_sr_ind_y(&mut self, bus: &mut SnesBus) -> (u8, u16) {
        let off = self.fetch8(bus);
        let ptr = self.s.wrapping_add(off as u16);
        let base = self.read16_bank(bus, 0x00, ptr);
        let full = (((self.dbr as u32) << 16) | (base as u32)).wrapping_add(self.y as u32) & 0xFF_FFFF;
        ((full >> 16) as u8, full as u16)
    }

    #[inline]
    fn addr_abs(&mut self, bus: &mut SnesBus) -> (u8, u16) {
        let a = self.fetch16(bus);
        (self.dbr, a)
    }

    #[inline]
    fn addr_abs_x(&mut self, bus: &mut SnesBus) -> (u8, u16) {
        let a = self.fetch16(bus);
        let full = (((self.dbr as u32) << 16) | (a as u32)).wrapping_add(self.x as u32) & 0xFF_FFFF;
        ((full >> 16) as u8, full as u16)
    }

    #[inline]
    fn addr_abs_y(&mut self, bus: &mut SnesBus) -> (u8, u16) {
        let a = self.fetch16(bus);
        let full = (((self.dbr as u32) << 16) | (a as u32)).wrapping_add(self.y as u32) & 0xFF_FFFF;
        ((full >> 16) as u8, full as u16)
    }

    #[inline]
    fn addr_long(&mut self, bus: &mut SnesBus) -> (u8, u16) {
        self.fetch24(bus)
    }

    #[inline]
    fn addr_long_x(&mut self, bus: &mut SnesBus) -> (u8, u16) {
        let (b, a) = self.fetch24(bus);
        let full = (((b as u32) << 16) | (a as u32)).wrapping_add(self.x as u32) & 0xFF_FFFF;
        ((full >> 16) as u8, full as u16)
    }

    #[inline]
    fn branch(&mut self, bus: &mut SnesBus, cond: bool) -> u32 {
        let rel = self.fetch8(bus) as i8;
        if cond {
            self.pc = self.pc.wrapping_add(rel as i16 as u16);
            3
        } else {
            2
        }
    }

    fn read_m(&mut self, bus: &mut SnesBus, bank: u8, addr: u16) -> u16 {
        if self.flag_m() {
            bus.read(bank, addr) as u16
        } else {
            self.read16_linear(bus, bank, addr)
        }
    }

    fn write_m(&mut self, bus: &mut SnesBus, bank: u8, addr: u16, val: u16) {
        if self.flag_m() {
            bus.write(bank, addr, val as u8);
        } else {
            self.write16_linear(bus, bank, addr, val);
        }
    }

    fn read_x(&mut self, bus: &mut SnesBus, bank: u8, addr: u16) -> u16 {
        if self.flag_x() {
            bus.read(bank, addr) as u16
        } else {
            self.read16_linear(bus, bank, addr)
        }
    }

    fn write_x(&mut self, bus: &mut SnesBus, bank: u8, addr: u16, val: u16) {
        if self.flag_x() {
            bus.write(bank, addr, val as u8);
        } else {
            self.write16_linear(bus, bank, addr, val);
        }
    }

    /// Execute one 65c816 instruction (used for WRAM code and non-recompiled dynamic paths).
    /// Returns approximate CPU cycles consumed.
    pub fn step(&mut self, bus: &mut SnesBus) -> u32 {
        if self.stopped || self.waiting {
            self.cycles += 2;
            return 2;
        }

        let op = self.fetch8(bus);
        let cyc: u32 = match op {
            // ---- ORA ----
            0x01 | 0x03 | 0x05 | 0x07 | 0x09 | 0x0D | 0x0F | 0x11 | 0x12 | 0x13 | 0x15 | 0x17
            | 0x19 | 0x1D | 0x1F => {
                let v = self.read_alu_operand(bus, op & 0x1F);
                if self.flag_m() {
                    let r = (self.a as u8) | (v as u8);
                    self.a = (self.a & 0xFF00) | (r as u16);
                    self.set_nz8(r);
                } else {
                    self.a |= v;
                    self.set_nz16(self.a);
                }
                4
            }
            // ---- AND ----
            0x21 | 0x23 | 0x25 | 0x27 | 0x29 | 0x2D | 0x2F | 0x31 | 0x32 | 0x33 | 0x35 | 0x37
            | 0x39 | 0x3D | 0x3F => {
                let v = self.read_alu_operand(bus, op & 0x1F);
                if self.flag_m() {
                    let r = (self.a as u8) & (v as u8);
                    self.a = (self.a & 0xFF00) | (r as u16);
                    self.set_nz8(r);
                } else {
                    self.a &= v;
                    self.set_nz16(self.a);
                }
                4
            }
            // ---- EOR ----
            0x41 | 0x43 | 0x45 | 0x47 | 0x49 | 0x4D | 0x4F | 0x51 | 0x52 | 0x53 | 0x55 | 0x57
            | 0x59 | 0x5D | 0x5F => {
                let v = self.read_alu_operand(bus, op & 0x1F);
                if self.flag_m() {
                    let r = (self.a as u8) ^ (v as u8);
                    self.a = (self.a & 0xFF00) | (r as u16);
                    self.set_nz8(r);
                } else {
                    self.a ^= v;
                    self.set_nz16(self.a);
                }
                4
            }
            // ---- ADC ----
            0x61 | 0x63 | 0x65 | 0x67 | 0x69 | 0x6D | 0x6F | 0x71 | 0x72 | 0x73 | 0x75 | 0x77
            | 0x79 | 0x7D | 0x7F => {
                let v = self.read_alu_operand(bus, op & 0x1F);
                if self.flag_m() {
                    self.adc8(v as u8);
                } else {
                    self.adc16(v);
                }
                4
            }
            // ---- STA ----
            0x81 | 0x83 | 0x85 | 0x87 | 0x8D | 0x8F | 0x91 | 0x92 | 0x93 | 0x95 | 0x97 | 0x99
            | 0x9D | 0x9F => {
                let (b, a) = self.alu_addr(bus, op & 0x1F);
                self.write_m(bus, b, a, self.a);
                4
            }
            // ---- LDA ----
            0xA1 | 0xA3 | 0xA5 | 0xA7 | 0xA9 | 0xAD | 0xAF | 0xB1 | 0xB2 | 0xB3 | 0xB5 | 0xB7
            | 0xB9 | 0xBD | 0xBF => {
                let v = self.read_alu_operand(bus, op & 0x1F);
                if self.flag_m() {
                    let r = v as u8;
                    self.a = (self.a & 0xFF00) | (r as u16);
                    self.set_nz8(r);
                } else {
                    self.a = v;
                    self.set_nz16(v);
                }
                4
            }
            // ---- CMP ----
            0xC1 | 0xC3 | 0xC5 | 0xC7 | 0xC9 | 0xCD | 0xCF | 0xD1 | 0xD2 | 0xD3 | 0xD5 | 0xD7
            | 0xD9 | 0xDD | 0xDF => {
                let v = self.read_alu_operand(bus, op & 0x1F);
                if self.flag_m() {
                    self.cmp8(self.a as u8, v as u8);
                } else {
                    self.cmp16(self.a, v);
                }
                4
            }
            // ---- SBC ----
            0xE1 | 0xE3 | 0xE5 | 0xE7 | 0xE9 | 0xED | 0xEF | 0xF1 | 0xF2 | 0xF3 | 0xF5 | 0xF7
            | 0xF9 | 0xFD | 0xFF => {
                let v = self.read_alu_operand(bus, op & 0x1F);
                if self.flag_m() {
                    self.sbc8(v as u8);
                } else {
                    self.sbc16(v);
                }
                4
            }

            // ---- LDX / LDY / STX / STY / STZ ----
            0xA2 => {
                let v = if self.flag_x() { self.fetch8(bus) as u16 } else { self.fetch16(bus) };
                self.x = v;
                if self.flag_x() { self.set_nz8(v as u8); } else { self.set_nz16(v); }
                3
            }
            0xA6 | 0xAE | 0xB6 | 0xBE => {
                let (b, a) = match op {
                    0xA6 => self.addr_dp(bus),
                    0xAE => self.addr_abs(bus),
                    0xB6 => self.addr_dp_y(bus),
                    _ => self.addr_abs_y(bus),
                };
                let v = self.read_x(bus, b, a);
                self.x = v;
                if self.flag_x() { self.set_nz8(v as u8); } else { self.set_nz16(v); }
                4
            }
            0xA0 => {
                let v = if self.flag_x() { self.fetch8(bus) as u16 } else { self.fetch16(bus) };
                self.y = v;
                if self.flag_x() { self.set_nz8(v as u8); } else { self.set_nz16(v); }
                3
            }
            0xA4 | 0xAC | 0xB4 | 0xBC => {
                let (b, a) = match op {
                    0xA4 => self.addr_dp(bus),
                    0xAC => self.addr_abs(bus),
                    0xB4 => self.addr_dp_x(bus),
                    _ => self.addr_abs_x(bus),
                };
                let v = self.read_x(bus, b, a);
                self.y = v;
                if self.flag_x() { self.set_nz8(v as u8); } else { self.set_nz16(v); }
                4
            }
            0x86 | 0x8E | 0x96 => {
                let (b, a) = match op {
                    0x86 => self.addr_dp(bus),
                    0x8E => self.addr_abs(bus),
                    _ => self.addr_dp_y(bus),
                };
                self.write_x(bus, b, a, self.x);
                4
            }
            0x84 | 0x8C | 0x94 => {
                let (b, a) = match op {
                    0x84 => self.addr_dp(bus),
                    0x8C => self.addr_abs(bus),
                    _ => self.addr_dp_x(bus),
                };
                self.write_x(bus, b, a, self.y);
                4
            }
            0x64 | 0x74 | 0x9C | 0x9E => {
                let (b, a) = match op {
                    0x64 => self.addr_dp(bus),
                    0x74 => self.addr_dp_x(bus),
                    0x9C => self.addr_abs(bus),
                    _ => self.addr_abs_x(bus),
                };
                self.write_m(bus, b, a, 0);
                4
            }

            // ---- CPX / CPY ----
            0xE0 | 0xE4 | 0xEC => {
                let v = match op {
                    0xE0 => if self.flag_x() { self.fetch8(bus) as u16 } else { self.fetch16(bus) },
                    0xE4 => { let (b, a) = self.addr_dp(bus); self.read_x(bus, b, a) }
                    _ => { let (b, a) = self.addr_abs(bus); self.read_x(bus, b, a) }
                };
                if self.flag_x() { self.cmp8(self.x as u8, v as u8); } else { self.cmp16(self.x, v); }
                3
            }
            0xC0 | 0xC4 | 0xCC => {
                let v = match op {
                    0xC0 => if self.flag_x() { self.fetch8(bus) as u16 } else { self.fetch16(bus) },
                    0xC4 => { let (b, a) = self.addr_dp(bus); self.read_x(bus, b, a) }
                    _ => { let (b, a) = self.addr_abs(bus); self.read_x(bus, b, a) }
                };
                if self.flag_x() { self.cmp8(self.y as u8, v as u8); } else { self.cmp16(self.y, v); }
                3
            }

            // ---- BIT / TSB / TRB ----
            0x89 => {
                if self.flag_m() {
                    let v = self.fetch8(bus);
                    self.op_bit8(v, true);
                } else {
                    let v = self.fetch16(bus);
                    self.op_bit16(v, true);
                }
                3
            }
            0x24 | 0x2C | 0x34 | 0x3C => {
                let (b, a) = match op {
                    0x24 => self.addr_dp(bus),
                    0x2C => self.addr_abs(bus),
                    0x34 => self.addr_dp_x(bus),
                    _ => self.addr_abs_x(bus),
                };
                let v = self.read_m(bus, b, a);
                if self.flag_m() { self.op_bit8(v as u8, false); } else { self.op_bit16(v, false); }
                4
            }
            0x04 | 0x0C => {
                let (b, a) = if op == 0x04 { self.addr_dp(bus) } else { self.addr_abs(bus) };
                let v = self.read_m(bus, b, a);
                if self.flag_m() {
                    self.set_flag(FLAG_Z, ((v as u8) & (self.a as u8)) == 0);
                    self.write_m(bus, b, a, (v | self.a) & 0xFF);
                } else {
                    self.set_flag(FLAG_Z, (v & self.a) == 0);
                    self.write_m(bus, b, a, v | self.a);
                }
                6
            }
            0x14 | 0x1C => {
                let (b, a) = if op == 0x14 { self.addr_dp(bus) } else { self.addr_abs(bus) };
                let v = self.read_m(bus, b, a);
                if self.flag_m() {
                    self.set_flag(FLAG_Z, ((v as u8) & (self.a as u8)) == 0);
                    self.write_m(bus, b, a, (v & !self.a) & 0xFF);
                } else {
                    self.set_flag(FLAG_Z, (v & self.a) == 0);
                    self.write_m(bus, b, a, v & !self.a);
                }
                6
            }

            // ---- Shifts & Rotates ----
            0x0A => {
                if self.flag_m() {
                    let r = self.op_asl8(self.a as u8);
                    self.a = (self.a & 0xFF00) | (r as u16);
                } else {
                    self.a = self.op_asl16(self.a);
                }
                2
            }
            0x06 | 0x0E | 0x16 | 0x1E => {
                let (b, a) = self.rmw_addr(bus, op);
                let v = self.read_m(bus, b, a);
                let r = if self.flag_m() { self.op_asl8(v as u8) as u16 } else { self.op_asl16(v) };
                self.write_m(bus, b, a, r);
                6
            }
            0x4A => {
                if self.flag_m() {
                    let r = self.op_lsr8(self.a as u8);
                    self.a = (self.a & 0xFF00) | (r as u16);
                } else {
                    self.a = self.op_lsr16(self.a);
                }
                2
            }
            0x46 | 0x4E | 0x56 | 0x5E => {
                let (b, a) = self.rmw_addr(bus, op);
                let v = self.read_m(bus, b, a);
                let r = if self.flag_m() { self.op_lsr8(v as u8) as u16 } else { self.op_lsr16(v) };
                self.write_m(bus, b, a, r);
                6
            }
            0x2A => {
                if self.flag_m() {
                    let r = self.op_rol8(self.a as u8);
                    self.a = (self.a & 0xFF00) | (r as u16);
                } else {
                    self.a = self.op_rol16(self.a);
                }
                2
            }
            0x26 | 0x2E | 0x36 | 0x3E => {
                let (b, a) = self.rmw_addr(bus, op);
                let v = self.read_m(bus, b, a);
                let r = if self.flag_m() { self.op_rol8(v as u8) as u16 } else { self.op_rol16(v) };
                self.write_m(bus, b, a, r);
                6
            }
            0x6A => {
                if self.flag_m() {
                    let r = self.op_ror8(self.a as u8);
                    self.a = (self.a & 0xFF00) | (r as u16);
                } else {
                    self.a = self.op_ror16(self.a);
                }
                2
            }
            0x66 | 0x6E | 0x76 | 0x7E => {
                let (b, a) = self.rmw_addr(bus, op);
                let v = self.read_m(bus, b, a);
                let r = if self.flag_m() { self.op_ror8(v as u8) as u16 } else { self.op_ror16(v) };
                self.write_m(bus, b, a, r);
                6
            }

            // ---- INC / DEC ----
            0x1A => {
                if self.flag_m() {
                    let r = (self.a as u8).wrapping_add(1);
                    self.a = (self.a & 0xFF00) | (r as u16);
                    self.set_nz8(r);
                } else {
                    self.a = self.a.wrapping_add(1);
                    self.set_nz16(self.a);
                }
                2
            }
            0x3A => {
                if self.flag_m() {
                    let r = (self.a as u8).wrapping_sub(1);
                    self.a = (self.a & 0xFF00) | (r as u16);
                    self.set_nz8(r);
                } else {
                    self.a = self.a.wrapping_sub(1);
                    self.set_nz16(self.a);
                }
                2
            }
            0xE6 | 0xEE | 0xF6 | 0xFE => {
                let (b, a) = self.rmw_addr(bus, op);
                let v = self.read_m(bus, b, a);
                if self.flag_m() {
                    let r = (v as u8).wrapping_add(1);
                    self.write_m(bus, b, a, r as u16);
                    self.set_nz8(r);
                } else {
                    let r = v.wrapping_add(1);
                    self.write_m(bus, b, a, r);
                    self.set_nz16(r);
                }
                6
            }
            0xC6 | 0xCE | 0xD6 | 0xDE => {
                let (b, a) = self.rmw_addr(bus, op);
                let v = self.read_m(bus, b, a);
                if self.flag_m() {
                    let r = (v as u8).wrapping_sub(1);
                    self.write_m(bus, b, a, r as u16);
                    self.set_nz8(r);
                } else {
                    let r = v.wrapping_sub(1);
                    self.write_m(bus, b, a, r);
                    self.set_nz16(r);
                }
                6
            }
            0xE8 => {
                if self.flag_x() {
                    let r = (self.x as u8).wrapping_add(1);
                    self.x = r as u16;
                    self.set_nz8(r);
                } else {
                    self.x = self.x.wrapping_add(1);
                    self.set_nz16(self.x);
                }
                2
            }
            0xCA => {
                if self.flag_x() {
                    let r = (self.x as u8).wrapping_sub(1);
                    self.x = r as u16;
                    self.set_nz8(r);
                } else {
                    self.x = self.x.wrapping_sub(1);
                    self.set_nz16(self.x);
                }
                2
            }
            0xC8 => {
                if self.flag_x() {
                    let r = (self.y as u8).wrapping_add(1);
                    self.y = r as u16;
                    self.set_nz8(r);
                } else {
                    self.y = self.y.wrapping_add(1);
                    self.set_nz16(self.y);
                }
                2
            }
            0x88 => {
                if self.flag_x() {
                    let r = (self.y as u8).wrapping_sub(1);
                    self.y = r as u16;
                    self.set_nz8(r);
                } else {
                    self.y = self.y.wrapping_sub(1);
                    self.set_nz16(self.y);
                }
                2
            }

            // ---- Branches ----
            0x10 => self.branch(bus, !self.flag(FLAG_N)),
            0x30 => self.branch(bus, self.flag(FLAG_N)),
            0x50 => self.branch(bus, !self.flag(FLAG_V)),
            0x70 => self.branch(bus, self.flag(FLAG_V)),
            0x90 => self.branch(bus, !self.flag(FLAG_C)),
            0xB0 => self.branch(bus, self.flag(FLAG_C)),
            0xD0 => self.branch(bus, !self.flag(FLAG_Z)),
            0xF0 => self.branch(bus, self.flag(FLAG_Z)),
            0x80 => self.branch(bus, true),
            0x82 => {
                let rel = self.fetch16(bus) as i16;
                self.pc = self.pc.wrapping_add(rel as u16);
                4
            }

            // ---- Jumps & Calls ----
            0x4C => {
                self.pc = self.fetch16(bus);
                3
            }
            0x5C => {
                let (b, a) = self.fetch24(bus);
                self.pbr = b;
                self.pc = a;
                4
            }
            0x6C => {
                let ptr = self.fetch16(bus);
                self.pc = self.read16_bank(bus, 0x00, ptr);
                5
            }
            0x7C => {
                let ptr = self.fetch16(bus).wrapping_add(self.x);
                self.pc = self.read16_bank(bus, self.pbr, ptr);
                6
            }
            0xDC => {
                let ptr = self.fetch16(bus);
                let lo = bus.read(0x00, ptr);
                let hi = bus.read(0x00, ptr.wrapping_add(1));
                let bank = bus.read(0x00, ptr.wrapping_add(2));
                self.pbr = bank;
                self.pc = u16::from_le_bytes([lo, hi]);
                6
            }
            0x20 => {
                let target = self.fetch16(bus);
                let ret = self.pc.wrapping_sub(1);
                self.push16(bus, ret);
                self.pc = target;
                6
            }
            0x22 => {
                let (b, target) = self.fetch24(bus);
                let ret = self.pc.wrapping_sub(1);
                self.push8(bus, self.pbr);
                self.push16(bus, ret);
                self.pbr = b;
                self.pc = target;
                8
            }
            0xFC => {
                let ptr = self.fetch16(bus).wrapping_add(self.x);
                let ret = self.pc.wrapping_sub(1);
                self.push16(bus, ret);
                self.pc = self.read16_bank(bus, self.pbr, ptr);
                8
            }
            0x60 => {
                self.pc = self.pull16(bus).wrapping_add(1);
                6
            }
            0x6B => {
                let pc = self.pull16(bus).wrapping_add(1);
                let bank = self.pull8(bus);
                self.pbr = bank;
                self.pc = pc;
                6
            }
            0x40 => {
                let p = self.pull8(bus);
                self.set_p(p);
                self.pc = self.pull16(bus);
                if !self.e {
                    self.pbr = self.pull8(bus);
                }
                7
            }

            // ---- Stack ----
            0x48 => {
                if self.flag_m() { self.push8(bus, self.a as u8); } else { self.push16(bus, self.a); }
                4
            }
            0x68 => {
                if self.flag_m() {
                    let v = self.pull8(bus);
                    self.a = (self.a & 0xFF00) | (v as u16);
                    self.set_nz8(v);
                } else {
                    let v = self.pull16(bus);
                    self.a = v;
                    self.set_nz16(v);
                }
                4
            }
            0xDA => {
                if self.flag_x() { self.push8(bus, self.x as u8); } else { self.push16(bus, self.x); }
                4
            }
            0xFA => {
                if self.flag_x() {
                    let v = self.pull8(bus);
                    self.x = v as u16;
                    self.set_nz8(v);
                } else {
                    let v = self.pull16(bus);
                    self.x = v;
                    self.set_nz16(v);
                }
                4
            }
            0x5A => {
                if self.flag_x() { self.push8(bus, self.y as u8); } else { self.push16(bus, self.y); }
                4
            }
            0x7A => {
                if self.flag_x() {
                    let v = self.pull8(bus);
                    self.y = v as u16;
                    self.set_nz8(v);
                } else {
                    let v = self.pull16(bus);
                    self.y = v;
                    self.set_nz16(v);
                }
                4
            }
            0x08 => { self.push8(bus, self.p); 3 }
            0x28 => { let p = self.pull8(bus); self.set_p(p); 4 }
            0x8B => { self.push8(bus, self.dbr); 3 }
            0xAB => { self.dbr = self.pull8(bus); self.set_nz8(self.dbr); 4 }
            0x4B => { self.push8(bus, self.pbr); 3 }
            0x0B => { self.push16(bus, self.d); 4 }
            0x2B => { self.d = self.pull16(bus); self.set_nz16(self.d); 5 }
            0xF4 => { let v = self.fetch16(bus); self.push16(bus, v); 5 }
            0xD4 => {
                let off = self.fetch8(bus);
                let ptr = self.dp_addr(off);
                let v = self.read16_dp(bus, ptr);
                self.push16(bus, v);
                6
            }
            0x62 => {
                let rel = self.fetch16(bus);
                let v = self.pc.wrapping_add(rel);
                self.push16(bus, v);
                6
            }

            // ---- Transfers ----
            0xAA => {
                if self.flag_x() {
                    let v = self.a as u8;
                    self.x = v as u16;
                    self.set_nz8(v);
                } else {
                    self.x = self.a;
                    self.set_nz16(self.x);
                }
                2
            }
            0xA8 => {
                if self.flag_x() {
                    let v = self.a as u8;
                    self.y = v as u16;
                    self.set_nz8(v);
                } else {
                    self.y = self.a;
                    self.set_nz16(self.y);
                }
                2
            }
            0x8A => {
                if self.flag_m() {
                    let v = self.x as u8;
                    self.a = (self.a & 0xFF00) | (v as u16);
                    self.set_nz8(v);
                } else {
                    self.a = self.x;
                    self.set_nz16(self.a);
                }
                2
            }
            0x98 => {
                if self.flag_m() {
                    let v = self.y as u8;
                    self.a = (self.a & 0xFF00) | (v as u16);
                    self.set_nz8(v);
                } else {
                    self.a = self.y;
                    self.set_nz16(self.a);
                }
                2
            }
            0x9B => {
                if self.flag_x() {
                    let v = self.x as u8;
                    self.y = v as u16;
                    self.set_nz8(v);
                } else {
                    self.y = self.x;
                    self.set_nz16(self.y);
                }
                2
            }
            0xBB => {
                if self.flag_x() {
                    let v = self.y as u8;
                    self.x = v as u16;
                    self.set_nz8(v);
                } else {
                    self.x = self.y;
                    self.set_nz16(self.x);
                }
                2
            }
            0xBA => {
                if self.flag_x() {
                    let v = self.s as u8;
                    self.x = v as u16;
                    self.set_nz8(v);
                } else {
                    self.x = self.s;
                    self.set_nz16(self.x);
                }
                2
            }
            0x9A => {
                if self.e {
                    self.s = 0x0100 | (self.x & 0x00FF);
                } else {
                    self.s = self.x;
                }
                2
            }
            0x5B => { self.d = self.a; self.set_nz16(self.d); 2 }
            0x7B => { self.a = self.d; self.set_nz16(self.a); 2 }
            0x1B => {
                self.s = if self.e { 0x0100 | (self.a & 0x00FF) } else { self.a };
                2
            }
            0x3B => { self.a = self.s; self.set_nz16(self.a); 2 }
            0xEB => {
                self.a = self.a.swap_bytes();
                self.set_nz8(self.a as u8);
                3
            }

            // ---- Flags ----
            0x18 => { self.set_flag(FLAG_C, false); 2 }
            0x38 => { self.set_flag(FLAG_C, true); 2 }
            0x58 => { self.set_flag(FLAG_I, false); 2 }
            0x78 => { self.set_flag(FLAG_I, true); 2 }
            0xB8 => { self.set_flag(FLAG_V, false); 2 }
            0xD8 => { self.set_flag(FLAG_D, false); 2 }
            0xF8 => { self.set_flag(FLAG_D, true); 2 }
            0xC2 => {
                let mask = self.fetch8(bus);
                self.p &= !mask;
                self.enforce_flags();
                3
            }
            0xE2 => {
                let mask = self.fetch8(bus);
                self.p |= mask;
                self.enforce_flags();
                3
            }
            0xFB => {
                let old_c = self.flag(FLAG_C);
                let old_e = self.e;
                self.e = old_c;
                self.set_flag(FLAG_C, old_e);
                self.enforce_flags();
                2
            }

            // ---- Block Move (MVP / MVN) ----
            0x44 => {
                let dst_bank = self.fetch8(bus);
                let src_bank = self.fetch8(bus);
                self.dbr = dst_bank;
                let byte = bus.read(src_bank, self.x);
                bus.write(dst_bank, self.y, byte);
                self.x = self.x.wrapping_sub(1);
                self.y = self.y.wrapping_sub(1);
                if self.flag_x() {
                    self.x &= 0xFF;
                    self.y &= 0xFF;
                }
                self.a = self.a.wrapping_sub(1);
                if self.a != 0xFFFF {
                    self.pc = self.pc.wrapping_sub(3);
                }
                7
            }
            0x54 => {
                let dst_bank = self.fetch8(bus);
                let src_bank = self.fetch8(bus);
                self.dbr = dst_bank;
                let byte = bus.read(src_bank, self.x);
                bus.write(dst_bank, self.y, byte);
                self.x = self.x.wrapping_add(1);
                self.y = self.y.wrapping_add(1);
                if self.flag_x() {
                    self.x &= 0xFF;
                    self.y &= 0xFF;
                }
                self.a = self.a.wrapping_sub(1);
                if self.a != 0xFFFF {
                    self.pc = self.pc.wrapping_sub(3);
                }
                7
            }

            // ---- Misc / Interrupts ----
            0x00 => {
                let _sig = self.fetch8(bus);
                if !self.e { self.push8(bus, self.pbr); }
                self.push16(bus, self.pc);
                self.push8(bus, self.p);
                self.p |= FLAG_I;
                self.p &= !FLAG_D;
                self.pbr = 0;
                let vec = if self.e { 0xFFFE } else { 0xFFE6 };
                self.pc = self.read16_bank(bus, 0x00, vec);
                7
            }
            0x02 => {
                let _sig = self.fetch8(bus);
                if !self.e { self.push8(bus, self.pbr); }
                self.push16(bus, self.pc);
                self.push8(bus, self.p);
                self.p |= FLAG_I;
                self.p &= !FLAG_D;
                self.pbr = 0;
                let vec = if self.e { 0xFFF4 } else { 0xFFE4 };
                self.pc = self.read16_bank(bus, 0x00, vec);
                7
            }
            0xCB => { self.waiting = true; 3 }
            0xDB => { self.stopped = true; 3 }
            0xEA => 2,
            0x42 => { let _ = self.fetch8(bus); 2 } // WDM
        };

        self.cycles += cyc as u64;
        cyc
    }

    fn alu_addr(&mut self, bus: &mut SnesBus, low: u8) -> (u8, u16) {
        match low {
            0x01 => self.addr_dp_x_ind(bus),
            0x03 => self.addr_sr(bus),
            0x05 => self.addr_dp(bus),
            0x07 => self.addr_dp_ind_long(bus),
            0x0D => self.addr_abs(bus),
            0x0F => self.addr_long(bus),
            0x11 => self.addr_dp_ind_y(bus),
            0x12 => self.addr_dp_ind(bus),
            0x13 => self.addr_sr_ind_y(bus),
            0x15 => self.addr_dp_x(bus),
            0x17 => self.addr_dp_ind_long_y(bus),
            0x19 => self.addr_abs_y(bus),
            0x1D => self.addr_abs_x(bus),
            0x1F => self.addr_long_x(bus),
            _ => unreachable!("invalid ALU addr mode 0x{low:02X}"),
        }
    }

    fn read_alu_operand(&mut self, bus: &mut SnesBus, low: u8) -> u16 {
        if low == 0x09 {
            if self.flag_m() {
                self.fetch8(bus) as u16
            } else {
                self.fetch16(bus)
            }
        } else {
            let (b, a) = self.alu_addr(bus, low);
            self.read_m(bus, b, a)
        }
    }

    fn rmw_addr(&mut self, bus: &mut SnesBus, op: u8) -> (u8, u16) {
        match op & 0x1F {
            0x06 => self.addr_dp(bus),
            0x0E => self.addr_abs(bus),
            0x16 => self.addr_dp_x(bus),
            0x1E => self.addr_abs_x(bus),
            _ => unreachable!("invalid RMW addr mode 0x{op:02X}"),
        }
    }
}
