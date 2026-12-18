use bl_runtime::*;
fn probe(cpu:&mut Cpu65816,bus:&mut SnesBus)->Option<u32>{
 if cpu.pc24()==0xc30000 {println!("cmd {:02x?}",&bus.wram[0x1d00..0x1d06]);}
 bl_game::dispatch_recompiled(cpu,bus)
}
fn main(){
 let mut s=SnesSystem::new(RomImage::from_file(std::env::args().nth(1).unwrap()).unwrap());
 let mut last=255;
 for f in 0..5000{
 s.set_joypad1(if f<840 {if (600..606).contains(&f){4096}else{0}}else{match f%120{0..=5=>4096,60..=65=>128,_=>0}});
 s.run_frame(Some(probe));s.bus.apu.dsp.take_samples();
 let id=s.bus.wram[0x1d04];
 if f==800 { assert_eq!(id,0x23); } if f==800 || id!=last {println!("{f} {:02x?}",&s.bus.wram[0x1d00..0x1d20]);last=id;}
 if f==800 {for (i,b) in s.bus.ppu.oam[..512].chunks_exact(4).enumerate(){if (195..224).contains(&b[1]){println!("{i} {b:?}")}}}
 }
}