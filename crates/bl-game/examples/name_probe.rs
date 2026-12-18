use bl_runtime::{loc::LocLanguage, RomImage, SnesSystem};
use bl_runtime::font;
#[path="../../bl-app/src/name_entry.rs"]
mod name_entry;
fn main(){
 let a:Vec<_>=std::env::args().collect();
 let mut s=SnesSystem::new(RomImage::from_file(&a[1]).unwrap());
 s.set_loc_language(if a[2]=="uk"{LocLanguage::UkrainianRwe}else{LocLanguage::RussianRwe});
 let mut editor=name_entry::Editor::default();
 s.loc.dump_strings=true;
 let symbols=a.get(4).is_some();
 let mut count=0;
 for f in 0..a[3].parse::<usize>().unwrap(){
 let pad=if (6300..6800).contains(&f) { match f { 6320=>32768, 6350=>8192, 6370=>64, 6390=>128, 6430=>4096, _=>0 } } else if f>=4050 && f<4850 {
    match f {4250|4270|4290=>32768,4300=>128,4310=>0,4330|4370|4410=>128,4350|4390=>256,4430=>4096,_=>0}
 }else if f>=4900 {match f%360 {0..=55=>1024,60..=65=>128,100..=160=>256,180..=185=>128,230..=290=>2048,310..=315=>128,_=>0}}else{match f%120{0..=5=>4096,60..=65=>128,_=>0}};
 let pad=if symbols && (4300..=4420).contains(&f){match f {4300|4320=>8192,4340|4380|4420=>128,4360|4400=>1024,_=>0}}else{pad};
 let input=editor.input(&mut s,pad);
 s.set_joypad1(input);
 s.run_frame(Some(bl_game::dispatch_recompiled));
 let _=s.bus.apu.dsp.take_samples();
 for key in &s.loc.seen_strings[count..]{println!("{f} {key}");}
 count=s.loc.seen_strings.len();
 if f%300==0 || matches!(f,4420|4460|4550|6400|6530) {
 let mut out=b"P6\n256 224\n255\n".to_vec();
 for px in editor.frame(&s.bus.ppu.framebuffer,s.loc.lang).iter() {out.extend_from_slice(&px.to_be_bytes()[1..]);}
 std::fs::write(format!("target/n{f}.ppm"),out).unwrap();
 if f>=4200 {println!("{f} {:06x} {:x?} {:x?}",s.cpu.pc24(),&s.bus.wram[0x2b00..0x2b08],&s.bus.wram[0x9e00..0x9e08]);}
 if f==6400 {std::fs::copy("target/n6400.ppm",format!("target/english-{}.ppm",a[2])).unwrap();}
 if f==4420 {std::fs::copy("target/n4420.ppm",format!("target/keyboard-{}.ppm",a[2])).unwrap();}
 if f==6530 {assert_eq!(s.bus.wram[0x2b17],0x26,"dragon name ends with a");}
 if f==4550 && symbols {assert_eq!(bl_runtime::names::decode(&s.bus.wram[0x2b00..0x2b08]).unwrap(),"09*");}
 if f==4550 && !symbols {assert_eq!(&s.bus.wram[0x2b00..0x2b04], &[0x40,0x41,0x42,0xff]);}
 }
 }
}
