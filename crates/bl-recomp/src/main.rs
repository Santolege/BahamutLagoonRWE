mod cfg;
mod decoder;
mod emitter;

use bl_runtime::rom::RomImage;
use cfg::{discover_cfg, BlockKey};
use emitter::emit_crate_files;
use serde::{Deserialize, Serialize};
use std::env;
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Serialize, Deserialize)]
struct SeedFile {
    seeds: Vec<(u32, u8)>,
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let mut rom_path = PathBuf::from(r"bahamut_lagoon.sfc");
    let mut out_dir = PathBuf::from("crates/bl-game/src/generated");
    let mut seeds_path: Option<PathBuf> = None;
    let mut max_blocks: usize = 25_000;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--rom" if i + 1 < args.len() => {
                rom_path = PathBuf::from(&args[i + 1]);
                i += 2;
            }
            "--out" if i + 1 < args.len() => {
                out_dir = PathBuf::from(&args[i + 1]);
                i += 2;
            }
            "--seeds" if i + 1 < args.len() => {
                seeds_path = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--max-blocks" if i + 1 < args.len() => {
                max_blocks = args[i + 1].parse().unwrap_or(max_blocks);
                i += 2;
            }
            _ => {
                i += 1;
            }
        }
    }

    println!("[bl-recomp] Loading ROM: {}", rom_path.display());
    let rom = RomImage::from_file(&rom_path).expect("failed to load SNES HiROM");
    println!(
        "[bl-recomp] Title='{}' Size={} bytes MapMode=0x{:02X} RESET=$00:{:04X} SHA256={}",
        rom.meta.title, rom.meta.byte_len, rom.meta.map_mode, rom.meta.emul_reset, rom.meta.sha256
    );
    if !rom.is_verified_build() {
        eprintln!("[bl-recomp] WARNING: ROM SHA-256 differs from the verified Bahamut Lagoon [T-Eng] build.");
    }

    let mut seeds: Vec<BlockKey> = vec![(rom.meta.emul_reset as u32, 0b111)];
    if let Some(sp) = seeds_path {
        if sp.exists() {
            let text = fs::read_to_string(&sp).expect("failed to read seeds file");
            let parsed: SeedFile = serde_json::from_str(&text).expect("invalid seeds JSON");
            println!("[bl-recomp] Loaded {} runtime seeds from {}", parsed.seeds.len(), sp.display());
            seeds.extend(parsed.seeds);
        }
    }

    let blocks = discover_cfg(&rom, &seeds, max_blocks);
    let stats = emit_crate_files(&out_dir, &blocks).expect("failed to emit Rust files");
    println!(
        "[bl-recomp] Emitted {} basic blocks ({} 65c816 instructions) across {} ROM banks into {}",
        stats.blocks,
        stats.insns,
        stats.banks,
        out_dir.display()
    );
}
