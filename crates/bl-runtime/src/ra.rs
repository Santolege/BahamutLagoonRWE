/// RetroAchievements SNES memory-condition (`MemAddr`) evaluator for Game ID 2257
/// (Bahamut Lagoon, https://retroachievements.org/game/2257).
///
/// SNES RA address mapping:
///   0x000000..0x01FFFF -> WRAM ($7E:0000..$7F:FFFF, 128 KiB)
///   0x020000..0x03FFFF -> SRAM (battery-backed RAM)
use md5::{Digest, Md5};

pub const BAHAMUT_LAGOON_RA_GAME_ID: u32 = 2257;

pub fn rom_md5_hex(rom_bytes: &[u8]) -> String {
    let mut hasher = Md5::new();
    hasher.update(rom_bytes);
    let d = hasher.finalize();
    let mut s = String::with_capacity(32);
    for b in d {
        use std::fmt::Write;
        let _ = write!(&mut s, "{b:02x}");
    }
    s
}

#[derive(Debug, Clone)]
pub struct RaAchievement {
    pub id: u32,
    pub title: String,
    pub description: String,
    pub points: u32,
    pub badge_name: String,
    pub mem_addr: String,
    pub unlocked: bool,
    pub groups: Vec<Vec<RaCondition>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValKind {
    Mem,
    Delta,
    Const,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemSize {
    Bit(u8),
    Low4,
    High4,
    U8,
    U16,
    U24,
    U32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CmpOp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CondFlag {
    Normal,
    ResetIf,
    PauseIf,
}

#[derive(Debug, Clone)]
pub struct RaOperand {
    pub kind: ValKind,
    pub size: MemSize,
    pub value: u32,
}

#[derive(Debug, Clone)]
pub struct RaCondition {
    pub flag: CondFlag,
    pub lhs: RaOperand,
    pub op: CmpOp,
    pub rhs: RaOperand,
    pub target_hits: u32,
    pub current_hits: u32,
}

impl RaAchievement {
    pub fn from_patch_entry(
        id: u32,
        title: String,
        description: String,
        points: u32,
        badge_name: String,
        mem_addr: String,
        unlocked: bool,
    ) -> Self {
        let groups = parse_mem_addr(&mem_addr);
        Self {
            id,
            title,
            description,
            points,
            badge_name,
            mem_addr,
            unlocked,
            groups,
        }
    }

    /// Evaluate achievement trigger against current and previous frame WRAM/SRAM.
    /// Returns `true` on the frame the achievement newly triggers.
    pub fn evaluate(
        &mut self,
        wram: &[u8; 0x20000],
        prev_wram: &[u8; 0x20000],
        sram: &[u8],
        prev_sram: &[u8],
    ) -> bool {
        if self.unlocked || self.groups.is_empty() {
            return false;
        }
        let mut core_ok = false;
        let mut any_alt_ok = self.groups.len() == 1;
        let mut reset_triggered = false;

        for (gi, group) in self.groups.iter_mut().enumerate() {
            let paused = group.iter().any(|c| {
                c.flag == CondFlag::PauseIf
                    && eval_cond(c, wram, prev_wram, sram, prev_sram)
            });
            if paused {
                continue;
            }
            let mut group_ok = true;
            for cond in group.iter_mut() {
                if cond.flag == CondFlag::PauseIf {
                    continue;
                }
                let passed = eval_cond(cond, wram, prev_wram, sram, prev_sram);
                if cond.flag == CondFlag::ResetIf {
                    if passed {
                        reset_triggered = true;
                    }
                    continue;
                }
                if cond.target_hits > 0 {
                    if passed && cond.current_hits < cond.target_hits {
                        cond.current_hits += 1;
                    }
                    if cond.current_hits < cond.target_hits {
                        group_ok = false;
                    }
                } else if !passed {
                    group_ok = false;
                }
            }
            if gi == 0 {
                core_ok = group_ok;
            } else if group_ok {
                any_alt_ok = true;
            }
        }

        if reset_triggered {
            for group in &mut self.groups {
                for cond in group.iter_mut() {
                    cond.current_hits = 0;
                }
            }
            return false;
        }

        if core_ok && any_alt_ok {
            self.unlocked = true;
            true
        } else {
            false
        }
    }
}

fn read_snes_mem(wram: &[u8; 0x20000], sram: &[u8], addr: u32, size: MemSize) -> u32 {
    let rd = |a: u32| -> u8 {
        if a < 0x20000 {
            wram[a as usize]
        } else if a >= 0x20000 && ((a - 0x20000) as usize) < sram.len() {
            sram[(a - 0x20000) as usize]
        } else {
            0
        }
    };
    match size {
        MemSize::Bit(b) => ((rd(addr) >> b) & 1) as u32,
        MemSize::Low4 => (rd(addr) & 0x0F) as u32,
        MemSize::High4 => ((rd(addr) >> 4) & 0x0F) as u32,
        MemSize::U8 => rd(addr) as u32,
        MemSize::U16 => (rd(addr) as u32) | ((rd(addr + 1) as u32) << 8),
        MemSize::U24 => {
            (rd(addr) as u32) | ((rd(addr + 1) as u32) << 8) | ((rd(addr + 2) as u32) << 16)
        }
        MemSize::U32 => {
            (rd(addr) as u32)
                | ((rd(addr + 1) as u32) << 8)
                | ((rd(addr + 2) as u32) << 16)
                | ((rd(addr + 3) as u32) << 24)
        }
    }
}

fn eval_operand(
    op: &RaOperand,
    wram: &[u8; 0x20000],
    prev_wram: &[u8; 0x20000],
    sram: &[u8],
    prev_sram: &[u8],
) -> u32 {
    match op.kind {
        ValKind::Const => op.value,
        ValKind::Mem => read_snes_mem(wram, sram, op.value, op.size),
        ValKind::Delta => read_snes_mem(prev_wram, prev_sram, op.value, op.size),
    }
}

fn eval_cond(
    c: &RaCondition,
    wram: &[u8; 0x20000],
    prev_wram: &[u8; 0x20000],
    sram: &[u8],
    prev_sram: &[u8],
) -> bool {
    let l = eval_operand(&c.lhs, wram, prev_wram, sram, prev_sram);
    let r = eval_operand(&c.rhs, wram, prev_wram, sram, prev_sram);
    match c.op {
        CmpOp::Eq => l == r,
        CmpOp::Ne => l != r,
        CmpOp::Lt => l < r,
        CmpOp::Le => l <= r,
        CmpOp::Gt => l > r,
        CmpOp::Ge => l >= r,
    }
}

pub fn parse_mem_addr(s: &str) -> Vec<Vec<RaCondition>> {
    let mut groups = Vec::new();
    for g_str in s.split('S') {
        let mut conds = Vec::new();
        for part in g_str.split('_') {
            if let Some(c) = parse_cond(part.trim()) {
                conds.push(c);
            }
        }
        if !conds.is_empty() {
            groups.push(conds);
        }
    }
    groups
}

fn parse_cond(raw: &str) -> Option<RaCondition> {
    if raw.is_empty() {
        return None;
    }
    let (flag, rest) = if let Some(r) = raw.strip_prefix("R:") {
        (CondFlag::ResetIf, r)
    } else if let Some(r) = raw.strip_prefix("P:") {
        (CondFlag::PauseIf, r)
    } else if let Some((_, r)) = raw.split_once(':') {
        (CondFlag::Normal, r)
    } else {
        (CondFlag::Normal, raw)
    };

    // Strip optional hit target (.N. or (N))
    let (expr, target_hits) = if let Some(idx) = rest.rfind('(') {
        let hits = rest[idx + 1..]
            .trim_end_matches(')')
            .parse::<u32>()
            .unwrap_or(0);
        (&rest[..idx], hits)
    } else if rest.ends_with('.') {
        let trimmed = &rest[..rest.len() - 1];
        if let Some(idx) = trimmed.rfind('.') {
            let hits = trimmed[idx + 1..].parse::<u32>().unwrap_or(0);
            (&trimmed[..idx], hits)
        } else {
            (rest, 0)
        }
    } else {
        (rest, 0)
    };

    let (op, lhs_s, rhs_s) = if let Some((l, r)) = expr.split_once("<=") {
        (CmpOp::Le, l, r)
    } else if let Some((l, r)) = expr.split_once(">=") {
        (CmpOp::Ge, l, r)
    } else if let Some((l, r)) = expr.split_once("!=") {
        (CmpOp::Ne, l, r)
    } else if let Some((l, r)) = expr.split_once('=') {
        (CmpOp::Eq, l, r)
    } else if let Some((l, r)) = expr.split_once('<') {
        (CmpOp::Lt, l, r)
    } else if let Some((l, r)) = expr.split_once('>') {
        (CmpOp::Gt, l, r)
    } else {
        return None;
    };

    Some(RaCondition {
        flag,
        lhs: parse_operand(lhs_s)?,
        op,
        rhs: parse_operand(rhs_s)?,
        target_hits,
        current_hits: 0,
    })
}

fn parse_operand(raw: &str) -> Option<RaOperand> {
    let s = raw.trim();
    if let Some(rest) = s.strip_prefix('d') {
        let mut op = parse_mem_operand(rest)?;
        op.kind = ValKind::Delta;
        return Some(op);
    }
    if let Some(hex) = s.strip_prefix("0x") {
        return parse_mem_operand(hex);
    }
    if let Some(hex) = s.strip_prefix('h') {
        let v = u32::from_str_radix(hex, 16).ok()?;
        return Some(RaOperand { kind: ValKind::Const, size: MemSize::U32, value: v });
    }
    if let Ok(v) = s.parse::<u32>() {
        return Some(RaOperand { kind: ValKind::Const, size: MemSize::U32, value: v });
    }
    None
}

fn parse_mem_operand(raw: &str) -> Option<RaOperand> {
    let s = raw.strip_prefix("0x").unwrap_or(raw);
    let (size, hex) = if let Some(h) = s.strip_prefix('H') {
        (MemSize::U8, h)
    } else if let Some(h) = s.strip_prefix(' ') {
        (MemSize::U16, h)
    } else if let Some(h) = s.strip_prefix('X') {
        (MemSize::U32, h)
    } else if let Some(h) = s.strip_prefix('W') {
        (MemSize::U24, h)
    } else if let Some(h) = s.strip_prefix('L') {
        (MemSize::Low4, h)
    } else if let Some(h) = s.strip_prefix('U') {
        (MemSize::High4, h)
    } else if let Some(h) = s.strip_prefix('M') {
        (MemSize::Bit(0), h)
    } else if let Some(h) = s.strip_prefix('N') {
        (MemSize::Bit(1), h)
    } else if let Some(h) = s.strip_prefix('O') {
        (MemSize::Bit(2), h)
    } else if let Some(h) = s.strip_prefix('P') {
        (MemSize::Bit(3), h)
    } else if let Some(h) = s.strip_prefix('Q') {
        (MemSize::Bit(4), h)
    } else if let Some(h) = s.strip_prefix('R') {
        (MemSize::Bit(5), h)
    } else if let Some(h) = s.strip_prefix('S') {
        (MemSize::Bit(6), h)
    } else if let Some(h) = s.strip_prefix('T') {
        (MemSize::Bit(7), h)
    } else {
        (MemSize::U8, s)
    };
    let addr = u32::from_str_radix(hex, 16).ok()?;
    Some(RaOperand {
        kind: ValKind::Mem,
        size,
        value: addr,
    })
}
