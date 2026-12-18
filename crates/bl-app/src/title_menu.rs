//! The three DeJap labels are OBJ tiles, not script strings. Only replace
//! the composited menu region. Game input, OAM, VRAM and saves stay native.
use bl_runtime::{font::glyph_8x8, loc::LocalizationEngine, ppu::Ppu};
use std::borrow::Cow;

fn selection(ppu: &Ppu) -> Option<usize> {
    if ppu.bgmode & 7 != 7 || ppu.obsel != 0x63 || ppu.tm & 16 == 0 {
        return None;
    }
    let objects = &ppu.oam[..512];
    let mut rows = 0;
    let mut cursor = None;
    for sprite in objects.chunks_exact(4) {
        match sprite {
            [112, 144, 204, 53 | 55] => rows |= 1,
            [112, 160, 224, 53 | 55] => rows |= 2,
            [112, 176, 228, 53 | 55] => rows |= 4,
            [102, y @ (142 | 158 | 174), 0, 48] => cursor = Some((y - 142) as usize / 16),
            _ => (),
        }
    }
    if rows == 7 { cursor } else { None }
}

pub fn localize<'a>(mut frame: Cow<'a, [u32]>, ppu: &Ppu, loc: &LocalizationEngine) -> Cow<'a, [u32]> {
    let Some(active) = selection(ppu) else { return frame; };
    let labels = ["NEW PLAY", "DATA LOAD", "TEMPORALLY PLAY"].map(|key| loc.lookup(key));
    let [Some(new_game), Some(load), Some(resume)] = labels else { return frame; };
    let labels = [new_game, load, resume];
    if labels.iter().any(|s| s.is_empty() || s.chars().count() > 16) { return frame; }
    if ppu.inidisp & 0x80 != 0 { return frame; }
    let brightness = u32::from(ppu.inidisp & 15);
    let tone = |rgb: u32| {
        let scale = |shift: u32| (((rgb >> shift) & 255) * brightness / 15) << shift;
        scale(16) | scale(8) | scale(0)
    };
    let out = frame.to_mut();
    use bl_runtime::theme::*;
    panel(out,256,50,138,156,56);
    for y in 142+active*16..156+active*16 {out[y*256+53..y*256+203].fill(ACTIVE);}
    arrow(out,256,61,145+active*16);
    for y in 138..194 {
        for pixel in &mut out[y*256+50..y*256+206] {*pixel=tone(*pixel);}
    }
    for (row, label) in labels.iter().enumerate() {
        let y = 145+row*16;
        let gold=tone(GOLD);
        for (i,ch) in label.chars().enumerate() {
            for (dy,bits) in glyph_8x8(ch).iter().enumerate() {
                for dx in 0..8 {
                    if bits & (128>>dx) != 0 {
                        let p = (y+dy)*256+73+8*i+dx;
                        out[p+257] = tone(0x080a20);
                        out[p] = if row==active {gold} else {tone(WHITE)};
                    }
                }
            }
        }
    }
    frame
}
