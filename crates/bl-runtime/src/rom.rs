use sha2::{Digest, Sha256};
use std::fmt;
use std::fs;
use std::path::Path;

/// Verified metadata from bahamut_lagoon.sfc
pub const EXPECTED_SHA256: &str =
    "5112d4d9ee7c69f879c81c0d2050e4eccb95bb490dca40898e0b000854241da4";
pub const EXPECTED_SIZE: usize = 0x40_0000; // 4 MiB unheadered
pub const EXPECTED_TITLE: &str = "Bahamut Lagoon";
pub const EXPECTED_MAP_MODE: u8 = 0x31; // HiROM FastROM
pub const HIROM_HEADER_OFFSET: usize = 0xFFC0;

#[derive(Debug, Clone)]
pub struct RomMetadata {
    pub title: String,
    pub map_mode: u8,
    pub rom_type: u8,
    pub rom_size_code: u8,
    pub sram_size_code: u8,
    pub country: u8,
    pub maker_code: String,
    pub game_code: String,
    pub checksum: u16,
    pub complement: u16,
    pub sha256: String,
    pub byte_len: usize,
    pub stripped_smc_header: bool,
    pub native_cop: u16,
    pub native_brk: u16,
    pub native_abort: u16,
    pub native_nmi: u16,
    pub native_irq: u16,
    pub emul_cop: u16,
    pub emul_abort: u16,
    pub emul_nmi: u16,
    pub emul_reset: u16,
    pub emul_irq: u16,
}

#[derive(Debug)]
pub enum RomError {
    Io(std::io::Error),
    TooSmall(usize),
    NotHiRom(u8),
}

impl fmt::Display for RomError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "I/O error reading ROM: {e}"),
            Self::TooSmall(n) => write!(f, "ROM is too small for HiROM ({n} bytes)"),
            Self::NotHiRom(mode) => write!(f, "Expected HiROM mapping mode, found 0x{mode:02X}"),
        }
    }
}

impl std::error::Error for RomError {}

impl From<std::io::Error> for RomError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

#[derive(Clone)]
pub struct RomImage {
    pub data: Vec<u8>,
    pub meta: RomMetadata,
}

impl RomImage {
    pub fn from_file(path: impl AsRef<Path>) -> Result<Self, RomError> {
        let raw = fs::read(path)?;
        Self::from_bytes(raw)
    }

    pub fn from_bytes(raw: Vec<u8>) -> Result<Self, RomError> {
        let (data, stripped_smc_header) = if raw.len() % 1024 == 512 && raw.len() > 512 {
            (raw[512..].to_vec(), true)
        } else {
            (raw, false)
        };

        if data.len() < HIROM_HEADER_OFFSET + 0x40 {
            return Err(RomError::TooSmall(data.len()));
        }

        let hdr = &data[HIROM_HEADER_OFFSET..HIROM_HEADER_OFFSET + 0x40];
        let map_mode = hdr[0x15];
        if (map_mode & 0x01) == 0 {
            return Err(RomError::NotHiRom(map_mode));
        }

        let title = String::from_utf8_lossy(&hdr[0..21]).trim().to_string();
        let ext = &data[HIROM_HEADER_OFFSET - 0x10..HIROM_HEADER_OFFSET];
        let maker_code = String::from_utf8_lossy(&ext[0..2]).to_string();
        let game_code = String::from_utf8_lossy(&ext[2..6]).to_string();

        let rd16 = |off: usize| u16::from_le_bytes([hdr[off], hdr[off + 1]]);
        let complement = rd16(0x1C);
        let checksum = rd16(0x1E);

        let mut hasher = Sha256::new();
        hasher.update(&data);
        let digest = hasher.finalize();
        let mut sha256 = String::with_capacity(64);
        for b in digest {
            use std::fmt::Write;
            let _ = write!(&mut sha256, "{b:02x}");
        }

        let meta = RomMetadata {
            title,
            map_mode,
            rom_type: hdr[0x16],
            rom_size_code: hdr[0x17],
            sram_size_code: hdr[0x18],
            country: hdr[0x19],
            maker_code,
            game_code,
            checksum,
            complement,
            sha256,
            byte_len: data.len(),
            stripped_smc_header,
            native_cop: rd16(0x24),
            native_brk: rd16(0x26),
            native_abort: rd16(0x28),
            native_nmi: rd16(0x2A),
            native_irq: rd16(0x2E),
            emul_cop: rd16(0x34),
            emul_abort: rd16(0x38),
            emul_nmi: rd16(0x3A),
            emul_reset: rd16(0x3C),
            emul_irq: rd16(0x3E),
        };

        Ok(Self { data, meta })
    }

    pub fn is_verified_build(&self) -> bool {
        self.meta.sha256 == EXPECTED_SHA256 && self.meta.byte_len == EXPECTED_SIZE
    }

    pub fn sram_size_bytes(&self) -> usize {
        if self.meta.sram_size_code == 0 {
            0
        } else {
            1024usize << (self.meta.sram_size_code.min(8) as usize)
        }
    }

    /// Map a HiROM (bank, addr) to a file offset and read one byte.
    #[inline]
    pub fn read_hirom(&self, bank: u8, addr: u16) -> u8 {
        let off = self.hirom_offset(bank, addr);
        self.data[off]
    }

    #[inline]
    pub fn hirom_offset(&self, bank: u8, addr: u16) -> usize {
        let raw = (((bank & 0x3F) as usize) << 16) | (addr as usize);
        if self.data.is_empty() {
            0
        } else if self.data.len().is_power_of_two() {
            raw & (self.data.len() - 1)
        } else {
            raw % self.data.len()
        }
    }
}
