use crate::bus::DmaChannel;
use crate::system::SnesSystem;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

const MAGIC: &[u8; 8] = b"BLRWE_SS";
const VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
struct StateHeader {
    version: u32,
    rom_sha256: String,
    frame_count: u64,
    timestamp_unix: u64,
    cpu_a: u16,
    cpu_x: u16,
    cpu_y: u16,
    cpu_s: u16,
    cpu_d: u16,
    cpu_dbr: u8,
    cpu_pbr: u8,
    cpu_pc: u16,
    cpu_p: u8,
    cpu_e: bool,
    cpu_waiting: bool,
    cpu_stopped: bool,
    cpu_cycles: u64,
    bus_wmadd: u32,
    bus_nmitimen: u8,
    bus_wrio: u8,
    bus_wrmpya: u8,
    bus_wrmpyb: u8,
    bus_wrdiv: u16,
    bus_wrdivb: u8,
    bus_rddiv: u16,
    bus_rdmpy: u16,
    bus_htime: u16,
    bus_vtime: u16,
    bus_hdmaen: u8,
    bus_memsel: u8,
    bus_rdnmi: u8,
    bus_timeup: u8,
    bus_hvbjoy: u8,
    bus_nmi_pending: bool,
    bus_irq_pending: bool,
    dma: Vec<DmaSnapshot>,
    ppu_inidisp: u8,
    ppu_obsel: u8,
    ppu_bgmode: u8,
    ppu_mosaic: u8,
    ppu_tm: u8,
    ppu_ts: u8,
    #[serde(default)]
    video_registers: Option<serde_json::Value>,
    spc_a: u8,
    spc_x: u8,
    spc_y: u8,
    spc_sp: u8,
    spc_pc: u16,
    spc_psw: u8,
    spc_cpu_to_apu: [u8; 4],
    spc_apu_to_cpu: [u8; 4],
    spc_ipl_enabled: bool,
    spc_dsp_addr: u8,
    spc_dsp_regs: Vec<u8>,
}

#[derive(Serialize, Deserialize)]
struct DmaSnapshot {
    dmap: u8,
    bbad: u8,
    a1t: u16,
    a1b: u8,
    das: u16,
    dasb: u8,
    a2a: u16,
    ntlr: u8,
    unused_b: u8,
    hdma_active: bool,
    hdma_do_transfer: bool,
}

#[derive(Debug, Clone)]
pub struct SlotInfo {
    pub exists: bool,
    pub frame_count: u64,
    pub timestamp_unix: u64,
}

pub fn inspect_slot(path: &Path) -> SlotInfo {
    let Ok(bytes) = fs::read(path) else {
        return SlotInfo { exists: false, frame_count: 0, timestamp_unix: 0 };
    };
    if bytes.len() < 12 || &bytes[0..8] != MAGIC {
        return SlotInfo { exists: false, frame_count: 0, timestamp_unix: 0 };
    }
    let hlen = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize;
    if bytes.len() < 12 + hlen {
        return SlotInfo { exists: false, frame_count: 0, timestamp_unix: 0 };
    }
    if let Ok(hdr) = serde_json::from_slice::<StateHeader>(&bytes[12..12 + hlen]) {
        SlotInfo {
            exists: true,
            frame_count: hdr.frame_count,
            timestamp_unix: hdr.timestamp_unix,
        }
    } else {
        SlotInfo { exists: false, frame_count: 0, timestamp_unix: 0 }
    }
}

pub fn save_state(sys: &SnesSystem, path: &Path) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let hdr = StateHeader {
        version: VERSION,
        rom_sha256: sys.bus.rom.meta.sha256.clone(),
        frame_count: sys.frame_count,
        timestamp_unix: ts,
        cpu_a: sys.cpu.a,
        cpu_x: sys.cpu.x,
        cpu_y: sys.cpu.y,
        cpu_s: sys.cpu.s,
        cpu_d: sys.cpu.d,
        cpu_dbr: sys.cpu.dbr,
        cpu_pbr: sys.cpu.pbr,
        cpu_pc: sys.cpu.pc,
        cpu_p: sys.cpu.p,
        cpu_e: sys.cpu.e,
        cpu_waiting: sys.cpu.waiting,
        cpu_stopped: sys.cpu.stopped,
        cpu_cycles: sys.cpu.cycles,
        bus_wmadd: sys.bus.wmadd,
        bus_nmitimen: sys.bus.nmitimen,
        bus_wrio: sys.bus.wrio,
        bus_wrmpya: sys.bus.wrmpya,
        bus_wrmpyb: sys.bus.wrmpyb,
        bus_wrdiv: sys.bus.wrdiv,
        bus_wrdivb: sys.bus.wrdivb,
        bus_rddiv: sys.bus.rddiv,
        bus_rdmpy: sys.bus.rdmpy,
        bus_htime: sys.bus.htime,
        bus_vtime: sys.bus.vtime,
        bus_hdmaen: sys.bus.hdmaen,
        bus_memsel: sys.bus.memsel,
        bus_rdnmi: sys.bus.rdnmi,
        bus_timeup: sys.bus.timeup,
        bus_hvbjoy: sys.bus.hvbjoy,
        bus_nmi_pending: sys.bus.nmi_pending,
        bus_irq_pending: sys.bus.irq_pending,
        dma: sys
            .bus
            .dma
            .iter()
            .map(|c| DmaSnapshot {
                dmap: c.dmap,
                bbad: c.bbad,
                a1t: c.a1t,
                a1b: c.a1b,
                das: c.das,
                dasb: c.dasb,
                a2a: c.a2a,
                ntlr: c.ntlr,
                unused_b: c.unused_b,
                hdma_active: c.hdma_active,
                hdma_do_transfer: c.hdma_do_transfer,
            })
            .collect(),
        ppu_inidisp: sys.bus.ppu.inidisp,
        ppu_obsel: sys.bus.ppu.obsel,
        ppu_bgmode: sys.bus.ppu.bgmode,
        ppu_mosaic: sys.bus.ppu.mosaic,
        ppu_tm: sys.bus.ppu.tm,
        ppu_ts: sys.bus.ppu.ts,
        video_registers: Some(serde_json::to_value(&sys.bus.ppu).map_err(|e| e.to_string())?),
        spc_a: sys.bus.apu.a,
        spc_x: sys.bus.apu.x,
        spc_y: sys.bus.apu.y,
        spc_sp: sys.bus.apu.sp,
        spc_pc: sys.bus.apu.pc,
        spc_psw: sys.bus.apu.psw,
        spc_cpu_to_apu: sys.bus.apu.cpu_to_apu,
        spc_apu_to_cpu: sys.bus.apu.apu_to_cpu,
        spc_ipl_enabled: sys.bus.apu.ipl_enabled,
        spc_dsp_addr: sys.bus.apu.dsp_addr,
        spc_dsp_regs: sys.bus.apu.dsp.regs.to_vec(),
    };

    let hdr_bytes = serde_json::to_vec(&hdr).map_err(|e| e.to_string())?;
    let mut blob = Vec::with_capacity(12 + hdr_bytes.len() + 0x20000 + 0x10000 + 0x10000 + 512 + 544 + sys.bus.sram.len());
    blob.extend_from_slice(MAGIC);
    blob.extend_from_slice(&(hdr_bytes.len() as u32).to_le_bytes());
    blob.extend_from_slice(&hdr_bytes);
    // Raw memory regions: WRAM (128KB), VRAM (64KB), CGRAM (512B), OAM (544B), ARAM (64KB), SRAM len + SRAM
    blob.extend_from_slice(&sys.bus.wram[..]);
    for &w in sys.bus.ppu.vram.iter() {
        blob.extend_from_slice(&w.to_le_bytes());
    }
    for &c in sys.bus.ppu.cgram.iter() {
        blob.extend_from_slice(&c.to_le_bytes());
    }
    blob.extend_from_slice(&sys.bus.ppu.oam[..]);
    blob.extend_from_slice(&sys.bus.apu.aram[..]);
    blob.extend_from_slice(&(sys.bus.sram.len() as u32).to_le_bytes());
    blob.extend_from_slice(&sys.bus.sram);

    fs::write(path, blob).map_err(|e| e.to_string())
}

pub fn load_state(sys: &mut SnesSystem, path: &Path) -> Result<u64, String> {
    let bytes = fs::read(path).map_err(|e| e.to_string())?;
    if bytes.len() < 12 || &bytes[0..8] != MAGIC {
        return Err("Invalid savestate file".into());
    }
    let hlen = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize;
    if bytes.len() < 12 + hlen {
        return Err("Truncated savestate header".into());
    }
    let hdr: StateHeader = serde_json::from_slice(&bytes[12..12 + hlen]).map_err(|e| e.to_string())?;
    if hdr.version != VERSION {
        return Err(format!("Unsupported savestate version {}", hdr.version));
    }

    let mut off = 12 + hlen;
    let need = 0x20000 + 0x10000 + 512 + 544 + 0x10000 + 4;
    if bytes.len() < off + need {
        return Err("Truncated savestate memory payload".into());
    }

    if hdr.rom_sha256 != sys.bus.rom.meta.sha256 {
        return Err("Savestate belongs to a different ROM".into());
    }
    let size_offset = off + need - 4;
    let size = u32::from_le_bytes(bytes[size_offset..size_offset+4].try_into().unwrap()) as usize;
    if size > bytes.len() - off - need {
        return Err("Truncated savestate SRAM".into());
    }
    if let Some(registers) = hdr.video_registers {
        let mut restored: crate::ppu::Ppu =
            serde_json::from_value(registers).map_err(|e| e.to_string())?;
        restored.host_title_logo = sys.bus.ppu.host_title_logo;
        sys.bus.ppu = restored;
    } else if sys.bus.rom.is_verified_build() && hdr.ppu_bgmode == 9 &&
              hdr.ppu_obsel == 3 && matches!((hdr.ppu_tm,hdr.ppu_ts), (6,17)|(4,19)) {
        // Old prologue slots lack tilemap pointers. Restore field layout
        // before the next frame updates scrolling and window registers.
        let ppu = &mut sys.bus.ppu;
        for (addr,value) in [(0x2105,9),(0x2107,0x51),(0x2108,0x59),
                             (0x2109,0x4c),(0x210b,0),(0x210c,0x33),(0x2115,0x80),
                             (0x2130,2),(0x2131,0x24)] {
            ppu.write_reg(addr,value);
        }
    }
    sys.frame_count = hdr.frame_count;
    sys.cpu.a = hdr.cpu_a;
    sys.cpu.x = hdr.cpu_x;
    sys.cpu.y = hdr.cpu_y;
    sys.cpu.s = hdr.cpu_s;
    sys.cpu.d = hdr.cpu_d;
    sys.cpu.dbr = hdr.cpu_dbr;
    sys.cpu.pbr = hdr.cpu_pbr;
    sys.cpu.pc = hdr.cpu_pc;
    sys.cpu.p = hdr.cpu_p;
    sys.cpu.e = hdr.cpu_e;
    sys.cpu.waiting = hdr.cpu_waiting;
    sys.cpu.stopped = hdr.cpu_stopped;
    sys.cpu.cycles = hdr.cpu_cycles;

    sys.bus.wmadd = hdr.bus_wmadd;
    sys.bus.nmitimen = hdr.bus_nmitimen;
    sys.bus.wrio = hdr.bus_wrio;
    sys.bus.wrmpya = hdr.bus_wrmpya;
    sys.bus.wrmpyb = hdr.bus_wrmpyb;
    sys.bus.wrdiv = hdr.bus_wrdiv;
    sys.bus.wrdivb = hdr.bus_wrdivb;
    sys.bus.rddiv = hdr.bus_rddiv;
    sys.bus.rdmpy = hdr.bus_rdmpy;
    sys.bus.htime = hdr.bus_htime;
    sys.bus.vtime = hdr.bus_vtime;
    sys.bus.hdmaen = hdr.bus_hdmaen;
    sys.bus.memsel = hdr.bus_memsel;
    sys.bus.rdnmi = hdr.bus_rdnmi;
    sys.bus.timeup = hdr.bus_timeup;
    sys.bus.hvbjoy = hdr.bus_hvbjoy;
    sys.bus.nmi_pending = hdr.bus_nmi_pending;
    sys.bus.irq_pending = hdr.bus_irq_pending;

    for (i, snap) in hdr.dma.into_iter().take(8).enumerate() {
        sys.bus.dma[i] = DmaChannel {
            dmap: snap.dmap,
            bbad: snap.bbad,
            a1t: snap.a1t,
            a1b: snap.a1b,
            das: snap.das,
            dasb: snap.dasb,
            a2a: snap.a2a,
            ntlr: snap.ntlr,
            unused_b: snap.unused_b,
            hdma_active: snap.hdma_active,
            hdma_do_transfer: snap.hdma_do_transfer,
        };
    }

    sys.bus.ppu.inidisp = hdr.ppu_inidisp;
    sys.bus.ppu.obsel = hdr.ppu_obsel;
    sys.bus.ppu.bgmode = hdr.ppu_bgmode;
    sys.bus.ppu.mosaic = hdr.ppu_mosaic;
    sys.bus.ppu.tm = hdr.ppu_tm;
    sys.bus.ppu.ts = hdr.ppu_ts;

    sys.bus.apu.a = hdr.spc_a;
    sys.bus.apu.x = hdr.spc_x;
    sys.bus.apu.y = hdr.spc_y;
    sys.bus.apu.sp = hdr.spc_sp;
    sys.bus.apu.pc = hdr.spc_pc;
    sys.bus.apu.psw = hdr.spc_psw;
    sys.bus.apu.cpu_to_apu = hdr.spc_cpu_to_apu;
    sys.bus.apu.apu_to_cpu = hdr.spc_apu_to_cpu;
    sys.bus.apu.ipl_enabled = hdr.spc_ipl_enabled;
    sys.bus.apu.dsp_addr = hdr.spc_dsp_addr;
    if hdr.spc_dsp_regs.len() == 128 {
        sys.bus.apu.dsp.regs.copy_from_slice(&hdr.spc_dsp_regs);
    }

    sys.bus.wram.copy_from_slice(&bytes[off..off + 0x20000]);
    off += 0x20000;
    for w in sys.bus.ppu.vram.iter_mut() {
        *w = u16::from_le_bytes([bytes[off], bytes[off + 1]]);
        off += 2;
    }
    for c in sys.bus.ppu.cgram.iter_mut() {
        *c = u16::from_le_bytes([bytes[off], bytes[off + 1]]);
        off += 2;
    }
    sys.bus.ppu.oam.copy_from_slice(&bytes[off..off + 544]);
    off += 544;
    sys.bus.apu.aram.copy_from_slice(&bytes[off..off + 0x10000]);
    off += 0x10000;
    let sram_len = u32::from_le_bytes([bytes[off], bytes[off + 1], bytes[off + 2], bytes[off + 3]]) as usize;
    off += 4;
    if bytes.len() >= off + sram_len {
        sys.bus.load_sram(&bytes[off..off + sram_len]);
    }

    Ok(hdr.frame_count)
}
