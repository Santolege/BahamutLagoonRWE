use crate::font::glyph_8x8;
use bl_runtime::loc::LocLanguage;
use bl_runtime::ppu::{SCREEN_HEIGHT, SCREEN_WIDTH};
use std::borrow::Cow;

use bl_runtime::{names::{self, EN, RU, UK}, SnesSystem};

const END: [[u8; 7]; 3] = [
    [0xfe, 0xc0, 0xc0, 0xfc, 0xc0, 0xc0, 0xfe],
    [0x00, 0xf8, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc],
    [0x0c, 0x0c, 0x7c, 0xcc, 0xcc, 0xcc, 0x7c],
];

fn visible(frame: &[u32]) -> bool {
    if frame.len() != SCREEN_WIDTH * SCREEN_HEIGHT { return false; }
    let bright = frame[38*256+200] >> 16;
    if bright < 12 { return false; }
    for (i, letter) in END.iter().enumerate() {
        for (y, &bits) in letter.iter().enumerate() {
            let pos = (38 + y) * SCREEN_WIDTH + 200 + i * 8;
            for x in 0..8 {
                if (frame[pos+x] >> 16 > bright/2) != (bits & (128 >> x) != 0) {
                    return false;
                }
            }
        }
    }
    true
}
const BUFFER: usize = 0x9e00;
const A:u16=128;
const B:u16=32768;
const START:u16=4096;

#[derive(Default)]
pub struct Editor {
    active: bool,
    page: usize,
    lower: bool,
    previous: u16,
    cursor: usize,
    text: Vec<u8>,
    limit: usize,
    confirm: usize,
    age: usize,
}

impl Editor {
    fn keys(&self, lang: LocLanguage) -> Vec<char> {
        if self.page==2 {return names::EXTRA.chars().collect();}
        let alphabet = if self.page==1 { EN } else if lang==LocLanguage::RussianRwe { RU } else { UK };
        let mut keys:Vec<_>=alphabet.chars().collect();
        if self.lower { for ch in &mut keys { *ch=ch.to_lowercase().next().unwrap(); } }
        keys.extend(['-', '\'', ' ']);
        keys
    }

    pub fn input(&mut self, sys: &mut SnesSystem, pad:u16) -> u16 {
        let lang=sys.loc.lang;
        let shown=lang!=LocLanguage::Off && sys.bus.rom.is_verified_build()
            && visible(&sys.bus.ppu.framebuffer);
        if !shown {
            self.active=false;
            self.previous=pad;
            return pad;
        }
        let ram=&mut sys.bus.wram;
        if !self.active {
            let data=&ram[BUFFER..BUFFER+8];
            let len=data.iter().position(|&b|b>=0xf0).unwrap_or(8);
            if names::decode(data).is_none() { return pad; }
            *self=Self {active:true, limit:len.max(6), previous:pad, text:data[..len].to_vec(), ..Self::default()};
        }
        self.age+=1;
        let edge=pad & !self.previous;
        self.previous=pad;
        if self.confirm!=0 {
            self.confirm+=1;
            // Original cursor begins on the first tab. Left wraps to End.
            return match self.confirm {
                2..=5 => 512,
                18..=21 => A,
                90.. => {self.confirm=0; 0},
                _ => 0,
            };
        }
        if edge & 64 != 0 { self.lower=!self.lower; }
        if edge & (8192|16|32) != 0 { self.page=(self.page+if edge&32!=0 {2}else{1})%3; self.cursor=4; }
        let keys=self.keys(lang);
        let n=keys.len()+4;
        self.cursor=self.cursor.min(n-1);
        if edge & 256 != 0 { self.cursor=(self.cursor+1)%n; }
        if edge & 512 != 0 { self.cursor=(self.cursor+n-1)%n; }
        if edge & 2048 != 0 {
            if (2..4).contains(&self.cursor){self.cursor-=2;} else if self.cursor<13 {self.cursor=self.page;}
            else {self.cursor-=9;}
        }
        if edge & 1024 != 0 {
            self.cursor=if self.cursor<2 {self.cursor+2} else if self.cursor<4 {4} else if self.cursor+9<n {self.cursor+9} else {3};
        }
        if edge & B != 0 {self.text.pop();}
        if edge & A != 0 {
            match self.cursor {
                0..=2 => {self.page=self.cursor; self.cursor=4;},
                3 => (),
                i if self.text.len()<self.limit => {
                    if let Some(b)=names::encode(keys[i-4]) {self.text.push(b);}
                }
                _=>()
            }
        }
        if (edge & START != 0 || (self.cursor==3 && edge & A!=0))
            && self.text.iter().any(|&b| b!=0xef) && self.age>12 {
            if self.text.len()<=self.limit {
                ram[BUFFER..BUFFER+8].fill(0xfe);
                ram[BUFFER..BUFFER+self.text.len()].copy_from_slice(&self.text);
                if self.text.len()<8 { ram[BUFFER+self.text.len()]=0xff; }
            }
            self.confirm=1;
        }
        0
    }

    pub fn frame<'a>(&self, frame:&'a [u32],lang:LocLanguage)->Cow<'a,[u32]> {
        if lang==LocLanguage::Off || !visible(frame) {return Cow::Borrowed(frame);}
        let uk=lang==LocLanguage::UkrainianRwe;
        use bl_runtime::theme::*;
        let mut f=vec![0x080a20;256*224];
        for (y,h) in [(2,26),(30,128),(160,62)] {panel(&mut f,256,3,y,250,h);}
        let gold=GOLD;
        let white=WHITE;
        let tabs=if uk {["Українська","Англійська","Інше","Готово"]} else {["Русский","Английский","Другое","Готово"]};
        let positions=[(22,40),(146,40),(22,55),(146,55)];
        let (cx,cy)=if self.cursor<4 {positions[self.cursor]} else {let i=self.cursor-4;(16+i%9*27,76+i/9*21)};
        for y in cy-3..cy+11 {
            let w=if self.cursor<4 {106}else{22};
            f[y*256+cx-11..y*256+cx-11+w+2].fill(ACTIVE);
        }
        arrow(&mut f,256,cx-10,cy);
        let mut label=|x:usize,y:usize,t:&str,col:u32|{
            for (i,c) in t.chars().enumerate(){
                for (dy,row) in glyph_8x8(c).iter().enumerate(){
                    for dx in 0..8 {
                        if row&(128>>dx)!=0 {f[(y+dy)*256+x+i*8+dx]=col;}
                    }
                }
            }
        };
        label(10,9,if uk {"Введіть ім'я"} else {"Введите имя"},white);
        let value=names::decode(&self.text).unwrap_or_default();
        label(148,9,&value,gold);
        if self.text.len()<self.limit {label(148+8*self.text.len(),9,"-",white);}
        for (i,t) in tabs.iter().enumerate(){
            let (x,y)=positions[i];
            label(x,y,t,if self.cursor==i {gold} else if i==self.page {white} else {0xaebee0});
        }
        for (i,c) in self.keys(lang).iter().enumerate(){
            let x=16+(i%9)*27;
            let y=76+(i/9)*21;
            label(x,y,&if *c==' ' {"[]".to_string()}else{c.to_string()},if self.cursor==i+4 {gold}else{white});
        }
        label(14,170,if uk {"A Вибрати   B Стерти"}else{"A Выбрать   B Стереть"},white);
        label(14,187,if uk {"X Регістр   Select Вкладка"}else{"X Регистр   Select Вкладка"},white);
        label(14,204,if uk {"Start Підтвердити"}else{"Start Подтвердить"},gold);
        Cow::Owned(f)
    }
}
