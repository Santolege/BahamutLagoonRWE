#![allow(non_snake_case, unused_imports)]
#[cfg(not(feature = "portable"))]
pub mod generated;
#[cfg(feature = "portable")]
pub mod generated {
    pub const RECOMPILED_BLOCKS: usize = 0;
    pub const RECOMPILED_INSNS: usize = 0;
    pub const RECOMPILED_BANKS: usize = 0;
    pub fn dispatch(_: &mut super::Cpu65816, _: &mut super::SnesBus) -> Option<u32> { None }
}

use bl_runtime::bus::SnesBus;
use bl_runtime::cpu::Cpu65816;

pub const TARGET_GAME_TITLE: &str = "Bahamut Lagoon";
pub const TARGET_BUILD_SHA256: &str = bl_runtime::rom::EXPECTED_SHA256;

#[inline]
pub fn dispatch_recompiled(cpu: &mut Cpu65816, bus: &mut SnesBus) -> Option<u32> {
    generated::dispatch(cpu, bus)
}
