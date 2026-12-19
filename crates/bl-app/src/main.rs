mod config;
mod font;
mod gamepad;
mod i18n;
mod name_entry;
mod music;
mod title_menu;
mod title_logo;
mod ra_client;
mod ui;

use bl_runtime::loc::LocLanguage;
use bl_runtime::patch::apply_ips;
use bl_runtime::ppu::{SCREEN_HEIGHT, SCREEN_WIDTH};
use bl_runtime::rom::RomImage;
use bl_runtime::savestate::{inspect_slot, load_state, save_state};
use bl_runtime::SnesSystem;
use config::{key_to_name, name_to_key, AppConfig, CustomWramCheat, KeyBindings, Language, ScalePreset};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use gamepad::GamepadReader;
use i18n::tr;
use minifb::{InputCallback, Key, KeyRepeat, MouseButton, MouseMode, Scale, Window, WindowOptions};
use ra_client::{RaClient, RaEvent};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ui::{blit_game_to_ui, render_overlay, MenuPage, Toast, UiState, UI_H, UI_W, VISIBLE_ROWS};

#[derive(Debug, Serialize, Deserialize)]
struct SeedFile {
    seeds: Vec<(u32, u8)>,
}

struct CharCollector {
    buf: Arc<Mutex<Vec<char>>>,
}

impl InputCallback for CharCollector {
    fn add_char(&mut self, uni_char: u32) {
        if let Some(ch) = char::from_u32(uni_char) {
            if !ch.is_control() {
                if let Ok(mut b) = self.buf.lock() {
                    b.push(ch);
                }
            }
        }
    }
}

const BTN_B: u16 = 1 << 15;
const BTN_Y: u16 = 1 << 14;
const BTN_SELECT: u16 = 1 << 13;
const BTN_START: u16 = 1 << 12;
const BTN_UP: u16 = 1 << 11;
const BTN_DOWN: u16 = 1 << 10;
const BTN_LEFT: u16 = 1 << 9;
const BTN_RIGHT: u16 = 1 << 8;
const BTN_A: u16 = 1 << 7;
const BTN_X: u16 = 1 << 6;
const BTN_L: u16 = 1 << 5;
const BTN_R: u16 = 1 << 4;

fn main() {
    #[cfg(feature = "portable")]
    if let Err(e) = bl_runtime::spc700::load_ipl() {
        eprintln!("Supply your own spc700-ipl.bin beside this executable. {e}");
        std::process::exit(2);
    }
    let args: Vec<String> = env::args().collect();
    let mut rom_path = PathBuf::from(r"bahamut_lagoon.sfc");
    let mut sram_path = PathBuf::from("bahamut_lagoon.srm");
    let mut cfg_path = PathBuf::from("rwe_config.json");
    let mut headless_frames: Option<u64> = None;
    let mut dump_frame_path: Option<PathBuf> = None;
    let mut dump_strings_path: Option<PathBuf> = None;
    let mut record_seeds_path: Option<PathBuf> = None;
    let mut press_start_at: Option<u64> = None;
    let mut lang_cli: Option<Language> = None;
    let mut mute_cli = false;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--rom" if i + 1 < args.len() => {
                rom_path = PathBuf::from(&args[i + 1]);
                i += 2;
            }
            "--sram" if i + 1 < args.len() => {
                sram_path = PathBuf::from(&args[i + 1]);
                i += 2;
            }
            "--config" if i + 1 < args.len() => {
                cfg_path = PathBuf::from(&args[i + 1]);
                i += 2;
            }
            "--headless-frames" if i + 1 < args.len() => {
                headless_frames = args[i + 1].parse().ok();
                i += 2;
            }
            "--dump-frame" if i + 1 < args.len() => {
                dump_frame_path = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--dump-strings" if i + 1 < args.len() => {
                dump_strings_path = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--record-seeds" if i + 1 < args.len() => {
                record_seeds_path = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--press-start-at" if i + 1 < args.len() => {
                press_start_at = args[i + 1].parse().ok();
                i += 2;
            }
            "--lang" if i + 1 < args.len() => {
                lang_cli = match args[i + 1].as_str() {
                    "ru" => Some(Language::Russian),
                    "uk" => Some(Language::Ukrainian),
                    "chiefnet" => Some(Language::RussianChiefNet),
                    _ => Some(Language::English),
                };
                i += 2;
            }
            "--mute" => {
                mute_cli = true;
                i += 1;
            }
            _ => i += 1,
        }
    }

    let mut cfg = AppConfig::load(&cfg_path);
    if let Some(l) = lang_cli {
        cfg.language = l;
    }
    let rom = load_localized_rom(&rom_path, cfg.language).unwrap_or_else(|e| {
        eprintln!("Failed to load ROM {}: {e}", rom_path.display());
        std::process::exit(1);
    });

    println!(
        "[BahamutLagoonRWE] Loaded '{}' ({} bytes, HiROM 0x{:02X}) | Recompiled: {} blocks ({} insns across {} banks)",
        rom.meta.title,
        rom.meta.byte_len,
        rom.meta.map_mode,
        bl_game::generated::RECOMPILED_BLOCKS,
        bl_game::generated::RECOMPILED_INSNS,
        bl_game::generated::RECOMPILED_BANKS,
    );

    let mut sys = SnesSystem::new(rom);
    sys.bus.ppu.host_title_logo = true;
    sys.set_loc_language(to_loc_lang(cfg.language));
    if dump_strings_path.is_some() {
        sys.loc.dump_strings = true;
    }
    if sram_path.exists() {
        if let Ok(bytes) = fs::read(&sram_path) {
            sys.bus.load_sram(&bytes);
        }
    }
    if record_seeds_path.is_some() {
        sys.record_seeds = true;
    }

    if let Some(frames) = headless_frames {
        run_headless(
            &mut sys,
            frames,
            dump_frame_path.as_deref(),
            record_seeds_path.as_deref(),
            press_start_at,
        );
        if let Some(sp) = dump_strings_path {
            if let Ok(json) = serde_json::to_string_pretty(&sys.loc.seen_strings) {
                let _ = fs::write(&sp, json);
                println!(
                    "[BahamutLagoonRWE] Dumped {} unique strings to {}",
                    sys.loc.seen_strings.len(),
                    sp.display()
                );
            }
        }
        save_sram_if_dirty(&mut sys, &sram_path);
        return;
    }

    run_windowed(
        &mut sys,
        &mut cfg,
        &cfg_path,
        &rom_path,
        &sram_path,
        record_seeds_path.as_deref(),
        mute_cli,
    );
}

fn to_loc_lang(lang: Language) -> LocLanguage {
    match lang {
        Language::Russian => LocLanguage::RussianRwe,
        Language::Ukrainian => LocLanguage::UkrainianRwe,
        Language::English | Language::RussianChiefNet => LocLanguage::Off,
    }
}

fn load_localized_rom(base_rom: &Path, lang: Language) -> Result<RomImage, String> {
    let raw = fs::read(base_rom).map_err(|e| e.to_string())?;
    let mut dirs = vec![PathBuf::from("assets/locales").join(lang.code())];
    if let Ok(exe) = env::current_exe() {
        if let Some(d) = exe.parent() {
            dirs.push(d.join("assets/locales").join(lang.code()));
            dirs.push(d.join("../../assets/locales").join(lang.code()));
        }
    }
    for locale_dir in dirs {
        for name in ["rom.smc", "rom.sfc"] {
            let cand = locale_dir.join(name);
            if cand.exists() {
                if let Ok(loc_bytes) = fs::read(&cand) {
                    if let Ok(img) = RomImage::from_bytes(loc_bytes) {
                        println!("[BahamutLagoonRWE] Loaded localized ROM from {}", cand.display());
                        return Ok(img);
                    }
                }
            }
        }
        let ips_path = locale_dir.join("patch.ips");
        if ips_path.exists() {
            if let Ok(patch) = fs::read(&ips_path) {
                if let Ok(patched) = apply_ips(&raw, &patch) {
                    if let Ok(img) = RomImage::from_bytes(patched) {
                        println!("[BahamutLagoonRWE] Applied IPS patch from {}", ips_path.display());
                        return Ok(img);
                    }
                }
            }
        }
    }
    RomImage::from_bytes(raw).map_err(|e| e.to_string())
}

fn run_headless(
    sys: &mut SnesSystem,
    frames: u64,
    dump_frame: Option<&Path>,
    record_seeds: Option<&Path>,
    press_start_at: Option<u64>,
) {
    let t0 = Instant::now();
    let mut total_nmi = 0u64;
    let mut total_irq = 0u64;
    let mut editor = name_entry::Editor::default();
    for f in 0..frames {
        let btn = match press_start_at {
            Some(s) if f >= s && f < s + 6 => BTN_START,
            _ => 0,
        };
        let btn=editor.input(sys,btn);
        sys.set_joypad1(btn);
        let st = sys.run_frame(Some(bl_game::dispatch_recompiled));
        total_nmi += st.nmi_count;
        total_irq += st.irq_count;
        let _ = sys.bus.apu.dsp.take_samples();
    }
    let dt = t0.elapsed();
    let non_black = sys.bus.ppu.framebuffer.iter().filter(|&&px| px != 0).count();
    println!(
        "[BahamutLagoonRWE] Headless {} frames in {:.2}s ({:.1} fps) | PC=${:02X}:{:04X} | NMI={} IRQ={} | non_black_px={}/{}",
        frames,
        dt.as_secs_f64(),
        frames as f64 / dt.as_secs_f64().max(0.001),
        sys.cpu.pbr,
        sys.cpu.pc,
        total_nmi,
        total_irq,
        non_black,
        SCREEN_WIDTH * SCREEN_HEIGHT,
    );

    if let Some(p) = dump_frame {
        let ppu = &sys.bus.ppu;
        let frame = title_menu::localize(editor.frame(&ppu.framebuffer, sys.loc.lang), ppu, &sys.loc);
        if ppu.title_logo_visible() {
            let mut logo = title_logo::TitleLogo::default();
            write_ppm(p, logo.present(&frame, SCREEN_WIDTH, 4, ppu), SCREEN_WIDTH*4, SCREEN_HEIGHT*4)
        } else {
            write_ppm(p, &frame, SCREEN_WIDTH, SCREEN_HEIGHT)
        }
            .expect("failed to write PPM");
    }
    if let Some(p) = record_seeds {
        write_seeds(p, &sys.discovered_seeds);
    }
}

fn create_window(scale: ScalePreset, char_buf: Arc<Mutex<Vec<char>>>) -> Window {
    let mf_scale = match scale {
        ScalePreset::X2 => Scale::X1,
        ScalePreset::X3 | ScalePreset::X4 | ScalePreset::X5 => Scale::X2,
    };
    let mut w = Window::new(
        "Bahamut Lagoon RUST Windows Edition (BahamutLagoonRWE)",
        UI_W,
        UI_H,
        WindowOptions {
            scale: mf_scale,
            resize: true,
            ..WindowOptions::default()
        },
    )
    .expect("failed to create Win32 window");
    w.set_target_fps(0);
    w.set_input_callback(Box::new(CharCollector { buf: char_buf }));
    w
}

#[allow(clippy::too_many_arguments)]
fn run_windowed(
    sys: &mut SnesSystem,
    cfg: &mut AppConfig,
    cfg_path: &Path,
    rom_path: &Path,
    sram_path: &Path,
    record_seeds: Option<&Path>,
    mute_cli: bool,
) {
    let char_buf: Arc<Mutex<Vec<char>>> = Arc::new(Mutex::new(Vec::new()));
    let mut window = create_window(cfg.scale, char_buf.clone());
    let mut active_scale = cfg.scale;
    let gamepad = GamepadReader::new();
    let mut ui = UiState::new();
    refresh_slot_info(&mut ui);

    let custom_cheats: Vec<CustomWramCheat> = fs::read_to_string("cheats.json")
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();

    let mut ra = RaClient::new();
    if cfg.ra_enabled && !cfg.ra_username.is_empty() && !cfg.ra_token.is_empty() {
        ra.connect_token(cfg.ra_username.clone(), cfg.ra_token.clone());
    }

    let audio_queue: Arc<Mutex<VecDeque<f32>>> =
        Arc::new(Mutex::new(VecDeque::with_capacity(16384)));
    let vol_bits = Arc::new(AtomicU32::new(
        if mute_cli || cfg.muted {
            0.0f32.to_bits()
        } else {
            (cfg.volume as f32 / 100.0).to_bits()
        },
    ));
    let _audio_stream = init_audio_stream(audio_queue.clone(), vol_bits.clone());

    let mut logo = title_logo::TitleLogo::default();
    let mut ui_buf = vec![0u32; UI_W * UI_H];
    let mut prev_mouse_left = false;
    let mut prev_mouse_right = false;
    let mut prev_mouse_pos: Option<(usize, usize)> = None;
    let mut slow_toggle = false;
    let mut quit_requested = false;
    let frame_dur = Duration::from_nanos(16_666_667);

    let mut editor = name_entry::Editor::default();
    let mut music=music::Player::default();
    while window.is_open() && !quit_requested {
        let start = Instant::now();

        if active_scale != cfg.scale {
            window = create_window(cfg.scale, char_buf.clone());
            active_scale = cfg.scale;
        }

        let gain = if mute_cli || cfg.muted {
            0.0f32
        } else {
            (cfg.volume as f32 / 100.0).clamp(0.0, 1.0)
        };
        vol_bits.store(gain.to_bits(), Ordering::Relaxed);

        for ev in ra.poll_events() {
            match ev {
                RaEvent::Connected {
                    username,
                    token,
                    achievements,
                } => {
                    cfg.ra_username = username;
                    cfg.ra_token = token;
                    cfg.save(cfg_path);
                    ra.connected = true;
                    ra.status_text = format!("RA #2257: {} achievements", achievements.len());
                    ra.achievements = achievements;
                }
                RaEvent::Awarded { achievement_id, ok } => {
                    if !ok {
                        eprintln!("[RA] Failed to sync award for achievement #{achievement_id}");
                    }
                }
                RaEvent::Error(err) => {
                    ra.connected = false;
                    ra.status_text = err;
                }
            }
        }

        let typed_chars: Vec<char> = {
            let mut b = char_buf.lock().unwrap();
            std::mem::take(&mut *b)
        };

        if let Some(field) = ui.editing_field {
            let mut done_editing = false;
            {
                let target = if field == 0 {
                    &mut cfg.ra_username
                } else {
                    &mut ui.ra_pass_input
                };
                for ch in typed_chars {
                    if target.len() < 64 {
                        target.push(ch);
                    }
                }
                let ctrl = window.is_key_down(Key::LeftCtrl) || window.is_key_down(Key::RightCtrl);
                for key in window.get_keys_pressed(KeyRepeat::Yes) {
                    if ctrl && key == Key::V {
                        if let Some(clip) = read_windows_clipboard() {
                            for ch in clip.chars().filter(|c| !c.is_control()) {
                                if target.len() < 64 {
                                    target.push(ch);
                                }
                            }
                        }
                    } else if key == Key::Backspace {
                        target.pop();
                    } else if key == Key::Enter || key == Key::Escape {
                        done_editing = true;
                    }
                }
            }
            if done_editing {
                ui.editing_field = None;
                cfg.save(cfg_path);
            }
        } else if let Some(btn_idx) = ui.remapping_btn {
            for key in window.get_keys_pressed(KeyRepeat::No) {
                if key == Key::Escape {
                    ui.remapping_btn = None;
                } else if let Some(name) = key_to_name(key) {
                    cfg.keys.set_by_index(btn_idx, name.to_string());
                    cfg.save(cfg_path);
                    ui.remapping_btn = None;
                }
            }
        } else {
            for ch in &typed_chars {
                if ch.is_ascii_alphabetic() {
                    ui.feed_secret_char(*ch, cfg);
                }
            }

            let s = tr(cfg.language);
            for key in window.get_keys_pressed(KeyRepeat::No) {
                match key {
                    // Quick Save (F5), Quick Load (F6), Quick Slot Cycle (F7)
                    Key::F5 => {
                        let p = slot_path(ui.quick_slot);
                        match save_state(sys, &p) {
                            Ok(()) => {
                                refresh_slot_info(&mut ui);
                                ui.push_toast(Toast::new(
                                    s.qs_header.into(),
                                    format!("{}: {} {}", s.qs_saved, s.slot_word, ui.quick_slot + 1),
                                    format!("{} {}", s.frame_word, sys.frame_count),
                                    None,
                                ));
                            }
                            Err(e) => {
                                ui.push_toast(Toast::new(s.qs_header.into(), "Error".into(), e, None));
                            }
                        }
                    }
                    Key::F6 => {
                        let p = slot_path(ui.quick_slot);
                        if !p.exists() {
                            ui.push_toast(Toast::new(
                                s.qs_header.into(),
                                format!("{} {}", s.slot_word, ui.quick_slot + 1),
                                s.slot_empty_err.into(),
                                None,
                            ));
                        } else {
                            match load_state(sys, &p) {
                                Ok(f) => {
                                    ui.page = MenuPage::Hidden;
                                    ui.push_toast(Toast::new(
                                        s.qs_header.into(),
                                        format!("{}: {} {}", s.qs_loaded, s.slot_word, ui.quick_slot + 1),
                                        format!("{} {f}", s.frame_word),
                                        None,
                                    ));
                                }
                                Err(e) => {
                                    ui.push_toast(Toast::new(s.qs_header.into(), "Error".into(), e, None));
                                }
                            }
                        }
                    }
                    Key::F7 => {
                        ui.quick_slot = (ui.quick_slot + 1) % 5;
                        ui.push_toast(Toast::new(
                            s.qs_header.into(),
                            format!("{}: {} / 5", s.qs_slot_selected, ui.quick_slot + 1),
                            "F5: Save | F6: Load".into(),
                            None,
                        ));
                    }
                    Key::F1 => {
                        if ui.page == MenuPage::Hidden {
                            ui.page = MenuPage::Main;
                            ui.cursor = 0;
                            ui.scroll = 0;
                            refresh_slot_info(&mut ui);
                        } else {
                            ui.page = MenuPage::Hidden;
                        }
                    }
                    Key::Escape if ui.page == MenuPage::Hidden => {
                        ui.page = MenuPage::Main;
                        ui.cursor = 0;
                        ui.scroll = 0;
                        refresh_slot_info(&mut ui);
                    }
                    _ if ui.page != MenuPage::Hidden => {
                        handle_menu_key(
                            key,
                            &mut ui,
                            cfg,
                            cfg_path,
                            sys,
                            rom_path,
                            &mut ra,
                            &mut quit_requested,
                        );
                    }
                    _ => {}
                }
            }
        }

        // Mouse handling in menu: wheel scroll + move-only hover (never fights keyboard!) + clicks
        if cfg.mouse_menu
            && ui.page != MenuPage::Hidden
            && ui.editing_field.is_none()
            && ui.remapping_btn.is_none()
        {
            let count = ui.menu_item_count();
            // 1. Mouse wheel scrolling
            if let Some((_, scroll_y)) = window.get_scroll_wheel() {
                if scroll_y > 0.0 && count > 0 {
                    if ui.cursor > 0 {
                        ui.cursor -= 1;
                    }
                    if ui.scroll > 0 {
                        ui.scroll -= 1;
                    }
                    ui.ensure_scroll();
                } else if scroll_y < 0.0 && count > 0 {
                    if ui.cursor + 1 < count {
                        ui.cursor += 1;
                    }
                    if ui.scroll + VISIBLE_ROWS < count {
                        ui.scroll += 1;
                    }
                    ui.ensure_scroll();
                }
            }

            // 2. Hover ONLY when mouse actually moved (allows simultaneous keyboard + mouse!)
            let left = window.get_mouse_down(MouseButton::Left);
            let right = window.get_mouse_down(MouseButton::Right);
            if let Some((mx_f, my_f)) = window.get_mouse_pos(MouseMode::Clamp) {
                let pos = (mx_f as usize, my_f as usize);
                let moved = prev_mouse_pos != Some(pos);
                prev_mouse_pos = Some(pos);

                let (mx, my) = pos;
                if mx >= 36 && mx <= 476 && my >= 77 {
                    let vis_row = (my - 77) / 31;
                    let idx = ui.scroll + vis_row;
                    if vis_row < VISIBLE_ROWS && idx < count {
                        if moved {
                            ui.cursor = idx;
                        }
                        if left && !prev_mouse_left {
                            ui.cursor = idx;
                            handle_menu_key(
                                Key::Enter,
                                &mut ui,
                                cfg,
                                cfg_path,
                                sys,
                                rom_path,
                                &mut ra,
                                &mut quit_requested,
                            );
                        } else if right && !prev_mouse_right && ui.page == MenuPage::SaveStates {
                            ui.cursor = idx;
                            handle_menu_key(
                                Key::S,
                                &mut ui,
                                cfg,
                                cfg_path,
                                sys,
                                rom_path,
                                &mut ra,
                                &mut quit_requested,
                            );
                        }
                    }
                }
            }
            prev_mouse_left = left;
            prev_mouse_right = right;
        }

        // Advance SNES emulation when menu is closed
        if ui.page == MenuPage::Hidden {
            let mut pad = poll_keyboard(&window, &cfg.keys);
            if cfg.gamepad_enabled {
                pad |= gamepad.poll_snes_buttons();
            }


            let steps = if cfg.cheat_turbo_4x {
                4
            } else if cfg.cheat_turbo_2x {
                2
            } else if cfg.cheat_slow_mo {
                slow_toggle = !slow_toggle;
                if slow_toggle { 1 } else { 0 }
            } else {
                1
            };

            for _ in 0..steps {
                let input=editor.input(sys,pad);
                sys.set_joypad1(input);
                if ui.cheats_unlocked {
                    apply_cheats(sys, cfg, &custom_cheats);
                }
                sys.run_frame(Some(bl_game::dispatch_recompiled));

                if ra.connected && !ra.achievements.is_empty() {
                    let s = tr(cfg.language);
                    let mut newly_unlocked = Vec::new();
                    for ach in &mut ra.achievements {
                        if ach.evaluate(
                            &sys.bus.wram,
                            &ra.prev_wram,
                            &sys.bus.sram,
                            &ra.prev_sram,
                        ) {
                            ui.push_toast(Toast::new(
                                s.ra_toast_header.into(),
                                ach.title.clone(),
                                ach.description.clone(),
                                Some(ach.points),
                            ));
                            newly_unlocked.push(ach.id);
                        }
                    }
                    for id in newly_unlocked {
                        ra.award(&cfg.ra_username, &cfg.ra_token, id, cfg.ra_hardcore);
                    }
                    ra.prev_wram.copy_from_slice(&sys.bus.wram[..]);
                    if ra.prev_sram.len() != sys.bus.sram.len() {
                        ra.prev_sram = sys.bus.sram.clone();
                    } else {
                        ra.prev_sram.copy_from_slice(&sys.bus.sram);
                    }
                }

                let (mut pcm, effects) = sys.bus.apu.dsp.take_mix();
                music.set_levels(cfg.music_volume, cfg.effects_volume);
                music.play(cfg.arranged_music && sys.bus.rom.is_verified_build(), &sys.bus.wram[..], &mut pcm, &effects);
                if !mute_cli && !cfg.muted && !pcm.is_empty() {
                    if let Ok(mut q) = audio_queue.lock() {
                        for sample in pcm {
                            if q.len() < 32768 {
                                q.push_back(sample as f32 / 32768.0);
                            }
                        }
                    }
                }
            }
        }

        ui.song=if sys.bus.rom.is_verified_build() { music::Player::id(&sys.bus.wram[..]) } else {None};
        ui.tick();
        let frame = title_menu::localize(editor.frame(&sys.bus.ppu.framebuffer, sys.loc.lang), &sys.bus.ppu, &sys.loc);
        blit_game_to_ui(&frame, &mut ui_buf, cfg.smoothing);
        let ppu = &sys.bus.ppu;
        let hd = ppu.title_logo_visible() && ui.page == MenuPage::Hidden && ui.toasts.is_empty();
        if !hd { logo.paint(&mut ui_buf, UI_W, ppu); }
        render_overlay(
            &mut ui_buf,
            &ui,
            cfg,
            ra.connected,
            &ra.status_text,
            ra.unlocked_count(),
            ra.achievements.len(),
        );

        if hd {
            let scale = window.get_size().0.div_ceil(UI_W).clamp(1,4);
            let pixels = logo.present(&ui_buf, UI_W, scale, ppu);
            window.update_with_buffer(pixels, UI_W*scale, UI_H*scale)
        } else {
            window.update_with_buffer(&ui_buf, UI_W, UI_H)
        }
            .expect("failed to present framebuffer");

        if sys.frame_count % 300 == 0 {
            save_sram_if_dirty(sys, sram_path);
        }

        let elapsed = start.elapsed();
        if elapsed < frame_dur {
            std::thread::sleep(frame_dur - elapsed);
        }
    }

    cfg.save(cfg_path);
    save_sram_if_dirty(sys, sram_path);
    if let Some(p) = record_seeds {
        write_seeds(p, &sys.discovered_seeds);
    }
}

fn apply_cheats(sys: &mut SnesSystem, cfg: &AppConfig, custom: &[CustomWramCheat]) {
    let wram = &mut sys.bus.wram;
    if cfg.cheat_inf_gold {
        wram[0x8016] = 0x7F;
        wram[0x8017] = 0x96;
        wram[0x8018] = 0x98;
    }
    if cfg.cheat_byuu_hp {
        wram[0x2105] = 0x0F;
        wram[0x2106] = 0x27;
    }
    if cfg.cheat_byuu_mp {
        wram[0x2109] = 0xE7;
        wram[0x210A] = 0x03;
    }
    if cfg.cheat_byuu_exp {
        wram[0x2725] = 0x7F;
        wram[0x2726] = 0x96;
        wram[0x2727] = 0x98;
    }
    if cfg.cheat_dragon_hp {
        wram[0x2905] = 0x0F;
        wram[0x2906] = 0x27;
    }
    if cfg.cheat_dragon_exp {
        wram[0x29A5] = 0x7F;
        wram[0x29A6] = 0x96;
        wram[0x29A7] = 0x98;
    }
    for c in custom {
        if c.enabled && (c.wram_offset as usize) < wram.len() {
            wram[c.wram_offset as usize] = c.value;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_menu_key(
    key: Key,
    ui: &mut UiState,
    cfg: &mut AppConfig,
    cfg_path: &Path,
    sys: &mut SnesSystem,
    rom_path: &Path,
    ra: &mut RaClient,
    quit_requested: &mut bool,
) {
    let count = ui.menu_item_count();
    let s = tr(cfg.language);
    match key {
        Key::Up | Key::W => {
            if count > 0 {
                ui.cursor = (ui.cursor + count - 1) % count;
                ui.ensure_scroll();
            }
        }
        Key::Down | Key::S if ui.page != MenuPage::SaveStates => {
            if count > 0 {
                ui.cursor = (ui.cursor + 1) % count;
                ui.ensure_scroll();
            }
        }
        Key::Down => {
            if count > 0 {
                ui.cursor = (ui.cursor + 1) % count;
                ui.ensure_scroll();
            }
        }
        Key::Escape | Key::Backspace => {
            ui.editing_field = None;
            ui.remapping_btn = None;
            ui.page = match ui.page {
                MenuPage::Main => MenuPage::Hidden,
                MenuPage::Controls | MenuPage::Achievements => MenuPage::Options,
                _ => MenuPage::Main,
            };
            ui.cursor = 0;
            ui.scroll = 0;
        }
        Key::Left | Key::Right if ui.page == MenuPage::Options => {
            let level = match ui.cursor {
                3 => Some(&mut cfg.volume),
                6 => Some(&mut cfg.music_volume),
                7 => Some(&mut cfg.effects_volume),
                _ => None,
            };
            if let Some(value) = level {
                *value = if key == Key::Left { value.saturating_sub(5) }
                         else { value.saturating_add(5) }.min(100);
                cfg.save(cfg_path);
            }
        }
        Key::S if ui.page == MenuPage::SaveStates && ui.cursor < 5 => {
            let p = slot_path(ui.cursor);
            match save_state(sys, &p) {
                Ok(()) => {
                    ui.quick_slot = ui.cursor;
                    refresh_slot_info(ui);
                    ui.push_toast(Toast::new(
                        s.qs_header.into(),
                        format!("{}: {} {}", s.qs_saved, s.slot_word, ui.cursor + 1),
                        format!("{} {}", s.frame_word, sys.frame_count),
                        None,
                    ));
                }
                Err(e) => {
                    ui.push_toast(Toast::new(s.qs_header.into(), "Error".into(), e, None));
                }
            }
        }
        Key::Enter | Key::Space => match ui.page {
            MenuPage::Main => {
                let exit_idx = if ui.cheats_unlocked { 5 } else { 4 };
                match ui.cursor {
                    0 => ui.page = MenuPage::Hidden,
                    1 => {
                        refresh_slot_info(ui);
                        ui.page = MenuPage::SaveStates;
                        ui.cursor = 0;
                        ui.scroll = 0;
                    }
                    2 => {
                        ui.page = MenuPage::Options;
                        ui.cursor = 0;
                        ui.scroll = 0;
                    }
                    3 => {
                        ui.page = MenuPage::Language;
                        ui.cursor = 0;
                        ui.scroll = 0;
                    }
                    4 if ui.cheats_unlocked => {
                        ui.page = MenuPage::Cheats;
                        ui.cursor = 0;
                        ui.scroll = 0;
                    }
                    x if x == exit_idx => *quit_requested = true,
                    _ => {}
                }
            }
            MenuPage::SaveStates => {
                if ui.cursor < 5 {
                    let p = slot_path(ui.cursor);
                    if !p.exists() {
                        ui.push_toast(Toast::new(
                            s.qs_header.into(),
                            format!("{} {}", s.slot_word, ui.cursor + 1),
                            s.slot_empty_err.into(),
                            None,
                        ));
                    } else {
                        match load_state(sys, &p) {
                            Ok(f) => {
                                ui.quick_slot = ui.cursor;
                                ui.page = MenuPage::Hidden;
                                ui.push_toast(Toast::new(
                                    s.qs_header.into(),
                                    format!("{}: {} {}", s.qs_loaded, s.slot_word, ui.cursor + 1),
                                    format!("{} {f}", s.frame_word),
                                    None,
                                ));
                            }
                            Err(e) => {
                                ui.push_toast(Toast::new(s.qs_header.into(), "Error".into(), e, None));
                            }
                        }
                    }
                } else {
                    ui.page = MenuPage::Main;
                    ui.cursor = 0;
                    ui.scroll = 0;
                }
            }
            MenuPage::Options => match ui.cursor {
                0 => {
                    ui.page = MenuPage::Controls;
                    ui.cursor = 0;
                    ui.scroll = 0;
                }
                1 => {
                    cfg.scale = cfg.scale.next();
                    cfg.save(cfg_path);
                }
                2 => {
                    cfg.smoothing = cfg.smoothing.next();
                    cfg.save(cfg_path);
                }
                3 => {
                    cfg.muted = !cfg.muted;
                    cfg.save(cfg_path);
                }
                4 => {
                    ui.page = MenuPage::Achievements;
                    ui.cursor = 0;
                    ui.scroll = 0;
                }
                5 => {
                    cfg.arranged_music = !cfg.arranged_music;
                    cfg.save(cfg_path);
                }
                6 | 7 => (),
                _ => {
                    ui.page = MenuPage::Main;
                    ui.cursor = 0;
                    ui.scroll = 0;
                }
            },
            MenuPage::Controls => match ui.cursor {
                0..=11 => ui.remapping_btn = Some(ui.cursor),
                12 => {
                    cfg.mouse_menu = !cfg.mouse_menu;
                    cfg.save(cfg_path);
                }
                13 => {
                    cfg.gamepad_enabled = !cfg.gamepad_enabled;
                    cfg.save(cfg_path);
                }
                _ => {
                    ui.page = MenuPage::Options;
                    ui.cursor = 0;
                    ui.scroll = 0;
                }
            },
            MenuPage::Language => {
                let new_lang = match ui.cursor {
                    0 => Some(Language::English),
                    1 => Some(Language::Russian),
                    2 => Some(Language::Ukrainian),
                    3 => Some(Language::RussianChiefNet),
                    _ => None,
                };
                if let Some(l) = new_lang {
                    cfg.language = l;
                    cfg.save(cfg_path);
                    sys.set_loc_language(to_loc_lang(l));
                    if let Ok(new_rom) = load_localized_rom(rom_path, l) {
                        if new_rom.meta.sha256 != sys.bus.rom.meta.sha256 {
                            sys.bus.rom = new_rom;
                        }
                    }
                } else {
                    ui.page = MenuPage::Main;
                    ui.cursor = 0;
                    ui.scroll = 0;
                }
            }
            MenuPage::Achievements => match ui.cursor {
                0 => ui.editing_field = Some(0),
                1 => ui.editing_field = Some(1),
                2 => {
                    cfg.ra_hardcore = !cfg.ra_hardcore;
                    cfg.save(cfg_path);
                }
                3 => {
                    if !cfg.ra_username.is_empty() && !ui.ra_pass_input.is_empty() {
                        ra.login(cfg.ra_username.clone(), ui.ra_pass_input.clone());
                    } else if !cfg.ra_username.is_empty() && !cfg.ra_token.is_empty() {
                        ra.connect_token(cfg.ra_username.clone(), cfg.ra_token.clone());
                    } else {
                        ra.status_text = s.ra_status_offline.into();
                    }
                }
                4 => {
                    ui.push_toast(Toast::new(
                        s.ra_toast_header.into(),
                        "Wings of Bahamut".into(),
                        "Complete the opening chapter and join Byuu's squad.".into(),
                        Some(10),
                    ));
                }
                _ => {
                    ui.page = MenuPage::Options;
                    ui.cursor = 0;
                    ui.scroll = 0;
                }
            },
            MenuPage::Cheats => match ui.cursor {
                0 => { cfg.cheat_inf_gold = !cfg.cheat_inf_gold; cfg.save(cfg_path); }
                1 => { cfg.cheat_byuu_hp = !cfg.cheat_byuu_hp; cfg.save(cfg_path); }
                2 => { cfg.cheat_byuu_mp = !cfg.cheat_byuu_mp; cfg.save(cfg_path); }
                3 => { cfg.cheat_byuu_exp = !cfg.cheat_byuu_exp; cfg.save(cfg_path); }
                4 => { cfg.cheat_dragon_hp = !cfg.cheat_dragon_hp; cfg.save(cfg_path); }
                5 => { cfg.cheat_dragon_exp = !cfg.cheat_dragon_exp; cfg.save(cfg_path); }
                6 => {
                    cfg.cheat_turbo_2x = !cfg.cheat_turbo_2x;
                    if cfg.cheat_turbo_2x { cfg.cheat_turbo_4x = false; cfg.cheat_slow_mo = false; }
                    cfg.save(cfg_path);
                }
                7 => {
                    cfg.cheat_turbo_4x = !cfg.cheat_turbo_4x;
                    if cfg.cheat_turbo_4x { cfg.cheat_turbo_2x = false; cfg.cheat_slow_mo = false; }
                    cfg.save(cfg_path);
                }
                8 => {
                    cfg.cheat_slow_mo = !cfg.cheat_slow_mo;
                    if cfg.cheat_slow_mo { cfg.cheat_turbo_2x = false; cfg.cheat_turbo_4x = false; }
                    cfg.save(cfg_path);
                }
                _ => {
                    ui.page = MenuPage::Main;
                    ui.cursor = 0;
                    ui.scroll = 0;
                }
            },
            MenuPage::Hidden => {}
        },
        _ => {}
    }
}

#[cfg(target_os = "windows")]
fn read_windows_clipboard() -> Option<String> {
    const CF_UNICODETEXT: u32 = 13;
    extern "system" {
        fn OpenClipboard(hwnd: *mut std::ffi::c_void) -> i32;
        fn CloseClipboard() -> i32;
        fn GetClipboardData(fmt: u32) -> *mut std::ffi::c_void;
        fn GlobalLock(hmem: *mut std::ffi::c_void) -> *const u16;
        fn GlobalUnlock(hmem: *mut std::ffi::c_void) -> i32;
    }
    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return None;
        }
        let h = GetClipboardData(CF_UNICODETEXT);
        let result = if !h.is_null() {
            let ptr = GlobalLock(h);
            if !ptr.is_null() {
                let mut len = 0usize;
                while *ptr.add(len) != 0 && len < 256 {
                    len += 1;
                }
                let slice = std::slice::from_raw_parts(ptr, len);
                let s = String::from_utf16_lossy(slice);
                GlobalUnlock(h);
                Some(s)
            } else {
                None
            }
        } else {
            None
        };
        CloseClipboard();
        result
    }
}

#[cfg(not(target_os = "windows"))]
fn read_windows_clipboard() -> Option<String> {
    None
}

fn slot_path(idx: usize) -> PathBuf {
    PathBuf::from(format!("saves/slot_{}.blss", idx + 1))
}

fn refresh_slot_info(ui: &mut UiState) {
    for i in 0..5 {
        ui.slots[i] = inspect_slot(&slot_path(i));
    }
}

fn poll_keyboard(w: &Window, keys: &KeyBindings) -> u16 {
    let down = |name: &str| name_to_key(name).map(|k| w.is_key_down(k)).unwrap_or(false);
    let mut b = 0u16;
    if down(&keys.up) { b |= BTN_UP; }
    if down(&keys.down) { b |= BTN_DOWN; }
    if down(&keys.left) { b |= BTN_LEFT; }
    if down(&keys.right) { b |= BTN_RIGHT; }
    if down(&keys.a) { b |= BTN_A; }
    if down(&keys.b) { b |= BTN_B; }
    if down(&keys.x) { b |= BTN_X; }
    if down(&keys.y) { b |= BTN_Y; }
    if down(&keys.l) { b |= BTN_L; }
    if down(&keys.r) { b |= BTN_R; }
    if down(&keys.start) { b |= BTN_START; }
    if down(&keys.select) { b |= BTN_SELECT; }
    b
}

fn init_audio_stream(
    queue: Arc<Mutex<VecDeque<f32>>>,
    vol_bits: Arc<AtomicU32>,
) -> Option<cpal::Stream> {
    let host = cpal::default_host();
    let device = host.default_output_device()?;
    let config = device.default_output_config().ok()?;
    let channels = config.channels() as usize;
    let stream_cfg: cpal::StreamConfig = config.into();
    let out_rate = stream_cfg.sample_rate.0 as f64;
    let ratio = 32000.0 / out_rate.max(1.0);
    let mut phase = 0.0f64;
    let mut last_l = 0.0f32;
    let mut last_r = 0.0f32;

    let stream = device
        .build_output_stream(
            &stream_cfg,
            move |data: &mut [f32], _| {
                let vol = f32::from_bits(vol_bits.load(Ordering::Relaxed));
                let mut q = queue.lock().unwrap();
                for frame in data.chunks_mut(channels) {
                    phase += ratio;
                    while phase >= 1.0 {
                        phase -= 1.0;
                        if q.len() >= 2 {
                            last_l = q.pop_front().unwrap_or(0.0);
                            last_r = q.pop_front().unwrap_or(0.0);
                        } else {
                            last_l *= 0.95;
                            last_r *= 0.95;
                        }
                    }
                    if channels >= 2 {
                        frame[0] = last_l * vol;
                        frame[1] = last_r * vol;
                    } else if channels == 1 {
                        frame[0] = (last_l + last_r) * 0.5 * vol;
                    }
                }
            },
            |err| eprintln!("[audio] stream error: {err}"),
            None,
        )
        .ok()?;
    stream.play().ok()?;
    Some(stream)
}

fn save_sram_if_dirty(sys: &mut SnesSystem, path: &Path) {
    if sys.bus.sram_dirty && fs::write(path, &sys.bus.sram).is_ok() {
        sys.bus.sram_dirty = false;
    }
}

fn write_ppm(path: &Path, fb: &[u32], w: usize, h: usize) -> std::io::Result<()> {
    let mut out = Vec::with_capacity(32 + w * h * 3);
    out.extend_from_slice(format!("P6\n{w} {h}\n255\n").as_bytes());
    for &px in fb {
        out.push(((px >> 16) & 0xFF) as u8);
        out.push(((px >> 8) & 0xFF) as u8);
        out.push((px & 0xFF) as u8);
    }
    fs::write(path, out)
}

fn write_seeds(path: &Path, seeds: &std::collections::HashSet<(u32, u8)>) {
    let mut list: Vec<(u32, u8)> = seeds.iter().copied().collect();
    list.sort_unstable();
    let sf = SeedFile { seeds: list };
    if let Ok(json) = serde_json::to_string_pretty(&sf) {
        let _ = fs::write(path, json);
    }
}
