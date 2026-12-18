use crate::decoder::{decode_at, DecodedInsn, InsnFlow};
use bl_runtime::rom::RomImage;
use bl_runtime::SnesSystem;
use std::collections::{BTreeMap, VecDeque};

pub type BlockKey = (u32, u8); // (pc24, mx_state)

#[derive(Debug, Clone)]
pub struct BasicBlock {
    pub key: BlockKey,
    pub insns: Vec<DecodedInsn>,
}

const MAX_INSNS_PER_BLOCK: usize = 64;

pub fn discover_cfg(
    rom: &RomImage,
    seeds: &[BlockKey],
    max_blocks: usize,
) -> BTreeMap<BlockKey, BasicBlock> {
    let mut blocks: BTreeMap<BlockKey, BasicBlock> = BTreeMap::new();
    let mut queue: VecDeque<BlockKey> = VecDeque::new();

    for &seed in seeds {
        if is_valid_rom_key(seed) {
            queue.push_back(seed);
        }
    }

    while let Some(key) = queue.pop_front() {
        if blocks.contains_key(&key) || blocks.len() >= max_blocks {
            continue;
        }
        if !is_valid_rom_key(key) {
            continue;
        }

        let (start_pc24, mx) = key;
        let bank = (start_pc24 >> 16) as u8;
        let mut pc = start_pc24 as u16;
        let mut insns = Vec::with_capacity(16);

        for _ in 0..MAX_INSNS_PER_BLOCK {
            let pc24 = ((bank as u32) << 16) | (pc as u32);
            if !SnesSystem::is_rom_pc(bank, pc) {
                break;
            }
            let insn = decode_at(rom, pc24, mx);
            let next_pc = pc.wrapping_add(insn.len as u16);
            let next_pc24 = ((bank as u32) << 16) | (next_pc as u32);
            insns.push(insn);

            match insn.flow {
                InsnFlow::Fallthrough => {
                    pc = next_pc;
                    if insns.len() == MAX_INSNS_PER_BLOCK {
                        enqueue(&mut queue, &blocks, (next_pc24, mx));
                    }
                }
                InsnFlow::StateChange { next_state } => {
                    enqueue(&mut queue, &blocks, (next_pc24, next_state));
                    break;
                }
                InsnFlow::Branch { target } => {
                    enqueue(&mut queue, &blocks, (target, mx));
                    enqueue(&mut queue, &blocks, (next_pc24, mx));
                    break;
                }
                InsnFlow::Jump { target } => {
                    enqueue(&mut queue, &blocks, (target, mx));
                    break;
                }
                InsnFlow::Call { target } => {
                    enqueue(&mut queue, &blocks, (target, mx));
                    // Return site could be entered in same mx_state (most common)
                    enqueue(&mut queue, &blocks, (next_pc24, mx));
                    break;
                }
                InsnFlow::Terminal => {
                    // Special case: CLC; XCE at reset transitions E=1 -> E=0 (mx=0b011)
                    if insn.op == 0xFB && insns.len() >= 2 && insns[insns.len() - 2].op == 0x18 {
                        enqueue(&mut queue, &blocks, (next_pc24, 0b011));
                    } else if insn.op == 0x28 {
                        // PLP: continue exploring fallthrough with current mx as best-effort seed
                        enqueue(&mut queue, &blocks, (next_pc24, mx));
                    }
                    break;
                }
            }
        }

        if !insns.is_empty() {
            blocks.insert(key, BasicBlock { key, insns });
        }
    }

    blocks
}

fn is_valid_rom_key((pc24, mx): BlockKey) -> bool {
    let bank = (pc24 >> 16) as u8;
    let pc = pc24 as u16;
    let valid_mx = mx == 0b111 || mx <= 0b011;
    valid_mx && SnesSystem::is_rom_pc(bank, pc)
}

fn enqueue(queue: &mut VecDeque<BlockKey>, blocks: &BTreeMap<BlockKey, BasicBlock>, key: BlockKey) {
    if is_valid_rom_key(key) && !blocks.contains_key(&key) {
        queue.push_back(key);
    }
}
