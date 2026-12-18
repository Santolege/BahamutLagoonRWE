use crate::ppu::Ppu;
use crate::rom::RomImage;
use crate::spc700::Spc700;

#[derive(Debug, Clone, Copy, Default)]
pub struct DmaChannel {
    pub dmap: u8,       // $43x0
    pub bbad: u8,       // $43x1
    pub a1t: u16,       // $43x2-$43x3
    pub a1b: u8,        // $43x4
    pub das: u16,       // $43x5-$43x6 (DMA size / HDMA indirect addr)
    pub dasb: u8,       // $43x7 (HDMA indirect bank)
    pub a2a: u16,       // $43x8-$43x9 (HDMA table current addr)
    pub ntlr: u8,       // $43xA (HDMA line counter)
    pub unused_b: u8,   // $43xB / $43xF
    pub hdma_active: bool,
    pub hdma_do_transfer: bool,
}

pub struct SnesBus {
    pub rom: RomImage,
    pub wram: Box<[u8; 0x20000]>,
    pub sram: Vec<u8>,
    pub sram_dirty: bool,
    pub ppu: Ppu,
    pub apu: Spc700,

    // WRAM access port ($2180-$2183)
    pub wmadd: u32,

    // CPU I/O ($4200-$421F)
    pub nmitimen: u8,
    pub wrio: u8,
    pub wrmpya: u8,
    pub wrmpyb: u8,
    pub wrdiv: u16,
    pub wrdivb: u8,
    pub rddiv: u16,
    pub rdmpy: u16,
    pub htime: u16,
    pub vtime: u16,
    pub hdmaen: u8,
    pub memsel: u8,

    pub rdnmi: u8,
    pub timeup: u8,
    pub hvbjoy: u8,

    // Joypad state (bit 15..0: B, Y, Select, Start, Up, Down, Left, Right, A, X, L, R, 0, 0, 0, 0)
    pub joy1_live: u16,
    pub joy2_live: u16,
    pub joy1_auto: u16,
    pub joy2_auto: u16,
    joy_strobe: bool,
    joy1_shift: u32,
    joy2_shift: u32,

    pub dma: [DmaChannel; 8],
    pub open_bus: u8,
    pub nmi_pending: bool,
    pub irq_pending: bool,
    pub dma_cycles: u32,
}

impl SnesBus {
    pub fn new(rom: RomImage) -> Self {
        let sram_size = rom.sram_size_bytes().max(0x2000);
        Self {
            rom,
            wram: Box::new([0u8; 0x20000]),
            sram: vec![0u8; sram_size],
            sram_dirty: false,
            ppu: Ppu::new(),
            apu: Spc700::new(),
            wmadd: 0,
            nmitimen: 0,
            wrio: 0xFF,
            wrmpya: 0xFF,
            wrmpyb: 0,
            wrdiv: 0xFFFF,
            wrdivb: 0,
            rddiv: 0,
            rdmpy: 0,
            htime: 0x1FF,
            vtime: 0x1FF,
            hdmaen: 0,
            memsel: 0,
            rdnmi: 0x02,
            timeup: 0,
            hvbjoy: 0,
            joy1_live: 0,
            joy2_live: 0,
            joy1_auto: 0,
            joy2_auto: 0,
            joy_strobe: false,
            joy1_shift: 0,
            joy2_shift: 0,
            dma: [DmaChannel::default(); 8],
            open_bus: 0,
            nmi_pending: false,
            irq_pending: false,
            dma_cycles: 0,
        }
    }

    pub fn load_sram(&mut self, data: &[u8]) {
        let n = data.len().min(self.sram.len());
        self.sram[..n].copy_from_slice(&data[..n]);
        self.sram_dirty = false;
    }

    #[inline]
    pub fn read(&mut self, bank: u8, addr: u16) -> u8 {
        let val = match bank {
            0x7E => self.wram[addr as usize],
            0x7F => self.wram[0x10000 + addr as usize],
            0x40..=0x7D | 0xC0..=0xFF => self.rom.read_hirom(bank, addr),
            // Banks 0x00..=0x3F and 0x80..=0xBF
            _ => match addr {
                0x0000..=0x1FFF => self.wram[addr as usize],
                0x2100..=0x213F => self.ppu.read_reg(addr, self.open_bus),
                0x2140..=0x217F => self.apu.cpu_read_port((addr & 3) as usize),
                0x2180 => {
                    let v = self.wram[(self.wmadd & 0x1FFFF) as usize];
                    self.wmadd = (self.wmadd + 1) & 0x1FFFF;
                    v
                }
                0x4016 => {
                    if self.joy_strobe {
                        self.joy1_shift = (self.joy1_live as u32) | 0xFFFF_0000;
                    }
                    let bit = ((self.joy1_shift >> 15) & 1) as u8;
                    self.joy1_shift = (self.joy1_shift << 1) | 1;
                    bit
                }
                0x4017 => {
                    if self.joy_strobe {
                        self.joy2_shift = (self.joy2_live as u32) | 0xFFFF_0000;
                    }
                    let bit = ((self.joy2_shift >> 15) & 1) as u8;
                    self.joy2_shift = (self.joy2_shift << 1) | 1;
                    bit | 0x1C
                }
                0x4210 => {
                    let v = (self.rdnmi & 0x80) | 0x02 | (self.open_bus & 0x70);
                    self.rdnmi &= !0x80;
                    v
                }
                0x4211 => {
                    let v = (self.timeup & 0x80) | (self.open_bus & 0x7F);
                    self.timeup = 0;
                    self.irq_pending = false;
                    v
                }
                0x4212 => self.hvbjoy | (self.open_bus & 0x3E),
                0x4213 => self.wrio,
                0x4214 => self.rddiv as u8,
                0x4215 => (self.rddiv >> 8) as u8,
                0x4216 => self.rdmpy as u8,
                0x4217 => (self.rdmpy >> 8) as u8,
                0x4218 => self.joy1_auto as u8,
                0x4219 => (self.joy1_auto >> 8) as u8,
                0x421A => self.joy2_auto as u8,
                0x421B => (self.joy2_auto >> 8) as u8,
                0x421C..=0x421F => 0,
                0x4300..=0x437F => self.read_dma_reg(addr),
                0x6000..=0x7FFF => {
                    if matches!(bank, 0x20..=0x3F | 0xA0..=0xBF) && !self.sram.is_empty() {
                        let mask = self.sram.len() - 1;
                        let idx = (((bank & 0x1F) as usize) << 13) | ((addr as usize) & 0x1FFF);
                        self.sram[idx & mask]
                    } else {
                        self.open_bus
                    }
                }
                0x8000..=0xFFFF => self.rom.read_hirom(bank, addr),
                _ => self.open_bus,
            },
        };
        self.open_bus = val;
        val
    }

    #[inline]
    pub fn write(&mut self, bank: u8, addr: u16, val: u8) {
        self.open_bus = val;
        match bank {
            0x7E => self.wram[addr as usize] = val,
            0x7F => self.wram[0x10000 + addr as usize] = val,
            0x40..=0x7D | 0xC0..=0xFF => {}
            _ => match addr {
                0x0000..=0x1FFF => self.wram[addr as usize] = val,
                0x2100..=0x213F => self.ppu.write_reg(addr, val),
                0x2140..=0x217F => self.apu.cpu_write_port((addr & 3) as usize, val),
                0x2180 => {
                    self.wram[(self.wmadd & 0x1FFFF) as usize] = val;
                    self.wmadd = (self.wmadd + 1) & 0x1FFFF;
                }
                0x2181 => self.wmadd = (self.wmadd & 0x1FF00) | (val as u32),
                0x2182 => self.wmadd = (self.wmadd & 0x100FF) | ((val as u32) << 8),
                0x2183 => self.wmadd = (self.wmadd & 0x0FFFF) | (((val & 1) as u32) << 16),
                0x4016 => {
                    let prev = self.joy_strobe;
                    self.joy_strobe = (val & 1) != 0;
                    if prev && !self.joy_strobe {
                        self.joy1_shift = (self.joy1_live as u32) | 0xFFFF_0000;
                        self.joy2_shift = (self.joy2_live as u32) | 0xFFFF_0000;
                    }
                }
                0x4200 => {
                    let prev_nmi_en = (self.nmitimen & 0x80) != 0;
                    self.nmitimen = val;
                    if !prev_nmi_en && (val & 0x80) != 0 && (self.rdnmi & 0x80) != 0 {
                        self.nmi_pending = true;
                    }
                    if (val & 0x30) == 0 {
                        self.timeup = 0;
                        self.irq_pending = false;
                    }
                }
                0x4201 => self.wrio = val,
                0x4202 => self.wrmpya = val,
                0x4203 => {
                    self.wrmpyb = val;
                    self.rdmpy = (self.wrmpya as u16) * (self.wrmpyb as u16);
                }
                0x4204 => self.wrdiv = (self.wrdiv & 0xFF00) | (val as u16),
                0x4205 => self.wrdiv = (self.wrdiv & 0x00FF) | ((val as u16) << 8),
                0x4206 => {
                    self.wrdivb = val;
                    if val == 0 {
                        self.rddiv = 0xFFFF;
                        self.rdmpy = self.wrdiv;
                    } else {
                        self.rddiv = self.wrdiv / (val as u16);
                        self.rdmpy = self.wrdiv % (val as u16);
                    }
                }
                0x4207 => self.htime = (self.htime & 0x100) | (val as u16),
                0x4208 => self.htime = (self.htime & 0x0FF) | (((val & 1) as u16) << 8),
                0x4209 => self.vtime = (self.vtime & 0x100) | (val as u16),
                0x420A => self.vtime = (self.vtime & 0x0FF) | (((val & 1) as u16) << 8),
                0x420B => self.run_gdma(val),
                0x420C => self.hdmaen = val,
                0x420D => self.memsel = val & 1,
                0x4300..=0x437F => self.write_dma_reg(addr, val),
                0x6000..=0x7FFF => {
                    if matches!(bank, 0x20..=0x3F | 0xA0..=0xBF) && !self.sram.is_empty() {
                        let mask = self.sram.len() - 1;
                        let idx = (((bank & 0x1F) as usize) << 13) | ((addr as usize) & 0x1FFF);
                        self.sram[idx & mask] = val;
                        self.sram_dirty = true;
                    }
                }
                _ => {}
            },
        }
    }

    fn read_dma_reg(&self, addr: u16) -> u8 {
        let ch = ((addr >> 4) & 7) as usize;
        let c = &self.dma[ch];
        match addr & 0x0F {
            0x0 => c.dmap,
            0x1 => c.bbad,
            0x2 => c.a1t as u8,
            0x3 => (c.a1t >> 8) as u8,
            0x4 => c.a1b,
            0x5 => c.das as u8,
            0x6 => (c.das >> 8) as u8,
            0x7 => c.dasb,
            0x8 => c.a2a as u8,
            0x9 => (c.a2a >> 8) as u8,
            0xA => c.ntlr,
            0xB | 0xF => c.unused_b,
            _ => self.open_bus,
        }
    }

    fn write_dma_reg(&mut self, addr: u16, val: u8) {
        let ch = ((addr >> 4) & 7) as usize;
        let c = &mut self.dma[ch];
        match addr & 0x0F {
            0x0 => c.dmap = val,
            0x1 => c.bbad = val,
            0x2 => c.a1t = (c.a1t & 0xFF00) | (val as u16),
            0x3 => c.a1t = (c.a1t & 0x00FF) | ((val as u16) << 8),
            0x4 => c.a1b = val,
            0x5 => c.das = (c.das & 0xFF00) | (val as u16),
            0x6 => c.das = (c.das & 0x00FF) | ((val as u16) << 8),
            0x7 => c.dasb = val,
            0x8 => c.a2a = (c.a2a & 0xFF00) | (val as u16),
            0x9 => c.a2a = (c.a2a & 0x00FF) | ((val as u16) << 8),
            0xA => c.ntlr = val,
            0xB | 0xF => c.unused_b = val,
            _ => {}
        }
    }

    fn b_bus_read(&mut self, reg: u8) -> u8 {
        self.read(0x00, 0x2100 | (reg as u16))
    }

    fn b_bus_write(&mut self, reg: u8, val: u8) {
        self.write(0x00, 0x2100 | (reg as u16), val);
    }

    fn run_gdma(&mut self, mask: u8) {
        if mask == 0 {
            return;
        }
        const OFFSETS: [[u8; 4]; 8] = [
            [0, 0, 0, 0],
            [0, 1, 0, 1],
            [0, 0, 0, 0],
            [0, 0, 1, 1],
            [0, 1, 2, 3],
            [0, 1, 0, 1],
            [0, 0, 0, 0],
            [0, 0, 1, 1],
        ];
        for ch in 0..8 {
            if (mask & (1 << ch)) == 0 {
                continue;
            }
            let dmap = self.dma[ch].dmap;
            let bbad = self.dma[ch].bbad;
            let bank = self.dma[ch].a1b;
            let mut a1t = self.dma[ch].a1t;
            let mut count = if self.dma[ch].das == 0 {
                0x10000usize
            } else {
                self.dma[ch].das as usize
            };
            let dir_b_to_a = (dmap & 0x80) != 0;
            let fixed = (dmap & 0x08) != 0;
            let dec = (dmap & 0x10) != 0;
            let pattern = OFFSETS[(dmap & 7) as usize];

            let mut step = 0usize;
            while count > 0 {
                let b_reg = bbad.wrapping_add(pattern[step & 3]);
                if dir_b_to_a {
                    let v = self.b_bus_read(b_reg);
                    self.write(bank, a1t, v);
                } else {
                    let v = self.read(bank, a1t);
                    self.b_bus_write(b_reg, v);
                }
                if !fixed {
                    if dec {
                        a1t = a1t.wrapping_sub(1);
                    } else {
                        a1t = a1t.wrapping_add(1);
                    }
                }
                step += 1;
                count -= 1;
                self.dma_cycles += 8;
            }
            self.dma[ch].a1t = a1t;
            self.dma[ch].das = 0;
        }
    }

    pub fn hdma_init(&mut self) {
        for ch in 0..8 {
            self.dma[ch].hdma_active = false;
            self.dma[ch].hdma_do_transfer = false;
            if (self.hdmaen & (1 << ch)) == 0 {
                continue;
            }
            let a1t = self.dma[ch].a1t;
            let a1b = self.dma[ch].a1b;
            self.dma[ch].a2a = a1t;
            let ntlr = self.read(a1b, a1t);
            self.dma[ch].a2a = a1t.wrapping_add(1);
            self.dma[ch].ntlr = ntlr;
            if ntlr == 0 {
                continue;
            }
            if (self.dma[ch].dmap & 0x40) != 0 {
                let a2a = self.dma[ch].a2a;
                let lo = self.read(a1b, a2a);
                let hi = self.read(a1b, a2a.wrapping_add(1));
                self.dma[ch].das = u16::from_le_bytes([lo, hi]);
                self.dma[ch].a2a = a2a.wrapping_add(2);
            }
            self.dma[ch].hdma_active = true;
            self.dma[ch].hdma_do_transfer = true;
        }
    }

    pub fn hdma_run_scanline(&mut self) {
        if self.hdmaen == 0 {
            return;
        }
        const LEN: [usize; 8] = [1, 2, 2, 4, 4, 4, 2, 4];
        const OFFSETS: [[u8; 4]; 8] = [
            [0, 0, 0, 0],
            [0, 1, 0, 1],
            [0, 0, 0, 0],
            [0, 0, 1, 1],
            [0, 1, 2, 3],
            [0, 1, 0, 1],
            [0, 0, 0, 0],
            [0, 0, 1, 1],
        ];
        for ch in 0..8 {
            if (self.hdmaen & (1 << ch)) == 0 || !self.dma[ch].hdma_active {
                continue;
            }
            let dmap = self.dma[ch].dmap;
            let bbad = self.dma[ch].bbad;
            let indirect = (dmap & 0x40) != 0;
            let mode = (dmap & 7) as usize;

            if self.dma[ch].hdma_do_transfer {
                for i in 0..LEN[mode] {
                    let b_reg = bbad.wrapping_add(OFFSETS[mode][i]);
                    let val = if indirect {
                        let bank = self.dma[ch].dasb;
                        let addr = self.dma[ch].das;
                        self.dma[ch].das = addr.wrapping_add(1);
                        self.read(bank, addr)
                    } else {
                        let bank = self.dma[ch].a1b;
                        let addr = self.dma[ch].a2a;
                        self.dma[ch].a2a = addr.wrapping_add(1);
                        self.read(bank, addr)
                    };
                    if (dmap & 0x80) == 0 {
                        self.b_bus_write(b_reg, val);
                    }
                }
            }

            let repeat = (self.dma[ch].ntlr & 0x80) != 0;
            let next_cnt = (self.dma[ch].ntlr & 0x7F).wrapping_sub(1);
            self.dma[ch].ntlr = (self.dma[ch].ntlr & 0x80) | (next_cnt & 0x7F);
            self.dma[ch].hdma_do_transfer = repeat;

            if (self.dma[ch].ntlr & 0x7F) == 0 {
                let bank = self.dma[ch].a1b;
                let a2a = self.dma[ch].a2a;
                let ntlr = self.read(bank, a2a);
                self.dma[ch].a2a = a2a.wrapping_add(1);
                self.dma[ch].ntlr = ntlr;
                if ntlr == 0 {
                    self.dma[ch].hdma_active = false;
                } else {
                    if indirect {
                        let a2a2 = self.dma[ch].a2a;
                        let lo = self.read(bank, a2a2);
                        let hi = self.read(bank, a2a2.wrapping_add(1));
                        self.dma[ch].das = u16::from_le_bytes([lo, hi]);
                        self.dma[ch].a2a = a2a2.wrapping_add(2);
                    }
                    self.dma[ch].hdma_do_transfer = true;
                }
            }
        }
    }
}
