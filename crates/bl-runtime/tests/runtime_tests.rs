use bl_runtime::cpu::{Cpu65816, FLAG_C, FLAG_D, FLAG_M, FLAG_N, FLAG_V, FLAG_X, FLAG_Z};
use bl_runtime::ppu::bgr555_to_rgb888;
use bl_runtime::rom::{RomImage, HIROM_HEADER_OFFSET};
use bl_runtime::SnesBus;

fn make_test_rom() -> RomImage {
    let mut data = vec![0u8; 0x10000];
    data[HIROM_HEADER_OFFSET..HIROM_HEADER_OFFSET + 14].copy_from_slice(b"Bahamut Lagoon");
    data[HIROM_HEADER_OFFSET + 0x15] = 0x31; // HiROM FastROM
    data[HIROM_HEADER_OFFSET + 0x18] = 0x03; // 8KB SRAM
    data[0xFFFC] = 0x00;
    data[0xFFFD] = 0x80;
    RomImage::from_bytes(data).expect("valid synthetic HiROM")
}

#[test]
fn cpu_adc_sbc_binary_and_bcd() {
    let mut cpu = Cpu65816::new();
    cpu.e = false;
    cpu.set_p(FLAG_M | FLAG_X); // 8-bit A

    cpu.a = 0x7F;
    cpu.set_flag(FLAG_C, false);
    cpu.adc8(0x01);
    assert_eq!(cpu.a & 0xFF, 0x80);
    assert!(cpu.flag(FLAG_V));
    assert!(cpu.flag(FLAG_N));
    assert!(!cpu.flag(FLAG_C));

    // BCD 0x45 + 0x55 = 0x00 with Carry
    cpu.set_flag(FLAG_D, true);
    cpu.set_flag(FLAG_C, false);
    cpu.a = 0x45;
    cpu.adc8(0x55);
    assert_eq!(cpu.a & 0xFF, 0x00);
    assert!(cpu.flag(FLAG_C));
    assert!(cpu.flag(FLAG_Z));

    // 16-bit binary SBC
    cpu.set_flag(FLAG_D, false);
    cpu.set_flag(FLAG_M, false);
    cpu.set_flag(FLAG_C, true);
    cpu.a = 0x1000;
    cpu.sbc16(0x0001);
    assert_eq!(cpu.a, 0x0FFF);
    assert!(cpu.flag(FLAG_C));
}

#[test]
fn bus_hw_mul_div_and_gdma_to_wram() {
    let rom = make_test_rom();
    let mut bus = SnesBus::new(rom);

    // Hardware multiply 12 * 15 = 180
    bus.write(0x00, 0x4202, 12);
    bus.write(0x00, 0x4203, 15);
    let prod = u16::from_le_bytes([bus.read(0x00, 0x4216), bus.read(0x00, 0x4217)]);
    assert_eq!(prod, 180);

    // Hardware divide 1000 / 7 = 142 rem 6
    bus.write(0x00, 0x4204, (1000u16 & 0xFF) as u8);
    bus.write(0x00, 0x4205, (1000u16 >> 8) as u8);
    bus.write(0x00, 0x4206, 7);
    let q = u16::from_le_bytes([bus.read(0x00, 0x4214), bus.read(0x00, 0x4215)]);
    let r = u16::from_le_bytes([bus.read(0x00, 0x4216), bus.read(0x00, 0x4217)]);
    assert_eq!(q, 142);
    assert_eq!(r, 6);

    // GDMA 4 bytes from WRAM 0x7E:0100 -> WMDATA ($2180) at WRAM 0x7E:0200
    bus.wram[0x100..0x104].copy_from_slice(&[0xDE, 0xAD, 0xBE, 0xEF]);
    bus.write(0x00, 0x2181, 0x00);
    bus.write(0x00, 0x2182, 0x02);
    bus.write(0x00, 0x2183, 0x00);
    bus.write(0x00, 0x4300, 0x00); // A->B, 1-byte
    bus.write(0x00, 0x4301, 0x80); // $2180 WMDATA
    bus.write(0x00, 0x4302, 0x00);
    bus.write(0x00, 0x4303, 0x01);
    bus.write(0x00, 0x4304, 0x7E);
    bus.write(0x00, 0x4305, 0x04);
    bus.write(0x00, 0x4306, 0x00);
    bus.write(0x00, 0x420B, 0x01);
    assert_eq!(&bus.wram[0x200..0x204], &[0xDE, 0xAD, 0xBE, 0xEF]);
}

#[test]
fn spc700_ipl_boot_handshake() {
    let rom = make_test_rom();
    let mut bus = SnesBus::new(rom);
    // Run enough cycles for IPL ROM to clear zero page and signal $AA/$BB
    bus.apu.run_cycles(20_000);
    assert_eq!(bus.apu.cpu_read_port(0), 0xAA);
    assert_eq!(bus.apu.cpu_read_port(1), 0xBB);
}

#[test]
fn ppu_color_conversion() {
    // Full white BGR555 = 0x7FFF at brightness 15 -> 0x00FFFFFF
    assert_eq!(bgr555_to_rgb888(0x7FFF, 15), 0x00FF_FFFF);
    assert_eq!(bgr555_to_rgb888(0x7FFF, 0), 0x0000_0000);
}

#[test]
fn ips_patch_and_ra_memaddr_evaluator() {
    // IPS patch test: write [0xAA, 0xBB] at offset 0x000010
    let rom = vec![0u8; 32];
    let patch = [
        b'P', b'A', b'T', b'C', b'H', 0x00, 0x00, 0x10, 0x00, 0x02, 0xAA, 0xBB, b'E', b'O', b'F',
    ];
    let patched = bl_runtime::patch::apply_ips(&rom, &patch).unwrap();
    assert_eq!(&patched[0x10..0x12], &[0xAA, 0xBB]);

    // RetroAchievements MemAddr test: d0xH0010=0_0xH0010=1 (byte transitions 0 -> 1)
    let mut ach = bl_runtime::ra::RaAchievement::from_patch_entry(
        1,
        "Test".into(),
        "Transition".into(),
        5,
        "0".into(),
        "d0xH0010=0_0xH0010=1".into(),
        false,
    );
    let mut wram = Box::new([0u8; 0x20000]);
    let prev_wram = Box::new([0u8; 0x20000]);
    let sram = vec![0u8; 0x2000];
    assert!(!ach.evaluate(&wram, &prev_wram, &sram, &sram));
    wram[0x10] = 1;
    assert!(ach.evaluate(&wram, &prev_wram, &sram, &sram));
    assert!(ach.unlocked);
}

#[test]
fn savestate_roundtrip() {
    let rom = make_test_rom();
    let mut sys = bl_runtime::SnesSystem::new(rom.clone());
    sys.frame_count = 42;
    sys.cpu.a = 0x1234;
    sys.bus.wram[0x123] = 0x5A;
    let p = std::env::temp_dir().join("blrwe_test_slot.blss");
    bl_runtime::savestate::save_state(&sys, &p).unwrap();

    let mut sys2 = bl_runtime::SnesSystem::new(rom);
    let f = bl_runtime::savestate::load_state(&mut sys2, &p).unwrap();
    let _ = std::fs::remove_file(&p);
    assert_eq!(f, 42);
    assert_eq!(sys2.cpu.a, 0x1234);
    assert_eq!(sys2.bus.wram[0x123], 0x5A);
}

#[test]
fn localized_lines_repeat_and_switch_language_without_touching_source() {
    use bl_runtime::loc::{LocLanguage, LocalizationEngine};
    let mut loc = LocalizationEngine::new();
    loc.load_json_str(r#"{"EOTSIMS,EOTSIMS": "Тест"}"#, true);
    loc.load_json_str(r#"{"EOTSIMS,EOTSIMS": "Зразок"}"#, false);
    let mut bus = SnesBus::new(make_test_rom());
    let mut cpu = Cpu65816::new();
    bus.wram[0x78] = 0x7f;
    // Two synthetic seven-letter words separated by a comma and followed by a newline.
    let line = [0xbd,14,19,18,8,12,18,0xd5,0xbd,14,19,18,8,12,18,0xfe];
    bus.wram[0x10000..0x10010].copy_from_slice(&line);
    let mut last = Vec::new();
    for lang in [LocLanguage::RussianRwe, LocLanguage::RussianRwe, LocLanguage::UkrainianRwe] {
        loc.lang = lang;
        cpu.pbr = 0xda;
        cpu.pc = 0x7f06;
        cpu.y = 0;
        bus.wram[0x95f] = 0;
        bus.wram[0xe280..0xe680].fill(0);
        assert!(loc.try_intercept_text_line(&mut cpu, &mut bus));
        assert_eq!(cpu.pc24(),0xda7f52);
        assert_eq!(cpu.y,15);
        assert_eq!(cpu.a as u8,0xfe);
        let row = bus.wram[0xe280..0xe680].to_vec();
        assert!(row.iter().any(|&b| b != 0));
        if !last.is_empty() { assert_eq!(last == row, lang == LocLanguage::RussianRwe); }
        last = row;
        assert_eq!(&bus.wram[0x10000..0x10010], &line);
    }
}

#[test]
fn localization_leaves_unknown_codes_and_unterminated_lines_to_game() {
    use bl_runtime::loc::{LocLanguage, LocalizationEngine};
    let mut loc = LocalizationEngine::new();
    loc.lang = LocLanguage::UkrainianRwe;
    let mut bus = SnesBus::new(make_test_rom());
    let mut cpu = Cpu65816::new();
    cpu.pbr = 0xda;
    cpu.pc = 0x7f06;
    bus.wram[0x78] = 0x7f;
    bus.wram[0x10000..0x10040].fill(0xef);
    bus.wram[0x10000..0x10004].copy_from_slice(&[0xc6,0xc7,0x20,0xff]);
    assert!(!loc.try_intercept_text_line(&mut cpu,&mut bus));
    bus.wram[0x10002..0x10004].fill(0xef);
    assert!(!loc.try_intercept_text_line(&mut cpu,&mut bus));
    assert_eq!(cpu.pc24(),0xda7f06);
    assert_eq!(cpu.y,0);
}

#[test]
fn positioned_title_handles_partial_tile_and_preserves_control_bytes() {
    use bl_runtime::loc::{LocLanguage, LocalizationEngine};
    let mut loc = LocalizationEngine::new();
    loc.lang = LocLanguage::RussianRwe;
    let mut bus = SnesBus::new(make_test_rom());
    let mut cpu = Cpu65816::new();
    cpu.pbr = 0xda;
    cpu.pc = 0x7f06;
    cpu.y = 2;
    bus.wram[0x78] = 0x7f;
    bus.wram[0xce00] = 4;
    bus.wram[0x95f] = 8;
    // Synthetic positioned string: dash + three characters + dash.
    let title = [0xf4, 0xbd, 0xef, 0xef, 0xa1, 0xba, 0x26, 19, 0xa1, 0xff];
    loc.load_json_str(r#"{"-BAT-":"Тест"}"#, true);
    bus.wram[0x10000..0x10000+title.len()].copy_from_slice(&title);
    assert!(loc.try_intercept_text_line(&mut cpu, &mut bus));
    assert_eq!(cpu.y as usize, title.len()-1);
    assert_eq!(bus.wram[0xce00], 0);
    assert_eq!(&bus.wram[0x10000..0x10000+title.len()], &title);
}

#[test]
fn optional_language_packs_are_independent_and_leave_unmapped_keys_native() {
    use bl_runtime::loc::{LocLanguage, LocalizationEngine};
    let mut engine=LocalizationEngine::new();
    engine.load_json_str(r#"{"  rwe_fixture ": "Ж"}"#, true);
    engine.lang=LocLanguage::RussianRwe;
    assert_eq!(engine.lookup("RWE_FIXTURE"), Some("Ж"));
    engine.lang=LocLanguage::UkrainianRwe;
    assert_eq!(engine.lookup("RWE_FIXTURE"), None);
    engine.load_json_str(r#"{"rwe_fixture": "Є"}"#, false);
    assert_eq!(engine.lookup("RWE_FIXTURE"), Some("Є"));
    engine.lang=LocLanguage::Off;
    assert_eq!(engine.lookup("RWE_FIXTURE"), None);
}

#[test]
fn localized_menu_cells_are_bounded_and_preserve_cursor() {
    use bl_runtime::loc::{LocLanguage, LocalizationEngine};
    let mut loc = LocalizationEngine::new();
    loc.load_json_str(r#"{"FIRE MAGIC": "Тест"}"#, true);
    loc.load_json_str(r#"{"FIRE MAGIC": "Зразок"}"#, false);
    let mut bus = SnesBus::new(make_test_rom());
    let mut cpu = Cpu65816::new();
    cpu.pbr = 0xee;
    cpu.pc = 0x5175;
    bus.wram[0x14..0x17].copy_from_slice(&[0,0x9e,0x7e]);
    // FIRE MAGIC
    let src=[0xbe,0xc1,0xca,0xbd,0xef,0xc5,0xb9,0xbf,0xc1,0xbb,0xff];
    bus.wram[0x9e00..0x9e0b].copy_from_slice(&src);
    bus.wram[0x1c..0x1e].copy_from_slice(&0x7800u16.to_le_bytes());
    loc.menu_cell(&cpu, &mut bus);
    assert!(bus.wram[0x7800..0x7c00].iter().all(|&p| p==0));
    loc.lang=LocLanguage::RussianRwe;
    loc.menu_cell(&cpu, &mut bus);
    assert!(bus.wram[0x7800..0x7810].iter().any(|&p|p!=0));
    assert_eq!(&bus.wram[0x9e00..0x9e0b], &src);
    assert_eq!(cpu.pc24(),0xee5175);
    assert_eq!(bus.wram[0x77ff],0);
    assert_eq!(bus.wram[0x7c00],0);
}

#[test]
fn dialogue_substitutes_name_from_game_slot() {
    use bl_runtime::loc::{LocLanguage, LocalizationEngine};
    let mut loc = LocalizationEngine::new();
    loc.lang=LocLanguage::UkrainianRwe;
    let mut bus=SnesBus::new(make_test_rom());
    let mut cpu=Cpu65816::new();
    cpu.pbr=0xda;
    cpu.pc=0x7f06;
    bus.wram[0x78]=0x7f;
    bus.wram[0x10000..0x10003].copy_from_slice(&[0xf4,0,0xff]);
    bus.wram[0x2b00..0x2b04].copy_from_slice(&[0x40,0x41,0x42,0xff]);
    assert!(loc.try_intercept_text_line(&mut cpu,&mut bus));
    assert_eq!(cpu.y,2);
    assert!(bus.wram[0xe280..0xe680].iter().any(|&p|p!=0));
    assert!(!loc.try_intercept_text_line(&mut cpu,&mut bus));
}

#[test]
fn save_before_name_is_a_verb_and_not_the_menu_command() {
    use bl_runtime::loc::{LocLanguage, LocalizationEngine};
    for (language, verb, command) in [
        (LocLanguage::RussianRwe, "спасти ", "Сохранить"),
        (LocLanguage::UkrainianRwe, "врятувати ", "Зберегти"),
    ] {
        let mut loc = LocalizationEngine::new();
    loc.load_json_str(r#"{"SAVE {NAME}": "спасти "}"#, true);
    loc.load_json_str(r#"{"SAVE {NAME}": "врятувати "}"#, false);
        loc.lang = language;
        assert_eq!(loc.lookup("SAVE"), Some(command));
        assert_eq!(loc.lookup("SAVE {NAME}"), Some(verb));
        let mut bus = SnesBus::new(make_test_rom());
        let mut cpu = Cpu65816::new();
        cpu.pbr = 0xda;
        cpu.pc = 0x7f06;
        bus.wram[0x78] = 0x7f;
        // DeJap: save, space, name of the princess, period, end
        let raw = [18, 0x26, 21, 4, 0xef, 0xf4, 1, 0xa5, 0xff];
        bus.wram[0x10000..0x10009].copy_from_slice(&raw);
        bus.wram[0x2b08..0x2b0d].copy_from_slice(&[0xd1,0xc7,0xd1,0xc7,0xff]);
        assert!(loc.try_intercept_text_line(&mut cpu, &mut bus));
        assert_eq!(cpu.y, 5);
        let end = bus.wram[0x95f];
        assert!(loc.try_intercept_text_line(&mut cpu, &mut bus));
        // The name and punctuation share one proportional run. The next
        // unread byte is the native end marker, not the punctuation.
        assert_eq!(cpu.y, 8);
        assert_eq!(raw[cpu.y as usize], 0xff);
        assert!(!loc.try_intercept_text_line(&mut cpu, &mut bus));
        assert!(bus.wram[0x95f] > end);
        assert_eq!(&bus.wram[0x10000..0x10009], &raw);
    }
}

#[test]
fn dialogue_distinguishes_standalone_you_from_continuation() {
    use bl_runtime::loc::{LocLanguage, LocalizationEngine};
    let mut loc = LocalizationEngine::new();
    loc.load_json_str(r#"{"YOU.": "Тест", "YOU. {CONT}": "ещё"}"#, true);
    loc.load_json_str(r#"{"YOU.": "Зразок", "YOU. {CONT}": "ще"}"#, false);
    for (lang, text, continuation) in [
        (LocLanguage::RussianRwe, "Тест", "ещё"),
        (LocLanguage::UkrainianRwe, "Зразок", "ще"),
    ] {
        loc.lang=lang;
        assert_eq!(loc.lookup("YOU."), Some(text));
        assert_eq!(loc.lookup("YOU. {CONT}"), Some(continuation));
        let render = |loc:&mut LocalizationEngine, first:u8| {
            let mut bus=SnesBus::new(make_test_rom());
            let mut cpu=Cpu65816::new();
            cpu.pbr=0xda;
            cpu.pc=0x7f06;
            bus.wram[0x78]=0x7f;
            bus.wram[0x10000..0x10005].copy_from_slice(&[first,14,20,0xa5,0xff]);
            assert!(loc.try_intercept_text_line(&mut cpu,&mut bus));
            assert_eq!(cpu.y,4);
            bus.wram[0xe280..0xe680].to_vec()
        };
        assert_ne!(render(&mut loc,0xd1),render(&mut loc,24));
    }
}

#[test]
fn quicksave_roundtrip_preserves_video_registers() {
    use bl_runtime::{SnesSystem, savestate};
    let mut system=SnesSystem::new(make_test_rom());
    system.bus.ppu.bgmode=9;
    system.bus.ppu.obsel=3;
    system.bus.ppu.vram[0x4800]=0x2368;
    let path=std::env::temp_dir().join(format!("bl-test-{}.blss",std::process::id()));
    savestate::save_state(&system,&path).unwrap();
    system.bus.ppu=bl_runtime::ppu::Ppu::new();
    savestate::load_state(&mut system,&path).unwrap();
    std::fs::remove_file(path).unwrap();
    assert_eq!(system.bus.ppu.bgmode,9);
    assert_eq!(system.bus.ppu.obsel,3);
    assert_eq!(system.bus.ppu.vram[0x4800],0x2368);
}

#[test]
fn full_spell_header_ignores_old_unit_stats() {
    use bl_runtime::{SnesSystem,loc::LocLanguage};
    let mut sys=SnesSystem::new(make_test_rom());
    sys.loc.load_battle_json_str(r#"{"TYPE:REVIVE 5/1":["Тест","Зразок"]}"#);
    let line=[0xcc,0xd1,0xc8,0xbd,0xd7,0xca,0xbd,0xce,0xc1,0xce,0xbd,0xef,0xef,0xb4,0xae,0xb0];
    sys.bus.wram[0x720..0x730].copy_from_slice(&line);
    sys.cpu.d=0;
    let mut renders=Vec::new();
    for lang in [LocLanguage::RussianRwe,LocLanguage::UkrainianRwe] {
        sys.set_loc_language(lang);
        for tail in [[0xff;6],[0xef,0xef,0xb0,0xef,0xd6,0xff]] {
            sys.bus.wram[0x730..0x736].copy_from_slice(&tail);
            sys.bus.wram[0xd004..0xd304].fill(0);
            for i in 0..16 {
                sys.bus.wram[0x1c]=i;
                sys.bus.wram[0x1a]=i+1;
                sys.loc.battle_cell(&sys.cpu,&mut sys.bus);
            }
            renders.push(sys.bus.wram[0xd004..0xd304].to_vec());
        }
    }
    assert!(renders[0].iter().any(|&b|b!=0));
    assert_eq!(renders[0],renders[1]);
    assert_eq!(renders[2],renders[3]);
    assert_ne!(renders[0],renders[2]);
}
