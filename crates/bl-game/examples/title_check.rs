//! Run with ROM path and ru, uk or en. Does not read or write user SRAM.
#[path="../../bl-app/src/title_menu.rs"]
mod title_menu;
use bl_runtime::{loc::LocLanguage, RomImage, SnesSystem};
use std::borrow::Cow;

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let mut sys = SnesSystem::new(RomImage::from_file(&args[1]).unwrap());
    sys.set_loc_language(match args[2].as_str() {
        "ru" => LocLanguage::RussianRwe,
        "uk" => LocLanguage::UkrainianRwe,
        "en" => LocLanguage::Off,
        _ => panic!("expected ru, uk or en"),
    });
    for f in 0..=1020 {
        sys.set_joypad1(match f {
            600..=605 => 1<<12,
            840..=845 | 960..=965 => 1024,
            _ => 0,
        });
        sys.run_frame(Some(bl_game::dispatch_recompiled));
        let _ = sys.bus.apu.dsp.take_samples();
        if matches!(f, 560 | 800 | 900 | 1020) {
            let ppu=&sys.bus.ppu;
            let frame=title_menu::localize(Cow::Borrowed(&ppu.framebuffer),ppu,&sys.loc);
            if f==560 || sys.loc.lang==LocLanguage::Off {
                assert_eq!(frame.as_ref(),ppu.framebuffer.as_slice());
            } else {
                let row=match f {800=>0,900=>1,_=>2};
                assert_eq!(frame[(145+16*row)*256+61],0xffdb85);
                assert_eq!(frame[..138*256],ppu.framebuffer[..138*256]);
                assert_eq!(frame[194*256..],ppu.framebuffer[194*256..]);
            }
            let mut out = b"P6\n256 224\n255\n".to_vec();
            for px in frame.iter() {
                out.extend_from_slice(&px.to_be_bytes()[1..]);
            }
            std::fs::write(format!("target/title-{}-{f}.ppm",args[2]),out).unwrap();
        }
    }
}
