#![allow(non_snake_case, unused_imports)]
pub mod generated;

use bl_runtime::bus::SnesBus;
use bl_runtime::cpu::Cpu65816;

pub const TARGET_GAME_TITLE: &str = "Bahamut Lagoon";
pub const TARGET_BUILD_SHA256: &str = bl_runtime::rom::EXPECTED_SHA256;

#[inline]
pub fn dispatch_recompiled(cpu: &mut Cpu65816, bus: &mut SnesBus) -> Option<u32> {
    generated::dispatch(cpu, bus)
}
