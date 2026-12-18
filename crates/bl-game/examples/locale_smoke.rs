use bl_runtime::{loc::LocLanguage, RomImage, SnesSystem};

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let mut sys = SnesSystem::new(RomImage::from_file(&args[1]).unwrap());
    sys.set_loc_language(match args[2].as_str() {
        "ru" => LocLanguage::RussianRwe,
        "uk" => LocLanguage::UkrainianRwe,
        _ => LocLanguage::Off,
    });
    sys.loc.dump_strings = true;
    let mut count = 0;
    let frames = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(22000);
    for f in 0..frames {
        sys.set_joypad1(match f%120 {
            0..=5 => 1<<12,
            60..=65 => 1<<7,
            _ => 0,
        });
        sys.run_frame(Some(bl_game::dispatch_recompiled));
        let _ = sys.bus.apu.dsp.take_samples();
        for key in &sys.loc.seen_strings[count..] {
            println!("{f} {key}");
        }
        count = sys.loc.seen_strings.len();
        if f%300==299 || matches!(f, 1050 | 1575 | 1600 | 1660 | 3650 | 3760) {
            let mut out = b"P6\n256 224\n255\n".to_vec();
            for px in &sys.bus.ppu.framebuffer {
                out.extend_from_slice(&px.to_be_bytes()[1..]);
            }
            std::fs::write(format!("target/smoke-{}-{f}.ppm",args[2]),out).unwrap();
        }
    }
}
