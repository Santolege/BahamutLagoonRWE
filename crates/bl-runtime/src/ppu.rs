pub const SCREEN_WIDTH: usize = 256;
pub const SCREEN_HEIGHT: usize = 224;

#[derive(Clone, Copy, Default, serde::Serialize, serde::Deserialize)]
struct BgLayer {
    tilemap_base: u16, // in words (0..0x8000)
    tilemap_w64: bool,
    tilemap_h64: bool,
    chr_base: u16,     // in words
    hofs: u16,
    vofs: u16,
    tile_16x16: bool,
}

#[derive(Clone, Copy, Default)]
struct Pixel {
    color: u16, // BGR555
    layer: u8,  // 0..3 = BG1..BG4, 4 = OBJ, 5 = Backdrop
    math_eligible: bool,
}

// Savestates store video registers in the header. The large memories
// stay in their original binary sections, independent of the host UI.
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Ppu {
    /// Host supplies the title artwork after scaling the SNES frame.
    #[serde(skip)]
    pub host_title_logo: bool,
    #[serde(skip)]
    pub framebuffer: Vec<u32>, // 256 * 224, 0x00RRGGBB
    #[serde(skip)]
    pub vram: Box<[u16; 0x8000]>,
    #[serde(skip)]
    pub cgram: [u16; 256],
    #[serde(skip)]
    pub oam: [u8; 544],

    // Optional replacements for text tiles, never written into emulated VRAM.
    #[serde(skip)]
    pub(crate) labels: Vec<Option<(u16,[u8;8])>>,

    #[serde(skip)]
    pub(crate) phase_ink: Vec<u8>,

    // Display & mode
    pub inidisp: u8,
    pub obsel: u8,
    pub bgmode: u8,
    pub mosaic: u8,
    bg: [BgLayer; 4],
    bgofs_latch: u8,
    bghofs_latch: u8,

    // VRAM state
    vmain: u8,
    vmadd: u16,
    vram_prefetch: u16,

    // CGRAM state
    cgadd: u8,
    cg_latch: u8,
    cg_second: bool,

    // OAM state
    oamadd_reload: u16,
    oamadd: u16,
    oam_latch: u8,
    oam_prio: bool,

    // Mode 7
    m7sel: u8,
    m7a: i16,
    m7b: i16,
    m7c: i16,
    m7d: i16,
    m7x: i16,
    m7y: i16,
    m7hofs: i16,
    m7vofs: i16,
    m7_latch: u8,
    mpy: i32,

    // Windows
    w12sel: u8,
    w34sel: u8,
    wobjsel: u8,
    wh0: u8,
    wh1: u8,
    wh2: u8,
    wh3: u8,
    wbglog: u8,
    wobjlog: u8,
    pub tm: u8,
    pub ts: u8,
    tmw: u8,
    tsw: u8,

    // Color math
    cgwsel: u8,
    cgadsub: u8,
    fixed_r: u8,
    fixed_g: u8,
    fixed_b: u8,
    setini: u8,

    // Counters
    pub current_scanline: u16,
    pub current_dot: u16,
    ophct: u16,
    opvct: u16,
    ophct_hi: bool,
    opvct_hi: bool,
    counter_latched: bool,
}

impl Default for Ppu {
    fn default() -> Self {
        Self::new()
    }
}

impl Ppu {
    pub(crate) fn save_maps(&self) -> bool {
        self.bg[0].tilemap_base==0x3800 && self.bg[1].chr_base==0x1000
    }

    pub(crate) fn squad_maps(&self) -> bool {
        self.bg[1].tilemap_base==0x5000 && self.bg[2].tilemap_base==0x4800
    }

    pub fn new() -> Self {
        Self {
            host_title_logo: false,
            labels: Vec::new(),
            phase_ink: Vec::new(),
            framebuffer: vec![0u32; SCREEN_WIDTH * SCREEN_HEIGHT],
            vram: Box::new([0u16; 0x8000]),
            cgram: [0u16; 256],
            oam: [0u8; 544],
            inidisp: 0x80,
            obsel: 0,
            bgmode: 0,
            mosaic: 0,
            bg: [BgLayer::default(); 4],
            bgofs_latch: 0,
            bghofs_latch: 0,
            vmain: 0,
            vmadd: 0,
            vram_prefetch: 0,
            cgadd: 0,
            cg_latch: 0,
            cg_second: false,
            oamadd_reload: 0,
            oamadd: 0,
            oam_latch: 0,
            oam_prio: false,
            m7sel: 0,
            m7a: 0,
            m7b: 0,
            m7c: 0,
            m7d: 0,
            m7x: 0,
            m7y: 0,
            m7hofs: 0,
            m7vofs: 0,
            m7_latch: 0,
            mpy: 0,
            w12sel: 0,
            w34sel: 0,
            wobjsel: 0,
            wh0: 0,
            wh1: 0,
            wh2: 0,
            wh3: 0,
            wbglog: 0,
            wobjlog: 0,
            tm: 0,
            ts: 0,
            tmw: 0,
            tsw: 0,
            cgwsel: 0,
            cgadsub: 0,
            fixed_r: 0,
            fixed_g: 0,
            fixed_b: 0,
            setini: 0,
            current_scanline: 0,
            current_dot: 0,
            ophct: 0,
            opvct: 0,
            ophct_hi: false,
            opvct_hi: false,
            counter_latched: false,
        }
    }

    pub fn on_vblank_start(&mut self) {
        if (self.inidisp & 0x80) == 0 {
            self.oamadd = self.oamadd_reload << 1;
        }
    }

    pub fn debug_summary(&self) -> String {
        format!(
            "INIDISP={:02X} BGMODE={:02X} SETINI={:02X} TM={:02X} TS={:02X} | BG1(tm={:04X} chr={:04X} h={} v={} w64={} h64={} 16={}) BG2(tm={:04X} chr={:04X} h={} v={} w64={} h64={} 16={}) BG3(tm={:04X} chr={:04X} h={} v={} w64={} h64={} 16={})",
            self.inidisp, self.bgmode, self.setini, self.tm, self.ts,
            self.bg[0].tilemap_base, self.bg[0].chr_base, self.bg[0].hofs, self.bg[0].vofs, self.bg[0].tilemap_w64, self.bg[0].tilemap_h64, self.bg[0].tile_16x16,
            self.bg[1].tilemap_base, self.bg[1].chr_base, self.bg[1].hofs, self.bg[1].vofs, self.bg[1].tilemap_w64, self.bg[1].tilemap_h64, self.bg[1].tile_16x16,
            self.bg[2].tilemap_base, self.bg[2].chr_base, self.bg[2].hofs, self.bg[2].vofs, self.bg[2].tilemap_w64, self.bg[2].tilemap_h64, self.bg[2].tile_16x16,
        )
    }

    #[inline]
    fn vram_remap(&self, addr: u16) -> usize {
        let a = addr as usize;
        match (self.vmain >> 2) & 3 {
            0 => a & 0x7FFF,
            1 => (a & 0x7F00) | ((a & 0xE0) >> 5) | ((a & 0x1F) << 3),
            2 => (a & 0x7E00) | ((a & 0x1C0) >> 6) | ((a & 0x3F) << 3),
            _ => (a & 0x7C00) | ((a & 0x380) >> 7) | ((a & 0x7F) << 3),
        }
    }

    #[inline]
    fn vram_step(&self) -> u16 {
        match self.vmain & 3 {
            0 => 1,
            1 => 32,
            _ => 128,
        }
    }

    #[inline]
    fn sign_ext13(v: u16) -> i16 {
        if (v & 0x1000) != 0 {
            (v | 0xE000) as i16
        } else {
            (v & 0x1FFF) as i16
        }
    }

    pub fn read_reg(&mut self, addr: u16, open_bus: u8) -> u8 {
        match addr {
            0x2134 => (self.mpy & 0xFF) as u8,
            0x2135 => ((self.mpy >> 8) & 0xFF) as u8,
            0x2136 => ((self.mpy >> 16) & 0xFF) as u8,
            0x2137 => {
                self.ophct = self.current_dot;
                self.opvct = self.current_scanline;
                self.counter_latched = true;
                open_bus
            }
            0x2138 => {
                let idx = self.oamadd as usize;
                let v = if idx < 544 {
                    self.oam[idx]
                } else {
                    self.oam[0x200 + (idx & 0x1F)]
                };
                self.oamadd = (self.oamadd + 1) & 0x3FF;
                v
            }
            0x2139 => {
                let v = self.vram_prefetch as u8;
                if (self.vmain & 0x80) == 0 {
                    let idx = self.vram_remap(self.vmadd);
                    self.vram_prefetch = self.vram[idx];
                    self.vmadd = self.vmadd.wrapping_add(self.vram_step());
                }
                v
            }
            0x213A => {
                let v = (self.vram_prefetch >> 8) as u8;
                if (self.vmain & 0x80) != 0 {
                    let idx = self.vram_remap(self.vmadd);
                    self.vram_prefetch = self.vram[idx];
                    self.vmadd = self.vmadd.wrapping_add(self.vram_step());
                }
                v
            }
            0x213B => {
                let c = self.cgram[self.cgadd as usize];
                let v = if !self.cg_second {
                    self.cg_second = true;
                    c as u8
                } else {
                    self.cg_second = false;
                    self.cgadd = self.cgadd.wrapping_add(1);
                    ((c >> 8) as u8 & 0x7F) | (open_bus & 0x80)
                };
                v
            }
            0x213C => {
                if !self.ophct_hi {
                    self.ophct_hi = true;
                    self.ophct as u8
                } else {
                    self.ophct_hi = false;
                    ((self.ophct >> 8) as u8 & 1) | (open_bus & 0xFE)
                }
            }
            0x213D => {
                if !self.opvct_hi {
                    self.opvct_hi = true;
                    self.opvct as u8
                } else {
                    self.opvct_hi = false;
                    ((self.opvct >> 8) as u8 & 1) | (open_bus & 0xFE)
                }
            }
            0x213E => 0x01, // PPU1 version 1
            0x213F => {
                let v = 0x01 | if self.counter_latched { 0x40 } else { 0 };
                self.counter_latched = false;
                self.ophct_hi = false;
                self.opvct_hi = false;
                v
            }
            _ => open_bus,
        }
    }

    pub fn write_reg(&mut self, addr: u16, val: u8) {
        match addr {
            0x2100 => self.inidisp = val,
            0x2101 => self.obsel = val,
            0x2102 => {
                self.oamadd_reload = (self.oamadd_reload & 0x100) | (val as u16);
                self.oamadd = self.oamadd_reload << 1;
            }
            0x2103 => {
                self.oamadd_reload = (self.oamadd_reload & 0x0FF) | (((val & 1) as u16) << 8);
                self.oam_prio = (val & 0x80) != 0;
                self.oamadd = self.oamadd_reload << 1;
            }
            0x2104 => {
                let idx = self.oamadd as usize;
                if idx < 512 {
                    if (idx & 1) == 0 {
                        self.oam_latch = val;
                    } else {
                        self.oam[idx - 1] = self.oam_latch;
                        self.oam[idx] = val;
                    }
                } else {
                    self.oam[0x200 + (idx & 0x1F)] = val;
                }
                self.oamadd = (self.oamadd + 1) & 0x3FF;
            }
            0x2105 => {
                self.bgmode = val;
                for i in 0..4 {
                    self.bg[i].tile_16x16 = (val & (0x10 << i)) != 0;
                }
            }
            0x2106 => self.mosaic = val,
            0x2107..=0x210A => {
                let i = (addr - 0x2107) as usize;
                self.bg[i].tilemap_base = ((val & 0xFC) as u16) << 8;
                self.bg[i].tilemap_w64 = (val & 1) != 0;
                self.bg[i].tilemap_h64 = (val & 2) != 0;
            }
            0x210B => {
                self.bg[0].chr_base = ((val & 0x0F) as u16) << 12;
                self.bg[1].chr_base = (((val >> 4) & 0x0F) as u16) << 12;
            }
            0x210C => {
                self.bg[2].chr_base = ((val & 0x0F) as u16) << 12;
                self.bg[3].chr_base = (((val >> 4) & 0x0F) as u16) << 12;
            }
            0x210D | 0x210F | 0x2111 | 0x2113 => {
                let i = ((addr - 0x210D) / 2) as usize;
                self.bg[i].hofs = ((val as u16) << 8)
                    | ((self.bgofs_latch as u16) & !7)
                    | ((self.bghofs_latch as u16) & 7);
                self.bgofs_latch = val;
                self.bghofs_latch = val;
                if i == 0 {
                    let v = ((val as u16) << 8) | (self.m7_latch as u16);
                    self.m7hofs = Self::sign_ext13(v);
                    self.m7_latch = val;
                }
            }
            0x210E | 0x2110 | 0x2112 | 0x2114 => {
                let i = ((addr - 0x210E) / 2) as usize;
                self.bg[i].vofs = ((val as u16) << 8) | (self.bgofs_latch as u16);
                self.bgofs_latch = val;
                if i == 0 {
                    let v = ((val as u16) << 8) | (self.m7_latch as u16);
                    self.m7vofs = Self::sign_ext13(v);
                    self.m7_latch = val;
                }
            }
            0x2115 => self.vmain = val,
            0x2116 => {
                self.vmadd = (self.vmadd & 0xFF00) | (val as u16);
                let idx = self.vram_remap(self.vmadd);
                self.vram_prefetch = self.vram[idx];
            }
            0x2117 => {
                self.vmadd = (self.vmadd & 0x00FF) | ((val as u16) << 8);
                let idx = self.vram_remap(self.vmadd);
                self.vram_prefetch = self.vram[idx];
            }
            0x2118 => {
                let idx = self.vram_remap(self.vmadd);
                self.vram[idx] = (self.vram[idx] & 0xFF00) | (val as u16);
                if (self.vmain & 0x80) == 0 {
                    self.vmadd = self.vmadd.wrapping_add(self.vram_step());
                }
            }
            0x2119 => {
                let idx = self.vram_remap(self.vmadd);
                self.vram[idx] = (self.vram[idx] & 0x00FF) | ((val as u16) << 8);
                if (self.vmain & 0x80) != 0 {
                    self.vmadd = self.vmadd.wrapping_add(self.vram_step());
                }
            }
            0x211A => self.m7sel = val,
            0x211B => {
                self.m7a = (((val as u16) << 8) | (self.m7_latch as u16)) as i16;
                self.m7_latch = val;
                self.mpy = (self.m7a as i32) * ((self.m7b >> 8) as i32);
            }
            0x211C => {
                self.m7b = (((val as u16) << 8) | (self.m7_latch as u16)) as i16;
                self.m7_latch = val;
                self.mpy = (self.m7a as i32) * ((val as i8) as i32);
            }
            0x211D => {
                self.m7c = (((val as u16) << 8) | (self.m7_latch as u16)) as i16;
                self.m7_latch = val;
            }
            0x211E => {
                self.m7d = (((val as u16) << 8) | (self.m7_latch as u16)) as i16;
                self.m7_latch = val;
            }
            0x211F => {
                let v = ((val as u16) << 8) | (self.m7_latch as u16);
                self.m7x = Self::sign_ext13(v);
                self.m7_latch = val;
            }
            0x2120 => {
                let v = ((val as u16) << 8) | (self.m7_latch as u16);
                self.m7y = Self::sign_ext13(v);
                self.m7_latch = val;
            }
            0x2121 => {
                self.cgadd = val;
                self.cg_second = false;
            }
            0x2122 => {
                if !self.cg_second {
                    self.cg_latch = val;
                    self.cg_second = true;
                } else {
                    let color = ((val as u16 & 0x7F) << 8) | (self.cg_latch as u16);
                    self.cgram[self.cgadd as usize] = color;
                    self.cgadd = self.cgadd.wrapping_add(1);
                    self.cg_second = false;
                }
            }
            0x2123 => self.w12sel = val,
            0x2124 => self.w34sel = val,
            0x2125 => self.wobjsel = val,
            0x2126 => self.wh0 = val,
            0x2127 => self.wh1 = val,
            0x2128 => self.wh2 = val,
            0x2129 => self.wh3 = val,
            0x212A => self.wbglog = val,
            0x212B => self.wobjlog = val,
            0x212C => self.tm = val,
            0x212D => self.ts = val,
            0x212E => self.tmw = val,
            0x212F => self.tsw = val,
            0x2130 => self.cgwsel = val,
            0x2131 => self.cgadsub = val,
            0x2132 => {
                let intensity = val & 0x1F;
                if (val & 0x20) != 0 { self.fixed_r = intensity; }
                if (val & 0x40) != 0 { self.fixed_g = intensity; }
                if (val & 0x80) != 0 { self.fixed_b = intensity; }
            }
            0x2133 => self.setini = val,
            _ => {}
        }
    }

    fn window_masked(&self, layer: usize, x: u8) -> bool {
        let (sel, log_bits) = match layer {
            0 => (self.w12sel & 0x0F, self.wbglog & 3),
            1 => ((self.w12sel >> 4) & 0x0F, (self.wbglog >> 2) & 3),
            2 => (self.w34sel & 0x0F, (self.wbglog >> 4) & 3),
            3 => ((self.w34sel >> 4) & 0x0F, (self.wbglog >> 6) & 3),
            4 => (self.wobjsel & 0x0F, self.wobjlog & 3),
            _ => ((self.wobjsel >> 4) & 0x0F, (self.wobjlog >> 2) & 3),
        };
        let w1_en = (sel & 0x02) != 0;
        let w2_en = (sel & 0x08) != 0;
        if !w1_en && !w2_en {
            return false;
        }
        let in1 = x >= self.wh0 && x <= self.wh1;
        let w1 = if (sel & 0x01) != 0 { !in1 } else { in1 };
        let in2 = x >= self.wh2 && x <= self.wh3;
        let w2 = if (sel & 0x04) != 0 { !in2 } else { in2 };

        match (w1_en, w2_en) {
            (true, false) => w1,
            (false, true) => w2,
            (true, true) => match log_bits {
                0 => w1 || w2,
                1 => w1 && w2,
                2 => w1 ^ w2,
                _ => !(w1 ^ w2),
            },
            _ => false,
        }
    }

    fn sample_bg_pixel(&self, bg_idx: usize, x: usize, y: usize, bpp: u8) -> (u8, bool) {
        let layer = &self.bg[bg_idx];
        let tile_size = if layer.tile_16x16 { 16 } else { 8 };
        let sx = (x + layer.hofs as usize) & 0x3FF;
        let sy = (y + layer.vofs as usize) & 0x3FF;

        let tx_total = sx / tile_size;
        let ty_total = sy / tile_size;
        let mut screen_idx = 0usize;
        if layer.tilemap_w64 && ((tx_total & 32) != 0) {
            screen_idx += 1;
        }
        if layer.tilemap_h64 && ((ty_total & 32) != 0) {
            screen_idx += if layer.tilemap_w64 { 2 } else { 1 };
        }
        let tx = tx_total & 31;
        let ty = ty_total & 31;
        let map_addr = (layer.tilemap_base as usize + screen_idx * 1024 + ty * 32 + tx) & 0x7FFF;
        let mut entry = self.vram[map_addr];
        // Each six-row phase caption has a matching unlettered gradient
        // in column zero. Use the normal BG scroll and colour arithmetic.
        let mut phase_colour = 0;
        if !self.phase_ink.is_empty() && layer.tilemap_base==0x5000
            && layer.chr_base==0x3000 && !layer.tile_16x16 {
            // The victory subtitle sits one tile above the next scrolling copy.
            let subtitle = ty%8==7 && self.phase_ink.len()==96*56;
            let x = tx.wrapping_sub(if (ty&8==0)^subtitle {2} else {18});
            if x<12 && (ty%8<6 || subtitle) {
                entry=self.vram[map_addr-tx];
                let row=if subtitle {48} else {ty%8*8};
                phase_colour=self.phase_ink[(row+sy%8)*96+x*8+sx%8];
            }
        }

        let mut tile_num = (entry & 0x03FF) as usize;
        let pal = ((entry >> 10) & 7) as u8;
        let mut prio = (entry & 0x2000) != 0;
        let flip_x = (entry & 0x4000) != 0;
        let flip_y = (entry & 0x8000) != 0;

        let mut px = sx % tile_size;
        let mut py = sy % tile_size;
        if flip_x {
            px = tile_size - 1 - px;
        }
        if flip_y {
            py = tile_size - 1 - py;
        }
        if layer.tile_16x16 {
            if px >= 8 {
                tile_num = (tile_num + 1) & 0x3FF;
                px -= 8;
            }
            if py >= 8 {
                tile_num = (tile_num + 16) & 0x3FF;
                py -= 8;
            }
        }

        let words_per_tile = (bpp as usize) * 4;
        let tile_addr = layer.chr_base as usize + tile_num * words_per_tile;
        let bit = 7 - px;

        let w0 = self.vram[(tile_addr + py) & 0x7FFF];
        let mut ci = (((w0 >> bit) & 1) | (((w0 >> (8 + bit)) & 1) << 1)) as u8;
        if bpp >= 4 {
            let w1 = self.vram[(tile_addr + 8 + py) & 0x7FFF];
            ci |= ((((w1 >> bit) & 1) << 2) | (((w1 >> (8 + bit)) & 1) << 3)) as u8;
        }
        if bpp >= 8 {
            let w2 = self.vram[(tile_addr + 16 + py) & 0x7FFF];
            let w3 = self.vram[(tile_addr + 24 + py) & 0x7FFF];
            ci |= ((((w2 >> bit) & 1) << 4)
                | (((w2 >> (8 + bit)) & 1) << 5)
                | (((w3 >> bit) & 1) << 6)
                | (((w3 >> (8 + bit)) & 1) << 7)) as u8;
        }

        if phase_colour!=0 {ci=phase_colour;}
        if !self.labels.is_empty() {
            let index = match map_addr {
                0x4461..=0x449e if bg_idx==2 => 0x1b00 + (map_addr-0x4461),
                0x4800..=0x62ff => map_addr-0x4800,
                _ => usize::MAX,
            };
            if let Some(Some((source,rows))) = self.labels.get(index) {
                if entry == *source && !layer.tile_16x16 {
                    let row = rows[py];
                    let squad=matches!(entry>>8,0x20|0x24|0x28|0)
                        || (entry >> 8 == 0x21 && self.save_maps() && (0x5000..0x5800).contains(&map_addr));
                    if squad {prio=true;}
                    let damage = (entry==0x380b && self.vram[map_addr+1]==0x381b)
                        || (entry==0x381b && self.vram[map_addr-1]==0x380b);
                    ci = if row & (0x80 >> px) != 0 { if matches!(entry,0x394c..=0x3965|0x38cc..=0x38ce) {5} else {1} }
                         else if damage {
                             let nearby=rows[py.saturating_sub(1)..=(py+1).min(7)]
                                 .iter().any(|&v|(v | v<<1 | v>>1)&(0x80>>px)!=0);
                             if nearby {6} else {0}
                         }
                         else if py>0 && px>0 && rows[py-1] & (0x80 >> (px-1)) != 0 {
                             if index>=0x1ac2 {2} else {3}
                         }
                         else if !squad && bpp==4 {4} else {0};
                }
            }
        }
        if ci == 0 {
            return (0, prio);
        }

        let mode = self.bgmode & 7;
        let cgram_idx = match bpp {
            2 => {
                let base = if mode == 0 { (bg_idx as u8) * 32 } else { 0 };
                base + pal * 4 + ci
            }
            4 => pal * 16 + ci,
            _ => ci,
        };
        (cgram_idx, prio)
    }

    fn sample_mode7_pixel(&self, x: usize, y: usize) -> u8 {
        let sx = if (self.m7sel & 1) != 0 { 255 - x as i32 } else { x as i32 };
        let sy = if (self.m7sel & 2) != 0 { 255 - y as i32 } else { y as i32 };
        let clip = |v: i32| -> i32 {
            if (v & 0x2000) != 0 { v | !0x3FF } else { v & 0x3FF }
        };
        let org_x = clip(self.m7hofs as i32 - self.m7x as i32);
        let org_y = clip(self.m7vofs as i32 - self.m7y as i32);

        let vx = (((self.m7a as i32 * org_x) & !63)
            + ((self.m7b as i32 * org_y) & !63)
            + ((self.m7b as i32 * sy) & !63)
            + (self.m7a as i32 * sx)
            + ((self.m7x as i32) << 8))
            >> 8;
        let vy = (((self.m7c as i32 * org_x) & !63)
            + ((self.m7d as i32 * org_y) & !63)
            + ((self.m7d as i32 * sy) & !63)
            + (self.m7c as i32 * sx)
            + ((self.m7y as i32) << 8))
            >> 8;

        let out_of_bounds = (vx & !0x3FF) != 0 || (vy & !0x3FF) != 0;
        let (mx, my) = if out_of_bounds {
            match (self.m7sel >> 6) & 3 {
                2 => return 0,
                3 => (vx & 7, vy & 7),
                _ => (vx & 0x3FF, vy & 0x3FF),
            }
        } else {
            (vx & 0x3FF, vy & 0x3FF)
        };

        let tile = if out_of_bounds && ((self.m7sel >> 6) & 3) == 3 {
            0usize
        } else {
            let map_idx = ((my as usize >> 3) * 128 + (mx as usize >> 3)) & 0x3FFF;
            (self.vram[map_idx] & 0xFF) as usize
        };
        let pixel_idx = (tile * 64 + ((my as usize & 7) * 8) + (mx as usize & 7)) & 0x3FFF;
        ((self.vram[pixel_idx] >> 8) & 0xFF) as u8
    }

    /// Identify the original title assembly independently of the language
    /// or selected menu row. OAM entries 1 through 27 form the old wordmark.
    pub fn title_logo_visible(&self) -> bool {
        self.host_title_logo && self.bgmode & 7 == 7 && self.obsel == 0x63
            && self.tm & 0x10 != 0 && self.inidisp & 0x80 == 0
            && self.oam[4..8] == [36, 81, 0, 51]
            && self.oam[36..40] == [36, 97, 32, 51]
            && self.oam[108..112] == [228, 111, 108, 51]
    }

    fn render_sprites_line(&self, y: usize, out: &mut [(u8, u8, bool); SCREEN_WIDTH]) {
        const SIZES: [[(usize, usize); 2]; 8] = [
            [(8, 8), (16, 16)],
            [(8, 8), (32, 32)],
            [(8, 8), (64, 64)],
            [(16, 16), (32, 32)],
            [(16, 16), (64, 64)],
            [(32, 32), (64, 64)],
            [(16, 32), (32, 64)],
            [(16, 32), (32, 32)],
        ];
        let size_mode = ((self.obsel >> 5) & 7) as usize;
        let name_base = ((self.obsel & 7) as usize) << 13;
        let name_gap = ((((self.obsel >> 3) & 3) as usize) + 1) << 12;

        let host_logo = self.title_logo_visible();
        let mut drawn_sprites = 0usize;
        // Iterate from OAM 0..127; lower index has higher priority
        for i in 0..128usize {
            if host_logo && ((1..=27).contains(&i) || ((84..=89).contains(&i) && self.oam[i*4+1]==208 && self.oam[i*4+3]==57)) { continue; }
            let base = i * 4;
            let hi_byte = self.oam[512 + (i >> 2)];
            let hi_bits = (hi_byte >> ((i & 3) * 2)) & 3;
            let x_raw = (self.oam[base] as i32) | (((hi_bits & 1) as i32) << 8);
            let sx = if x_raw >= 256 { x_raw - 512 } else { x_raw };
            let sy = self.oam[base + 1] as usize;
            let tile0 = self.oam[base + 2] as usize;
            let attr = self.oam[base + 3];
            let large = ((hi_bits >> 1) & 1) as usize;
            let (w, h) = SIZES[size_mode][large];

            let dy = y.wrapping_sub(sy) & 0xFF;
            if dy >= h {
                continue;
            }
            if sx <= -(w as i32) || sx >= SCREEN_WIDTH as i32 {
                continue;
            }
            drawn_sprites += 1;
            if drawn_sprites > 32 {
                break;
            }

            let flip_x = (attr & 0x40) != 0;
            let flip_y = (attr & 0x80) != 0;
            let prio = (attr >> 4) & 3;
            let pal = (attr >> 1) & 7;
            let name_table = (attr & 1) as usize;

            let py_total = if flip_y { h - 1 - dy } else { dy };
            let ty_off = py_total >> 3;
            let py = py_total & 7;

            for dx in 0..w {
                let px_screen = sx + dx as i32;
                if px_screen < 0 || px_screen >= SCREEN_WIDTH as i32 {
                    continue;
                }
                let ux = px_screen as usize;
                if out[ux].0 != 0 {
                    continue;
                }
                let px_total = if flip_x { w - 1 - dx } else { dx };
                let tx_off = px_total >> 3;
                let px = px_total & 7;

                let tx = ((tile0 & 0x0F) + tx_off) & 0x0F;
                let ty = (((tile0 >> 4) & 0x0F) + ty_off) & 0x0F;
                let tile_idx = (ty << 4) | tx;
                let tile_addr =
                    name_base + if name_table != 0 { name_gap } else { 0 } + tile_idx * 16;
                let bit = 7 - px;
                let w0 = self.vram[(tile_addr + py) & 0x7FFF];
                let w1 = self.vram[(tile_addr + 8 + py) & 0x7FFF];
                let ci = (((w0 >> bit) & 1)
                    | (((w0 >> (8 + bit)) & 1) << 1)
                    | (((w1 >> bit) & 1) << 2)
                    | (((w1 >> (8 + bit)) & 1) << 3)) as u8;
                if ci != 0 {
                    let cgram_idx = 128 + pal * 16 + ci;
                    out[ux] = (cgram_idx, prio, pal >= 4);
                }
            }
        }
    }

    pub fn render_scanline(&mut self, y: usize) {
        if y >= SCREEN_HEIGHT {
            return;
        }
        let row_off = y * SCREEN_WIDTH;
        if (self.inidisp & 0x80) != 0 {
            for x in 0..SCREEN_WIDTH {
                self.framebuffer[row_off + x] = 0;
            }
            return;
        }

        let brightness = (self.inidisp & 0x0F) as u32;
        let mode = self.bgmode & 7;
        let bg3_hi = (self.bgmode & 0x08) != 0;

        // Precompute sprites for this scanline
        let mut obj_line = [(0u8, 0u8, false); SCREEN_WIDTH];
        if ((self.tm | self.ts) & 0x10) != 0 {
            self.render_sprites_line(y, &mut obj_line);
        }

        // Precompute BG pixels for active layers (cgram_idx, high_prio)
        let bpps: [u8; 4] = match mode {
            0 => [2, 2, 2, 2],
            1 => [4, 4, 2, 0],
            2 => [4, 4, 0, 0],
            3 => [8, 4, 0, 0],
            4 => [8, 2, 0, 0],
            5 => [4, 2, 0, 0],
            6 => [4, 0, 0, 0],
            7 => [8, 0, 0, 0],
            _ => [0, 0, 0, 0],
        };

        let mut bg_line = [[(0u8, false); SCREEN_WIDTH]; 4];
        for l in 0..4 {
            if bpps[l] == 0 || ((self.tm | self.ts) & (1 << l)) == 0 {
                continue;
            }
            if mode == 7 && l == 0 {
                for x in 0..SCREEN_WIDTH {
                    bg_line[0][x] = (self.sample_mode7_pixel(x, y), false);
                }
            } else {
                for x in 0..SCREEN_WIDTH {
                    bg_line[l][x] = self.sample_bg_pixel(l, x, y, bpps[l]);
                }
            }
        }

        let backdrop = self.cgram[0];
        let fixed_color =
            (self.fixed_r as u16) | ((self.fixed_g as u16) << 5) | ((self.fixed_b as u16) << 10);

        for x in 0..SCREEN_WIDTH {
            let main_px = self.pick_screen_pixel(
                x,
                mode,
                bg3_hi,
                self.tm,
                self.tmw,
                &bg_line,
                &obj_line,
                backdrop,
            );
            let sub_px = if (self.cgwsel & 0x02) != 0 {
                self.pick_screen_pixel(
                    x,
                    mode,
                    bg3_hi,
                    self.ts,
                    self.tsw,
                    &bg_line,
                    &obj_line,
                    fixed_color,
                )
            } else {
                Pixel {
                    color: fixed_color,
                    layer: 5,
                    math_eligible: false,
                }
            };

            let color_win = self.window_masked(5, x as u8);
            let clip_black = match (self.cgwsel >> 6) & 3 {
                0 => false,
                1 => !color_win,
                2 => color_win,
                _ => true,
            };
            let math_prevent = match (self.cgwsel >> 4) & 3 {
                0 => false,
                1 => !color_win,
                2 => color_win,
                _ => true,
            };

            let main_c = if clip_black { 0 } else { main_px.color };
            let do_math = !math_prevent
                && main_px.math_eligible
                && (self.cgadsub & (1 << main_px.layer)) != 0;

            let final_c = if do_math {
                let r1 = (main_c & 0x1F) as i32;
                let g1 = ((main_c >> 5) & 0x1F) as i32;
                let b1 = ((main_c >> 10) & 0x1F) as i32;
                let r2 = (sub_px.color & 0x1F) as i32;
                let g2 = ((sub_px.color >> 5) & 0x1F) as i32;
                let b2 = ((sub_px.color >> 10) & 0x1F) as i32;
                let sub = (self.cgadsub & 0x80) != 0;
                let half = (self.cgadsub & 0x40) != 0 && !clip_black && ((self.cgwsel & 0x02) == 0 || sub_px.layer != 5);
                let combine = |a: i32, b: i32| -> u16 {
                    let mut v = if sub { a - b } else { a + b };
                    if half {
                        v >>= 1;
                    }
                    v.clamp(0, 31) as u16
                };
                combine(r1, r2) | (combine(g1, g2) << 5) | (combine(b1, b2) << 10)
            } else {
                main_c
            };

            self.framebuffer[row_off + x] = bgr555_to_rgb888(final_c, brightness);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn pick_screen_pixel(
        &self,
        x: usize,
        mode: u8,
        bg3_hi: bool,
        enable_mask: u8,
        win_mask: u8,
        bg_line: &[[(u8, bool); SCREEN_WIDTH]; 4],
        obj_line: &[(u8, u8, bool); SCREEN_WIDTH],
        backdrop: u16,
    ) -> Pixel {
        let layer_ok = |l: usize| -> bool {
            if (enable_mask & (1 << l)) == 0 {
                return false;
            }
            if (win_mask & (1 << l)) != 0 && self.window_masked(l, x as u8) {
                return false;
            }
            true
        };

        let obj_ok = layer_ok(4);
        let (obj_c, obj_p, obj_math) = if obj_ok { obj_line[x] } else { (0, 0, false) };

        let check_obj = |prio: u8| -> Option<Pixel> {
            if obj_c != 0 && obj_p == prio {
                Some(Pixel {
                    color: self.cgram[obj_c as usize],
                    layer: 4,
                    math_eligible: obj_math,
                })
            } else {
                None
            }
        };

        let check_bg = |l: usize, hi: bool| -> Option<Pixel> {
            if !layer_ok(l) {
                return None;
            }
            let (ci, p) = bg_line[l][x];
            if ci != 0 && (mode == 7 || p == hi) {
                Some(Pixel {
                    color: self.cgram[ci as usize],
                    layer: l as u8,
                    math_eligible: true,
                })
            } else {
                None
            }
        };

        // In mode 2 each OBJ priority sits above one BG priority.
        // The low-priority arena must stay behind priority-1 combatants.
        if mode == 2 {
            for (priority,bg,high) in [(3,0,true),(2,1,true),(1,0,false),(0,1,false)] {
                if let Some(p)=check_obj(priority) {return p;}
                if let Some(p)=check_bg(bg,high) {return p;}
            }
            return Pixel {color:backdrop,layer:5,math_eligible:true};
        }
        if mode == 1 && bg3_hi {
            if let Some(p) = check_bg(2, true) { return p; }
        }
        if let Some(p) = check_obj(3) { return p; }
        if let Some(p) = check_bg(0, true) { return p; }
        if let Some(p) = check_bg(1, true) { return p; }
        if let Some(p) = check_obj(2) { return p; }
        if let Some(p) = check_bg(0, false) { return p; }
        if let Some(p) = check_bg(1, false) { return p; }
        if let Some(p) = check_obj(1) { return p; }
        if !(mode == 1 && bg3_hi) {
            if let Some(p) = check_bg(2, true) { return p; }
        }
        if let Some(p) = check_bg(3, true) { return p; }
        if let Some(p) = check_obj(0) { return p; }
        if let Some(p) = check_bg(2, false) { return p; }
        if let Some(p) = check_bg(3, false) { return p; }

        Pixel {
            color: backdrop,
            layer: 5,
            math_eligible: true,
        }
    }
}

#[inline]
pub fn bgr555_to_rgb888(c: u16, brightness: u32) -> u32 {
    let r5 = (c & 0x1F) as u32;
    let g5 = ((c >> 5) & 0x1F) as u32;
    let b5 = ((c >> 10) & 0x1F) as u32;
    let scale = |v5: u32| -> u32 {
        let v8 = (v5 << 3) | (v5 >> 2);
        (v8 * brightness) / 15
    };
    (scale(r5) << 16) | (scale(g5) << 8) | scale(b5)
}


#[test]
fn arena_combatants_are_in_front_of_low_priority_backdrop() {
    let mut ppu=Ppu::new();
    ppu.cgram[1]=0x001f;
    ppu.cgram[129]=0x03e0;
    let mut layers=[[(0,false);SCREEN_WIDTH];4];
    let mut sprites=[(0,0,false);SCREEN_WIDTH];
    sprites[0]=(129,1,false);
    layers[0][0]=(1,false);
    layers[1][0]=(1,false);
    assert_eq!(ppu.pick_screen_pixel(0,2,false,0x13,0,&layers,&sprites,0).layer,4);
    layers[1][0]=(1,true);
    assert_eq!(ppu.pick_screen_pixel(0,2,false,0x13,0,&layers,&sprites,0).layer,1);
    sprites[0].1=2;
    assert_eq!(ppu.pick_screen_pixel(0,2,false,0x13,0,&layers,&sprites,0).layer,4);
    layers[0][0]=(1,true);
    assert_eq!(ppu.pick_screen_pixel(0,2,false,0x13,0,&layers,&sprites,0).layer,0);
}
