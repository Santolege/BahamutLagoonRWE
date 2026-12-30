use crate::config::{AppConfig, SmoothingMode};
use crate::font::glyph_8x8;
use crate::i18n::{smoothing_label, tr};
use bl_runtime::ppu::{SCREEN_HEIGHT, SCREEN_WIDTH};
use bl_runtime::savestate::SlotInfo;

pub const UI_W: usize = 512;
pub const UI_H: usize = 448;
pub const VISIBLE_ROWS: usize = 9;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuPage {
    Hidden,
    Main,
    SaveStates,
    Options,
    Controls,
    Language,
    Achievements,
    Cheats,
}

#[derive(Debug, Clone)]
pub struct Toast {
    pub header: String,
    pub title: String,
    pub description: String,
    pub points: Option<u32>,
    pub frames_left: u32,
    pub total_frames: u32,
}

impl Toast {
    pub fn new(header: String, title: String, description: String, points: Option<u32>) -> Self {
        Self {
            header,
            title,
            description,
            points,
            frames_left: 240,
            total_frames: 240,
        }
    }
}

pub struct UiState {
    pub page: MenuPage,
    pub cursor: usize,
    pub scroll: usize,
    pub song:Option<u8>,
    pub quick_slot: usize, // 0..5 for F5/F6/F7
    pub cheats_unlocked: bool,
    pub secret_buf: String,
    pub ra_pass_input: String,
    pub editing_field: Option<usize>,
    pub remapping_btn: Option<usize>,
    pub toasts: Vec<Toast>,
    pub startup_hint_frames: u32,
    pub slots: [SlotInfo; 5],
}

impl UiState {
    pub fn new() -> Self {
        Self {
            page: MenuPage::Hidden,
            cursor: 0,
            scroll: 0,
            song:None,
            quick_slot: 0,
            cheats_unlocked: false,
            secret_buf: String::new(),
            ra_pass_input: String::new(),
            editing_field: None,
            remapping_btn: None,
            toasts: Vec::new(),
            startup_hint_frames: 240,
            slots: std::array::from_fn(|_| SlotInfo {
                exists: false,
                frame_count: 0,
                timestamp_unix: 0,
            }),
        }
    }

    pub fn push_toast(&mut self, toast: Toast) {
        self.toasts.push(toast);
    }

    pub fn feed_secret_char(&mut self, ch: char, cfg: &AppConfig) {
        if self.cheats_unlocked {
            return;
        }
        self.secret_buf.push(ch.to_ascii_lowercase());
        if self.secret_buf.len() > 16 {
            let drain = self.secret_buf.len() - 16;
            self.secret_buf.drain(..drain);
        }
        if self.secret_buf.ends_with("dragonhere") {
            self.cheats_unlocked = true;
            let s = tr(cfg.language);
            self.push_toast(Toast::new(
                "BAHAMUT LAGOON RWE".into(),
                s.cheat_unlocked_title.into(),
                s.cheat_unlocked_desc.into(),
                None,
            ));
        }
    }

    pub fn tick(&mut self) {
        if self.startup_hint_frames > 0 {
            self.startup_hint_frames -= 1;
        }
        if let Some(t) = self.toasts.first_mut() {
            if t.frames_left > 0 {
                t.frames_left -= 1;
            }
            if t.frames_left == 0 {
                self.toasts.remove(0);
            }
        }
    }

    pub fn menu_item_count(&self) -> usize {
        match self.page {
            MenuPage::Hidden => 0,
            MenuPage::Main => if self.cheats_unlocked { 6 } else { 5 },
            MenuPage::SaveStates => 6,
            MenuPage::Options => 9,
            MenuPage::Controls => 15,
            MenuPage::Language => 5,
            MenuPage::Achievements => 6,
            MenuPage::Cheats => 10,
        }
    }

    pub fn ensure_scroll(&mut self) {
        if self.cursor < self.scroll {
            self.scroll = self.cursor;
        } else if self.cursor >= self.scroll + VISIBLE_ROWS {
            self.scroll = self.cursor + 1 - VISIBLE_ROWS;
        }
    }
}

pub fn blit_game_to_ui(src: &[u32], dst: &mut [u32], mode: SmoothingMode) {
    match mode {
        SmoothingMode::Nearest | SmoothingMode::CrtScanlines => {
            let scanline = mode == SmoothingMode::CrtScanlines;
            for y in 0..SCREEN_HEIGHT {
                let row0 = (y * 2) * UI_W;
                let row1 = row0 + UI_W;
                let srow = y * SCREEN_WIDTH;
                for x in 0..SCREEN_WIDTH {
                    let c = src[srow + x];
                    dst[row0 + x * 2] = c;
                    dst[row0 + x * 2 + 1] = c;
                    let c2 = if scanline { darken(c, 190) } else { c };
                    dst[row1 + x * 2] = c2;
                    dst[row1 + x * 2 + 1] = c2;
                }
            }
        }
        SmoothingMode::Bilinear => {
            for y in 0..UI_H {
                let sy = (y / 2).min(SCREEN_HEIGHT - 1);
                let sy1 = (sy + 1).min(SCREEN_HEIGHT - 1);
                let fy = (y & 1) as u32;
                for x in 0..UI_W {
                    let sx = (x / 2).min(SCREEN_WIDTH - 1);
                    let sx1 = (sx + 1).min(SCREEN_WIDTH - 1);
                    let fx = (x & 1) as u32;
                    let c00 = src[sy * SCREEN_WIDTH + sx];
                    let c10 = src[sy * SCREEN_WIDTH + sx1];
                    let c01 = src[sy1 * SCREEN_WIDTH + sx];
                    let c11 = src[sy1 * SCREEN_WIDTH + sx1];
                    let top = if fx == 0 { c00 } else { blend50(c00, c10) };
                    let bot = if fx == 0 { c01 } else { blend50(c01, c11) };
                    dst[y * UI_W + x] = if fy == 0 { top } else { blend50(top, bot) };
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn render_overlay(
    buf: &mut [u32],
    ui: &UiState,
    cfg: &AppConfig,
    ra_connected: bool,
    ra_status: &str,
    ra_unlocked: usize,
    ra_total: usize,
) {
    if ui.page == MenuPage::Hidden {
        if ui.startup_hint_frames > 0 {
            let s = tr(cfg.language);
            let box_w = (s.hint_open_menu.chars().count() * 8 + 20).min(UI_W - 20);
            draw_rpg_box(buf, 10, 412, box_w, 26);
            draw_text(buf, 20, 421, s.hint_open_menu, 0x00D8_E8FF, 1);
        }
    } else {
        for px in buf.iter_mut() {
            *px = darken(*px, 110);
        }
        render_menu(buf, ui, cfg, ra_connected, ra_status, ra_unlocked, ra_total);
    }

    if let Some(toast) = ui.toasts.first() {
        render_toast(buf, toast, tr(cfg.language).ra_points);
    }
}

fn render_menu(
    buf: &mut [u32],
    ui: &UiState,
    cfg: &AppConfig,
    ra_connected: bool,
    ra_status: &str,
    ra_unlocked: usize,
    ra_total: usize,
) {
    let s = tr(cfg.language);

    // Top title bar (100% localized!)
    draw_rpg_box(buf, 20, 14, 472, 42);
    draw_text_centered(buf, 20, 472, 23, s.title_banner, bl_runtime::theme::GOLD, 1);
    draw_text_centered(
        buf,
        20,
        472,
        38,
        &format!(
            "{}: {} | RA #2257: {}",
            s.top_lang_label,
            cfg.language.display_name(),
            if ra_connected { s.top_online } else { s.top_offline }
        ),
        0x00A8_D4FF,
        1,
    );

    draw_rpg_box(buf, 24, 66, 464, 316);

    let mut rows: Vec<String> = Vec::new();
    let mut footer = String::new();

    match ui.page {
        MenuPage::Main => {
            rows.push(s.menu_resume.into());
            rows.push(s.menu_savestates.into());
            rows.push(s.menu_options.into());
            rows.push(format!("{}: {}", s.menu_language, cfg.language.display_name()));
            if ui.cheats_unlocked {
                rows.push(s.menu_cheats.into());
            }
            rows.push(s.menu_exit.into());
            footer = s.footer_main.into();
        }
        MenuPage::SaveStates => {
            for i in 0..5 {
                let slot = &ui.slots[i];
                let star = if i == ui.quick_slot { "*" } else { " " };
                if slot.exists {
                    rows.push(format!(
                        "{}{} {}  [{} {}]",
                        star,
                        s.slot_word,
                        i + 1,
                        s.frame_word,
                        slot.frame_count
                    ));
                } else {
                    rows.push(format!("{}{} {}  [{}]", star, s.slot_word, i + 1, s.slot_empty));
                }
            }
            rows.push(s.back.into());
            footer = s.slot_save_hint.into();
        }
        MenuPage::Options => {
            rows.push(s.opt_controls.into());
            rows.push(format!("{}: {}", s.opt_resolution, cfg.scale.label()));
            rows.push(format!(
                "{}: {}",
                s.opt_smoothing,
                smoothing_label(cfg.language, cfg.smoothing)
            ));
            rows.push(format!(
                "{}: {}% {}",
                s.opt_volume,
                cfg.volume,
                if cfg.muted { match cfg.language {
                    crate::config::Language::English => "[MUTE]",
                    crate::config::Language::Ukrainian => "[Без звуку]",
                    _ => "[Без звука]",
                }} else { "" }
            ));
            rows.push(s.opt_achievements.into());
            use crate::config::Language::*;
            rows.push(match (cfg.language,cfg.arranged_music) {
                (English,false)=>"Music: Original",
                (English,true)=>"Music: Arrangements (WAV)",
                (Ukrainian,false)=>"Музика: Оригінал",
                (Ukrainian,true)=>"Музика: Аранжування (WAV)",
                (_,false)=>"Музыка: Оригинал",
                (_,true)=>"Музыка: Аранжировки (WAV)",
            }.into());
            rows.push(s.back.into());
            let (music, effects, hint) = match cfg.language {
                English => ("Music volume", "Effects volume", "Left / Right   Change volume"),
                Ukrainian => ("Гучність музики", "Гучність ефектів", "Ліворуч / Праворуч   Змінити гучність"),
                _ => ("Громкость музыки", "Громкость эффектов", "Влево / Вправо   Изменить громкость"),
            };
            rows.insert(6, format!("{music}: {}%", cfg.music_volume));
            rows.insert(7, format!("{effects}: {}%", cfg.effects_volume));
            footer = match (ui.cursor,ui.song) {
                (6 | 7, _) => hint.to_owned(),
                (5,Some(id))=>format!("assets/music/track-{id:02X}.wav"),
                _=>s.footer_options.into(),
            };
        }
        MenuPage::Controls => {
            for idx in 0..12 {
                let (btn_name, key_name) = cfg.keys.get_by_index(idx);
                if ui.remapping_btn == Some(idx) {
                    rows.push(format!("{} {:<6}: {}", s.ctrl_btn_prefix, btn_name, s.ctrl_press_key));
                } else {
                    rows.push(format!("{} {:<6}: {}", s.ctrl_btn_prefix, btn_name, key_name));
                }
            }
            rows.push(format!(
                "{}: {}",
                s.ctrl_mouse,
                if cfg.mouse_menu { s.on } else { s.off }
            ));
            rows.push(format!(
                "{}: {}",
                s.ctrl_gamepad,
                if cfg.gamepad_enabled { s.on } else { s.off }
            ));
            rows.push(s.back.into());
            footer = s.footer_controls.into();
        }
        MenuPage::Language => {
            rows.push(format!(
                "{} English",
                if cfg.language == crate::config::Language::English { "[*]" } else { "[ ]" }
            ));
            rows.push(format!(
                "{} Русский (RWE)",
                if cfg.language == crate::config::Language::Russian { "[*]" } else { "[ ]" }
            ));
            rows.push(format!(
                "{} Українська (RWE)",
                if cfg.language == crate::config::Language::Ukrainian { "[*]" } else { "[ ]" }
            ));
            rows.push(format!(
                "{} Русский (Chief-Net)",
                if cfg.language == crate::config::Language::RussianChiefNet { "[*]" } else { "[ ]" }
            ));
            rows.push(s.back.into());
            footer = if cfg.language == crate::config::Language::RussianChiefNet {
                s.footer_lang_chiefnet.into()
            } else {
                s.footer_lang_rwe.into()
            };
        }
        MenuPage::Achievements => {
            let u_edit = if ui.editing_field == Some(0) { "_" } else { "" };
            let p_edit = if ui.editing_field == Some(1) { "_" } else { "" };
            let masked_pass = "*".repeat(ui.ra_pass_input.len().min(20));
            rows.push(format!("{}: {}{}", s.ra_user, cfg.ra_username, u_edit));
            rows.push(format!("{}: {}{}", s.ra_pass, masked_pass, p_edit));
            rows.push(format!(
                "{}: {}",
                s.ra_hardcore,
                if cfg.ra_hardcore { s.on } else { s.off }
            ));
            rows.push(s.ra_connect.into());
            rows.push(s.ra_test_toast.into());
            rows.push(s.back.into());
            footer = if ui.editing_field.is_some() {
                s.ra_edit_hint.into()
            } else if ra_connected {
                format!("{}: {ra_unlocked}/{ra_total}", s.ra_status_connected)
            } else if !ra_status.is_empty() {
                crate::i18n::ra_message(cfg.language, ra_status)
            } else {
                s.ra_status_offline.into()
            };
        }
        MenuPage::Cheats => {
            let on_off = |b: bool| if b { s.on } else { s.off };
            rows.push(format!("{}: {}", s.cheat_inf_gold, on_off(cfg.cheat_inf_gold)));
            rows.push(format!("{}: {}", s.cheat_byuu_hp, on_off(cfg.cheat_byuu_hp)));
            rows.push(format!("{}: {}", s.cheat_byuu_mp, on_off(cfg.cheat_byuu_mp)));
            rows.push(format!("{}: {}", s.cheat_byuu_exp, on_off(cfg.cheat_byuu_exp)));
            rows.push(format!("{}: {}", s.cheat_dragon_hp, on_off(cfg.cheat_dragon_hp)));
            rows.push(format!("{}: {}", s.cheat_dragon_exp, on_off(cfg.cheat_dragon_exp)));
            rows.push(format!("{}: {}", s.cheat_turbo2, on_off(cfg.cheat_turbo_2x)));
            rows.push(format!("{}: {}", s.cheat_turbo4, on_off(cfg.cheat_turbo_4x)));
            rows.push(format!("{}: {}", s.cheat_slowmo, on_off(cfg.cheat_slow_mo)));
            rows.push(s.back.into());
            footer = s.footer_cheats.into();
        }
        MenuPage::Hidden => {}
    }

    let start_y = 82usize;
    let row_h = 31usize;
    let end = (ui.scroll + VISIBLE_ROWS).min(rows.len());
    for (vis_idx, idx) in (ui.scroll..end).enumerate() {
        let y = start_y + vis_idx * row_h;
        let selected = idx == ui.cursor;
        if selected {
            fill_rect(buf, 36, y - 5, 440, 22, bl_runtime::theme::ACTIVE);
            bl_runtime::theme::arrow(buf,UI_W,46,y);
        }
        let color = if selected { bl_runtime::theme::GOLD } else { bl_runtime::theme::WHITE };
        let clipped = clip_chars(&rows[idx], 50);
        draw_text(buf, 62, y, &clipped, color, 1);
    }

    if rows.len() > VISIBLE_ROWS {
        let ind = format!("{}/{}", ui.cursor + 1, rows.len());
        draw_text(buf, 434, 364, &ind, 0x0090_B8E8, 1);
    }

    draw_rpg_box(buf, 24, 390, 464, 44);
    let lines = wrap_text(&footer, 54, 2);
    if lines.len() == 1 {
        draw_text_centered(buf, 24, 464, 408, &lines[0], 0x00B8_DCFF, 1);
    } else {
        draw_text_centered(buf, 24, 464, 400, &lines[0], 0x00B8_DCFF, 1);
        draw_text_centered(buf, 24, 464, 414, &lines[1], 0x00B8_DCFF, 1);
    }
}

fn render_toast(buf: &mut [u32], toast: &Toast, unit: &str) {
    let w = 316usize;
    let h = 76usize;
    let elapsed = toast.total_frames.saturating_sub(toast.frames_left);
    let slide_offset: usize = if elapsed < 18 {
        ((18 - elapsed) as usize * (w + 16)) / 18
    } else if toast.frames_left < 18 {
        ((18 - toast.frames_left) as usize * (w + 16)) / 18
    } else {
        0
    };

    let x = (UI_W - w - 8) + slide_offset;
    let y = UI_H - h - 8;
    if x >= UI_W {
        return;
    }

    draw_rpg_box(buf, x, y, w, h);
    fill_rect(buf, x + 10, y + 16, 40, 40, 0x0024_3C88);
    draw_rect_border(buf, x + 10, y + 16, 40, 40, bl_runtime::theme::GOLD);
    draw_trophy_icon(buf, x + 18, y + 24);

    let max_chars = 30;
    draw_text_clipped(buf, x + 58, y + 10, &clip_chars(&toast.header, max_chars), bl_runtime::theme::GOLD, x + w - 8);
    draw_text_clipped(buf, x + 58, y + 24, &clip_chars(&toast.title, max_chars), bl_runtime::theme::WHITE, x + w - 8);

    let body = if let Some(pts) = toast.points {
        format!("+{} {unit} - {}", pts, toast.description)
    } else {
        toast.description.clone()
    };
    let desc_lines = wrap_text(&body, max_chars, 2);
    for (li, line) in desc_lines.iter().enumerate() {
        draw_text_clipped(buf, x + 58, y + 40 + li * 13, line, 0x00A8_DCFF, x + w - 8);
    }
}

fn draw_trophy_icon(buf: &mut [u32], x: usize, y: usize) {
    const ICON: [&str; 12] = [
        "  GGGGGGGG  ",
        " GGGGGGGGGG ",
        "GG GGGGGGGG ",
        "GG GGGGGGGG ",
        " G GGGGGGG  ",
        "   GGGGGG   ",
        "    GGGG    ",
        "     GG     ",
        "     GG     ",
        "   GGGGGG   ",
        "  GGGGGGGG  ",
        " GGGGGGGGGG ",
    ];
    for (ry, row) in ICON.iter().enumerate() {
        for (rx, ch) in row.chars().enumerate() {
            if ch == 'G' {
                put_px(buf, x + rx * 2, y + ry * 2, bl_runtime::theme::GOLD);
                put_px(buf, x + rx * 2 + 1, y + ry * 2, 0x00F0_B429);
                put_px(buf, x + rx * 2, y + ry * 2 + 1, 0x00D9_981E);
                put_px(buf, x + rx * 2 + 1, y + ry * 2 + 1, 0x00FF_E680);
            }
        }
    }
}

fn clip_chars(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars {
        s.to_string()
    } else if max_chars > 3 {
        let mut out: String = s.chars().take(max_chars - 2).collect();
        out.push_str("..");
        out
    } else {
        s.chars().take(max_chars).collect()
    }
}

fn wrap_text(s: &str, max_chars: usize, max_lines: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut cur = String::new();
    for word in s.split_whitespace() {
        let wlen = word.chars().count();
        let clen = cur.chars().count();
        if clen == 0 {
            if wlen <= max_chars {
                cur.push_str(word);
            } else {
                cur.push_str(&clip_chars(word, max_chars));
            }
        } else if clen + 1 + wlen <= max_chars {
            cur.push(' ');
            cur.push_str(word);
        } else {
            lines.push(cur);
            if lines.len() >= max_lines {
                return lines;
            }
            cur = if wlen <= max_chars {
                word.to_string()
            } else {
                clip_chars(word, max_chars)
            };
        }
    }
    if !cur.is_empty() && lines.len() < max_lines {
        lines.push(cur);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

pub fn draw_rpg_box(buf: &mut [u32], x: usize, y: usize, w: usize, h: usize) {
    for dy in 0..h {
        for dx in 0..w {
            let sx = x + dx + 3;
            let sy = y + dy + 3;
            if sx < UI_W && sy < UI_H {
                buf[sy * UI_W + sx] = darken(buf[sy * UI_W + sx], 90);
            }
        }
    }
    bl_runtime::theme::panel(buf,UI_W,x,y,w,h);
}

fn draw_rect_border(buf: &mut [u32], x: usize, y: usize, w: usize, h: usize, col: u32) {
    for dx in 0..w {
        put_px(buf, x + dx, y, col);
        put_px(buf, x + dx, y + h - 1, col);
    }
    for dy in 0..h {
        put_px(buf, x, y + dy, col);
        put_px(buf, x + w - 1, y + dy, col);
    }
}

fn fill_rect(buf: &mut [u32], x: usize, y: usize, w: usize, h: usize, col: u32) {
    for dy in 0..h {
        for dx in 0..w {
            put_px(buf, x + dx, y + dy, col);
        }
    }
}

pub fn draw_text(buf: &mut [u32], x: usize, y: usize, text: &str, color: u32, scale: usize) {
    draw_text_clipped(buf, x, y, text, color, UI_W);
    let _ = scale;
}

fn draw_text_clipped(buf: &mut [u32], x: usize, y: usize, text: &str, color: u32, max_x: usize) {
    let mut cx = x;
    for ch in text.chars() {
        if cx + 8 > max_x {
            break;
        }
        let g = glyph_8x8(ch);
        for (ry, row) in g.iter().enumerate() {
            for rx in 0..8 {
                if (row & (0x80 >> rx)) != 0 {
                    put_px(buf, cx + rx + 1, y + ry + 1, 0x0008_1024);
                    put_px(buf, cx + rx, y + ry, color);
                }
            }
        }
        cx += 8;
    }
}

pub fn draw_text_centered(
    buf: &mut [u32],
    box_x: usize,
    box_w: usize,
    y: usize,
    text: &str,
    color: u32,
    scale: usize,
) {
    let max_chars = (box_w.saturating_sub(16)) / 8;
    let clipped = clip_chars(text, max_chars);
    let tw = clipped.chars().count() * 8 * scale;
    let x = box_x + box_w.saturating_sub(tw) / 2;
    draw_text_clipped(buf, x, y, &clipped, color, box_x + box_w - 6);
}

#[inline]
fn put_px(buf: &mut [u32], x: usize, y: usize, col: u32) {
    if x < UI_W && y < UI_H {
        buf[y * UI_W + x] = col;
    }
}

#[inline]
fn darken(c: u32, factor: u32) -> u32 {
    let r = (((c >> 16) & 0xFF) * factor) >> 8;
    let g = (((c >> 8) & 0xFF) * factor) >> 8;
    let b = ((c & 0xFF) * factor) >> 8;
    (r << 16) | (g << 8) | b
}

#[inline]
fn blend50(a: u32, b: u32) -> u32 {
    let r = (((a >> 16) & 0xFF) + ((b >> 16) & 0xFF)) >> 1;
    let g = (((a >> 8) & 0xFF) + ((b >> 8) & 0xFF)) >> 1;
    let bl = ((a & 0xFF) + (b & 0xFF)) >> 1;
    (r << 16) | (g << 8) | bl
}
