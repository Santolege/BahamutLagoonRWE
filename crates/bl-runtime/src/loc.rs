use crate::bus::SnesBus;
use crate::cpu::Cpu65816;
use std::collections::HashMap;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocLanguage {
    Off,
    RussianRwe,
    UkrainianRwe,
}

pub struct LocalizationEngine {
    pub lang: LocLanguage,
    ru_map: HashMap<String, String>,
    uk_map: HashMap<String, String>,
    battle: HashMap<String, [String; 2]>,
    pub dump_strings: bool,
    pub seen_strings: Vec<String>,
}

fn pack_get<'a, V>(map: &'a HashMap<String,V>, key: &str) -> Option<&'a V> {
    use sha2::{Digest, Sha256};
    if map.is_empty() { return None; }
    map.get(key).or_else(|| map.get(&format!("ID:{:X}", Sha256::digest(key.as_bytes()))))
}

impl Default for LocalizationEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl LocalizationEngine {
    pub fn new() -> Self {
        let mut eng = Self {
            lang: LocLanguage::Off,
            ru_map: HashMap::new(),
            uk_map: HashMap::new(),
            battle: HashMap::new(),
            dump_strings: false,
            seen_strings: Vec::new(),
        };
        // Language packs belong to the player's installation, not the binary.
        for (name, ru) in [("ru_draft.json", true), ("uk_draft.json", false)] {
            for path in Self::locale_candidates(name) { eng.load_json_overrides(&path, ru); }
        }
        for (name, ru) in [("ru_rwe.json", true), ("uk_rwe.json", false)] {
            for path in Self::locale_candidates(name) { eng.load_json_overrides(&path, ru); }
        }
        for path in Self::locale_candidates("battle_rwe.json") {
            if let Ok(text) = fs::read_to_string(path) { eng.load_battle_json_str(&text); }
        }
        eng.seed_builtin_translations();
        eng
    }

    fn locale_candidates(file: &str) -> Vec<std::path::PathBuf> {
        let mut out = vec![Path::new("assets/locales").join(file)];
        #[cfg(test)]
        out.insert(0, Path::new(env!("CARGO_MANIFEST_DIR")).join("../../portable/assets/locales").join(file));
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                out.push(dir.join("assets/locales").join(file));

            }
        }
        out
    }

    fn dialogue_name<'a>(&'a self, slot: u8, name: &'a str) -> &'a str {
        match (slot, name, self.lang) {
            (_, _, LocLanguage::Off) => name,
            (0, "BYU" | "BYUU", LocLanguage::RussianRwe) => "Бью",
            (0, "BYU" | "BYUU", LocLanguage::UkrainianRwe) => "Б'ю",
            (1, "YOYO", _) => "Йойо",
            (2..=8, _, _) if DRAGON_NAMES[usize::from(slot - 2)] == name => {
                self.lookup(name).unwrap_or(name)
            }
            _ => name,
        }
    }

    pub fn lookup(&self, key: &str) -> Option<&str> {
        match self.lang {
            LocLanguage::Off => None,
            LocLanguage::RussianRwe => pack_get(&self.ru_map, key).map(String::as_str),
            LocLanguage::UkrainianRwe => pack_get(&self.uk_map, key).map(String::as_str),
        }
    }

    // The script hardcodes the ship name, sometimes on a different line
    // from the English mention. Use the translated line to detect it.
    fn ship_line(&self, key: &str, text: &str, slot: &[u8]) -> Option<String> {
        if !text.contains("Фаренгейт") {
            return None;
        }
        let decoded = crate::names::decode(slot)?;
        let name = decoded.trim();
        if name.is_empty() || name == "FARENEIT" {
            return None;
        }
        // Keep player names verbatim. Inflected forms use a generic noun.
        Some(match self.lookup(&format!("{key} {{SHIP}}")) {
            Some(template) => template.replace("{SHIP}", name),
            None => text.replace("Фаренгейт", name),
        })
    }

    pub fn load_json_str(&mut self, text: &str, is_ru: bool) {
        if let Ok(map) = serde_json::from_str::<HashMap<String, String>>(text.trim_start_matches('\u{feff}')) {
            let target = if is_ru { &mut self.ru_map } else { &mut self.uk_map };
            for (k, v) in map {
                target.insert(k.trim().to_uppercase(), v);
            }
        }
    }

    pub fn load_json_overrides(&mut self, path: &Path, is_ru: bool) {
        if let Ok(text) = fs::read_to_string(path) {
            self.load_json_str(&text, is_ru);
        }
    }

    /// Load an optional local pack of source lookup keys to [Russian, Ukrainian].
    pub fn load_battle_json_str(&mut self, text: &str) {
        if let Ok(map) = serde_json::from_str::<HashMap<String, [String; 2]>>(text.trim_start_matches('\u{feff}')) {
            self.battle.extend(map.into_iter().map(|(k,v)| (k.trim().to_uppercase(),v)));
        }
    }

    fn add_pair(&mut self, en: &str, ru: &str, uk: &str) {
        let key = en.trim().to_uppercase();
        if pack_get(&self.ru_map, &key).is_none() { self.ru_map.insert(key.clone(), ru.to_string()); }
        if pack_get(&self.uk_map, &key).is_none() { self.uk_map.insert(key, uk.to_string()); }
    }

    fn seed_builtin_translations(&mut self) {
        // Opening & Ending Credits Roles (verified at $7F:A48C..)
        self.add_pair("DIRECTOR", "РЕЖИССЁР", "РЕЖИСЕР");
        self.add_pair("PRODUCER", "ПРОДЮСЕР", "ПРОДЮСЕР");
        self.add_pair("EXECUTIVE PRODUCER", "ИСПОЛНИТЕЛЬНЫЙ ПРОДЮСЕР", "ВИКОНАВЧИЙ ПРОДЮСЕР");
        self.add_pair("MAIN PROGRAMMER", "ГЛАВНЫЙ ПРОГРАММИСТ", "ГОЛОВНИЙ ПРОГРАМІСТ");
        self.add_pair("STORY EVENT PLANNER", "ПОСТАНОВКА СЮЖЕТНЫХ СЦЕН", "ПОСТАНОВКА СЮЖЕТНИХ СЦЕН");
        self.add_pair("SIMULATION PLANNER", "ДИЗАЙН ТАКТИЧЕСКОЙ ЧАСТИ", "ДИЗАЙН ТАКТИЧНОЇ ЧАСТИНИ");
        self.add_pair("SIMULATION DIRECTOR", "РУКОВОДИТЕЛЬ СИМУЛЯЦИИ", "КЕРІВНИК СИМУЛЯЦІЇ");
        self.add_pair("EFFECT PROGRAMMER", "ПРОГРАММИСТ ЭФФЕКТОВ", "ПРОГРАМІСТ ЕФЕКТІВ");
        self.add_pair("FIELD PLANNER", "ДИЗАЙН ЛОКАЦИЙ", "ДИЗАЙН ЛОКАЦІЙ");
        self.add_pair("FIELD PROGRAM", "ПРОГРАММИРОВАНИЕ ПОЛЯ", "ПРОГРАМУВАННЯ ПОЛЯ");
        self.add_pair("BATTLE PLANNER", "ДИЗАЙН БОЕВОЙ СИСТЕМЫ", "ДИЗАЙН БОЙОВОЇ СИСТЕМИ");
        self.add_pair("BATTLE PROGRAMMER", "ПРОГРАММИСТ БОЁВ", "ПРОГРАМІСТ БОЇВ");
        self.add_pair("OBJECT GRAPHIC DESIGNER", "ХУДОЖНИК ОБЪЕКТОВ", "ХУДОЖНИК ОБ'ЄКТІВ");
        self.add_pair("EFFECT GRAPHIC DESIGNER", "ХУДОЖНИК ЭФФЕКТОВ", "ХУДОЖНИК ЕФЕКТІВ");
        self.add_pair("FIELD GRAPHIC DESIGNER", "ХУДОЖНИК ЛОКАЦИЙ", "ХУДОЖНИК ЛОКАЦІЙ");
        self.add_pair("BATTLE GRAPHIC DESIGNER", "ХУДОЖНИК БОЕВЫХ СЦЕН", "ХУДОЖНИК БОЙОВИХ СЦЕН");
        self.add_pair("CHARACTER DESIGN", "ДИЗАЙН ПЕРСОНАЖЕЙ", "ДИЗАЙН ПЕРСОНАЖІВ");
        self.add_pair("ART DIRECTOR", "АРТ-ДИРЕКТОР", "АРТ-ДИРЕКТОР");
        self.add_pair("MUSIC", "КОМПОЗИТОР", "КОМПОЗИТОР");
        self.add_pair("MUSIC COMPOSER", "КОМПОЗИТОР", "КОМПОЗИТОР");
        self.add_pair("SOUND PROGRAMMER", "ПРОГРАММИСТ ЗВУКА", "ПРОГРАМІСТ ЗВУКУ");
        self.add_pair("SOUND EFFECT", "ЗВУКОВЫЕ ЭФФЕКТЫ", "ЗВУКОВІ ЕФЕКТИ");
        self.add_pair("SOUND EFFECTS", "ЗВУКОВЫЕ ЭФФЕКТЫ", "ЗВУКОВІ ЕФЕКТИ");
        self.add_pair("SCENARIO", "СЦЕНАРИЙ", "СЦЕНАРІЙ");
        self.add_pair("MENU PROGRAMMER", "ПРОГРАММИСТ МЕНЮ", "ПРОГРАМІСТ МЕНЮ");
        self.add_pair("MONSTER DESIGN", "ДИЗАЙН МОНСТРОВ", "ДИЗАЙН МОНСТРІВ");
        self.add_pair("DRAGON DESIGN", "ДИЗАЙН ДРАКОНОВ", "ДИЗАЙН ДРАКОНІВ");
        self.add_pair("SUPERVISOR", "КУРАТОР ПРОЕКТА", "КУРАТОР ПРОЄКТУ");
        self.add_pair("SPECIAL THANKS", "ОСОБАЯ БЛАГОДАРНОСТЬ", "ОСОБЛИВА ПОДЯКА");
        self.add_pair("BAHAMUT LAGOON", "ЛАГУНА БАХАМУТА", "ЛАГУНА БАХАМУТА");
        self.add_pair("STAFF", "СОЗДАТЕЛИ", "ТВОРЦІ");
        self.add_pair("THE END", "КОНЕЦ", "КІНЕЦЬ");

        // Key Bahamut Lagoon Staff Names (literary Cyrillic transliteration)
        self.add_pair("KAZUSHIGE NOJIMA", "КАДЗУСИГЭ НОДЗИМА", "КАДЗУСІҐЕ НОДЗІМА");
        self.add_pair("MOTOMU TORIYAMA", "МОТОМУ ТОРИЯМА", "МОТОМУ ТОРІЯМА");
        self.add_pair("TADASHI NOMURA", "ТАДАСИ НОМУРА", "ТАДАСІ НОМУРА");
        self.add_pair("HIRONOBU SAKAGUCHI", "ХИРОНОБУ САКАГУТИ", "ХІРОНОБУ САКАҐУТІ");
        self.add_pair("NORIKO MATSUEDA", "НОРИКО МАЦУЭДА", "НОРІКО МАЦУЕДА");
        self.add_pair("TAKATSUGU FUKUSHIMA", "ТАКАЦУГУ ФУКУСИМА", "ТАКАЦУҐУ ФУКУСІМА");
        self.add_pair("NAOYA KAMIYAMA", "НАОЯ КАМИЯМА", "НАОЯ КАМІЯМА");
        self.add_pair("SATORU YAMADA", "САТОРУ ЯМАДА", "САТОРУ ЯМАДА");
        self.add_pair("KAZUHIRO OHKUBO", "КАДЗУХИРО ОКУБО", "КАДЗУХІРО ОКУБО");
        self.add_pair("TAKASHI TOKITA", "ТАКАСИ ТОКИТА", "ТАКАСІ ТОКІТА");
        self.add_pair("YOSHINORI KITASE", "ЁСИНОРИ КИТАСЭ", "ЙОСІНОРІ КІТАСЕ");
        self.add_pair("TETSUYA NOMURA", "ТЭЦУЯ НОМУРА", "ТЕЦУЯ НОМУРА");
        self.add_pair("HIROSHI MINAGAWA", "ХИРОСИ МИНАГАВА", "ХІРОСІ МІНАҐАВА");
        self.add_pair("AKIHIKO YOSHIDA", "АКИХИКО ЁСИДА", "АКІХІКО ЙОСІДА");
        self.add_pair("KENICHIRO YOSHIDA", "КЭНЪИТИРО ЁСИДА", "КЕН'ІТІРО ЙОСІДА");

        // Core In-Game Menus, Battle Commands, Stats, Characters & Dragons
        self.add_pair("ATTACK", "Атака", "Атака");
        self.add_pair("MAGIC", "Магия", "Магія");
        self.add_pair("TECH", "Приём", "Прийом");
        self.add_pair("ITEM", "Предмет", "Предмет");
        self.add_pair("ITEMS", "Предметы", "Предмети");
        self.add_pair("EQUIP", "Снаряж.", "Спорядж.");
        self.add_pair("STATUS", "Статус", "Статус");
        self.add_pair("DRAGON", "Дракон", "Дракон");
        self.add_pair("DRAGONS", "Драконы", "Дракони");
        self.add_pair("PARTY", "Отряд", "Загін");
        self.add_pair("FORMATION", "Строй", "Стрій");
        self.add_pair("MOVE", "Ход", "Хід");
        self.add_pair("WAIT", "Ждать", "Чекати");
        self.add_pair("DEFEND", "Защита", "Захист");
        self.add_pair("ESCAPE", "Побег", "Втеча");
        self.add_pair("SAVE", "Сохранить", "Зберегти");
        self.add_pair("LOAD", "Загрузить", "Завантажити");
        self.add_pair("CONFIG", "Настройки", "Налаштування");
        self.add_pair("YES", "Да", "Так");
        self.add_pair("NO", "Нет", "Ні");
        self.add_pair("BYUU", "Бью", "Б'ю");
        self.add_pair("YOYO", "Йойо", "Йойо");
        self.add_pair("SENDAC", "Сендак", "Сендак");
        self.add_pair("MATELITE", "Мателит", "Мателіт");
        self.add_pair("TAICHO", "Тайчо", "Тайчо");
        self.add_pair("SALAMANDER", "Саламандер", "Саламандер");
        self.add_pair("BAHAMUT", "Бахамут", "Бахамут");
        self.add_pair("CHAPTER 1", "Глава 1", "Розділ 1");
        self.add_pair("CHAPTER 2", "Глава 2", "Розділ 2");
        self.add_pair("CHAPTER 3", "Глава 3", "Розділ 3");
        self.add_pair("PROLOGUE", "Пролог", "Пролог");
    }

    fn battle_label(&self, key: &str) -> Option<&str> {
        let lang = match self.lang {
            LocLanguage::RussianRwe => 0,
            LocLanguage::UkrainianRwe => 1,
            LocLanguage::Off => return None,
        };
        pack_get(&self.battle, key).map(|pair| pair[lang].as_str())
    }

    /// Arena help text uses a separate ROM pointer and two interleaved rows.
    pub fn arena_description(&self, bus: &mut SnesBus) {
        let ppu=&mut bus.ppu;
        if self.lang==LocLanguage::Off || ppu.bgmode!=10 || ppu.obsel!=0x63 {return;}
        let ptr=u16::from_le_bytes([bus.wram[0x5e],bus.wram[0x5f]]);
        let bank=bus.wram[0x60];
        let (base,first,columns,index) = match (bank,ptr) {
            (0xee,0x2000..=0x3fff) => (0x62c2,0x2018,28,0x1ac2),
            // Boss lines use a separate BG3 window, not the help box.
            (0xdd,0x88b7|0x88ed|0x8923) => (0x4461,0x2098,30,0x1b00),
            _ => return,
        };
        if ppu.vram[base]!=first {return;}
        let mut raw=Vec::new();
        for i in 0..40 {
            let b=bus.rom.read_hirom(bank,ptr+i);
            if b==0xff || (bank==0xdd && b==0xfc) {break;}
            if b>=0xf0 {return;}
            raw.push(b);
        }
        let key=decode_vwf_line(&raw).split_whitespace().collect::<Vec<_>>().join(" ").to_uppercase();
        let Some(text)=self.lookup(&key).or_else(||self.battle_label(&key)) else {return;};
        let glyphs:Vec<_>=text.chars().map(cyrillic_glyph_8x8).collect();
        if glyphs.is_empty() || glyphs.len()>42 {return;}
        // The description uses a pair of rows of interleaved 2-bpp tiles.
        // Require a complete row before replacing it, including during DMA.
        for x in 0..columns {
            if ppu.vram[base+x]!=first+(x*2) as u16
                || ppu.vram[base+32+x]!=first+1+(x*2) as u16 {return;}
        }
        ppu.labels.resize(index+64,None);
        let width=(glyphs.len()*8).min(columns*8);
        let left=(columns*8-width)/2;
        for x in 0..columns {
            let mut rows=[0;16];
            for b in 0..8 {
                let px=x*8+b;
                if px<left || px>=left+width {continue;}
                let u=(px-left)*glyphs.len()*8/width;
                for y in 0..8 {
                    if glyphs[u/8][y] & (128>>(u%8))!=0 {rows[4+y]|=128>>b;}
                }
            }
            for half in 0..2 {
                let addr=base+x+half*32;
                ppu.labels[index+x+half*32]=Some((ppu.vram[addr],rows[half*8..half*8+8].try_into().unwrap()));
            }
        }
    }

    /// The tactical map draws commands and unit stats as tile numbers
    /// instead of passing through the dialogue font. Match only the game's
    /// font banks and leave map graphics, borders, icons and digits intact.
    pub fn prepare_battle_tiles(&self, ppu: &mut crate::ppu::Ppu) {
        self.prepare_battle_tiles_with_names(ppu, &[]);
    }

    fn dragon_status_label<'a>(&'a self, name: &'a str, slots: &[u8]) -> &'a str {
        if !DRAGON_NAMES.contains(&name) {
            return name;
        }
        // The status row contains no slot ID. Preserve the spelling if any
        // player-assigned name collides with another dragon's default.
        for (raw, default) in slots.chunks_exact(8).zip(DRAGON_NAMES) {
            if default != name && crate::names::decode(raw).as_deref().map(str::trim) == Some(name) {
                return name;
            }
        }
        self.battle_label(name).or_else(|| self.lookup(name)).unwrap_or(name)
    }

    // Compare only character fields, never item, spell or class labels.
    // The menu can show only seven cells of an eight-byte name.
    fn custom_party_name(field: &[u8], slots: &[u8]) -> Option<String> {
        let width = field.len().max(7);
        let field = &field[..field.iter().position(|&c| c >= 0xf0).unwrap_or(field.len())];
        let visible = field.iter().rposition(|&c| c != 0xef)? + 1;
        let text = field.get(..visible)?;
        let mut candidate = None;
        for (index, slot) in slots.chunks_exact(8).take(2).enumerate() {
            let end = slot.iter().position(|&c| c >= 0xf0).unwrap_or(8);
            let shown = &slot[..end.min(width)];
            let used = shown.iter().rposition(|&c| c != 0xef).map_or(0, |i| i + 1);
            if text != &shown[..used] { continue; }
            let Some(name) = crate::names::decode(slot) else { continue };
            let name = name.trim_end();
            if !matches!((index, name), (0, "BYU" | "BYUU") | (1, "YOYO")) {
                // Without a slot ID only the visible prefix is reliable on a tie.
                if candidate.as_deref().is_some_and(|prev| prev != name) {
                    return crate::names::decode(text);
                }
                candidate = Some(name.to_owned());
            }
        }
        candidate
    }

    pub(crate) fn prepare_battle_tiles_with_names(&self, ppu: &mut crate::ppu::Ppu, names: &[u8]) {
        let dragon_slots = names.get(16..).unwrap_or_default();
        ppu.phase_ink.clear();
        let menus=ppu.squad_maps();
        // Shop equipment and save slots share the BG bases. The attack
        // header identifies the right-hand equipment panel.
        let stats = menus && ppu.vram[0x5271..0x5275] == [0x283c,0x285e,0x283a,0x2836];
        // The item target list shares the save screen's BG bases. Each party
        // member has LV at column 26 and HP two rows lower at column 19.
        let targets = menus && (0..4).any(|member| {
            let lv = 0x503a + member * 6 * 32;
            ppu.vram[lv..lv+2] == [0x28c4, 0x28ce]
                && ppu.vram[lv+57..lv+59] == [0x28c0, 0x28c8]
        });
        let slots = ppu.bgmode==9 && menus && !stats && !targets && ppu.save_maps();
        let labels = &mut ppu.labels;
        let arena=ppu.bgmode==10 && ppu.obsel==0x63;
        if self.lang == LocLanguage::Off || (!arena && (ppu.bgmode!=9 || ppu.obsel!=3)) {
            labels.clear();
            return;
        }
        let uk=self.lang==LocLanguage::UkrainianRwe;
        let victory = ppu.vram[0x5004..0x500e] ==
            [0x2000,0x2001,0x2002,0x2003,0x2004,0x2005,0x200f,0x200a,0x200b,0x2008];
        if victory || ppu.vram[0x5009..0x500e]==[0x2000,0x2006,0x2002,0x2007,0x2004] {
            let caption=match &ppu.vram[0x5002..0x5008] {
                _ if victory => if uk {"ПЕРЕМОГА"} else {"ПОБЕДА"},
                [0x2000,0x2001,0x2002,0x2003,0x2004,0x2005] =>
                    if uk {"ХІД ГРАВЦЯ"} else {"ХОД ИГРОКА"},
                [0x200f,0x2004,0x2008,0x2004,0x2009,0x2003] =>
                    if uk {"ХІД ВОРОГА"} else {"ХОД ВРАГА"},
                _ => "",
            };
            if !caption.is_empty() {
                labels.clear();
                ppu.phase_ink.resize(96*if victory {56} else {48},0);
                if victory {
                    let subtitle = if uk {"ВОРОГ ПАВ"} else {"ВРАГ ПАЛ"};
                    let offset = (96-subtitle.chars().count()*8)/2;
                    for (i,ch) in subtitle.chars().enumerate() {
                        for (y,bits) in cyrillic_glyph_8x8(ch).into_iter().enumerate() {
                            for x in 0..8 {
                                if bits & (128>>x)!=0 {
                                    ppu.phase_ink[(48+y)*96+offset+i*8+x]=1;
                                }
                            }
                        }
                    }
                }
                let left=(96-caption.chars().count()*9)/2;
                for (i,ch) in caption.chars().enumerate() {
                    for (y,bits) in cyrillic_glyph_8x8(ch).into_iter().enumerate() {
                        for x in 0..8 {
                            if bits & (128>>x)==0 {continue;}
                            for dy in 0..4 {
                                let off=(8+y*4+dy)*96+left+i*9+x;
                                ppu.phase_ink[off+193]=7;
                                ppu.phase_ink[off]=if y<4 {1} else {15};
                            }
                        }
                    }
                }
                return;
            }
        }
        labels.resize(0x1800,None);
        labels.fill(None);
        // The squad menu uses different BG2/BG3 maps. Identify the Party
        // heading before replacing any empty cells or kana accents.
        let squad=menus && ppu.vram[0x4862..0x4867]==[0x2053,0x20a1,0x204f,0x2099,0x20a1];
        let deployment=squad && ppu.vram[0x4ae3..0x4ae8]==[0x2040,0x207d,0x204c,0x203a,0x2036];
        for (base,attr) in [(0x4800,0x23),(0x5000,0x20),(0x5800,0x22)] {
            if (arena && base!=0x5800) || (base==0x5000 && !menus) {continue;}
            for (y,row) in ppu.vram[base..base+0x800].chunks_exact(32).enumerate() {
                let at=base-0x4800+y*32;
                if arena {
                    // Damage numbers switch to a transparent font with
                    // outlined glyphs. Keep both initials clear of the value.
                    if let Some(x)=row.windows(2).position(|w|w==[0x380b,0x381b]) {
                        labels[at+x]=Some((row[x],[0,28,34,34,34,34,28,0]));
                        labels[at+x+1]=Some((row[x+1],[0,120,4,24,4,4,120,0]));
                        continue;
                    }
                }
                let mut paint=|x:usize,n:usize,text:&str| {
                    let chars:Vec<_>=text.chars().map(cyrillic_glyph_8x8).collect();
                    let before_level = n == 7 && row.get(x+7..x+9) == Some(&[0x28c4,0x28ce]);
                    let margin=if arena && n==2 {2} else if before_level || (attr==0x22 && n>=7) {4} else {0};
                    let pad=if arena && x>=2 && row[x-2..x]==[0x3803,0x3812] {3}
                        else if row[x]>>8==0x23 && n>=4 {3}
                        else if attr==0x22 && matches!(x,3|18) && n>=7 {2}
                        else {0};
                    let width=(n*8-margin-pad).min(chars.len()*8);
                    if width==0 || chars.len()>n*2 {return;}
                    for i in 0..n {
                        let mut glyph=[0u8;8];
                        for bit in 0..8 {
                            if i*8+bit<pad {continue;}
                            let screen=i*8+bit-pad;
                            if screen>=width {break;}
                            let u=screen*chars.len()*8/width;
                            for (gy,v) in glyph.iter_mut().enumerate() {
                                if chars[u/8][gy] & (128>>(u%8))!=0 {*v|=128>>bit;}
                            }
                        }
                        labels[at+x+i]=Some((row[x+i],glyph));
                    }
                };
                if slots && !squad && base==0x5000 {
                    if y==1 && row[5]==0x2831 && ppu.vram[0x5043..0x5049]==[0x2845,0x28a1,0x2857,0x2840,0x2866,0x2842] {
                        paint(5,1," ");
                    }
                    if row[3..9]==[0x2845,0x28a1,0x2857,0x2840,0x2866,0x2842] {
                        paint(3,7,if uk {"Запис?"} else {"Запись?"});
                    }
                    if row[3..9]==[0x2840,0x287d,0x285e,0x286f,0x287e,0x285e] {
                        paint(3,6,if uk {"Вийти?"} else {"Выйти?"});
                    }
                    if row[4..7]==[0x2052,0x205d,0] {
                        paint(4,3,if uk {"Так"} else {"Да"});
                    }
                    if row[4..7]==[0x205d,0x205d,0x205f] {
                        paint(4,3,if uk {"Ні"} else {"Нет"});
                    }
                    if row[13..19]==[0,0x28cc,0x28c1,0x28c5,0x28bd,0] {
                        paint(13,6,if uk {" ЧАС"} else {"ВРЕМЯ"});
                    }
                    if row[13..20]==[0x28c6,0x28c7,0,0x28bc,0x28b9,0x28cc,0x28b9] {
                        paint(13,7,if uk {"ВІЛЬНО"} else {"ПУСТО"});
                    }
                    if row[11..18]==[0x28bb,0x28c0,0x28b9,0x28c8,0x28cc,0x28bd,0x28ca] {
                        paint(11,7,if uk {"РОЗДІЛ"} else {"ГЛАВА"});
                        // The save list draws each short title as two rows of
                        // generated tiles. Only replace completed title buffers.
                        if let Some(title) = save_chapter_title(row[19], row[20], uk) {
                            let next = base + (y + 1) * 32 + 11;
                            let first = ppu.vram[next];
                            if y + 2 < 64 && (0x2100..=0x21e0).contains(&first)
                                && (0..32).all(|n| ppu.vram[next + n / 16 * 32 + n % 16] == first + n as u16)
                            {
                                for n in 0..32 {
                                    let offset = 43 + n / 16 * 32 + n % 16;
                                    let glyph = title.chars().nth(n)
                                        .map(cyrillic_glyph_8x8).unwrap_or([0; 8]);
                                    labels[at + offset] = Some((first + n as u16, glyph));
                                }
                            }
                        }
                    }
                    continue;
                }
                if arena {
                    // The two labels below the elemental stats are graphics.
                    // Leave the counters and their separators to the game.
                    if row[2..6]==[0x3849,0x383f,0x389a,0x389b]
                        && row[14..17]==[0x3898,0x3899,0x3881]
                        && row[13]==0x38df && row[25]==0x38df {
                        paint(2,8,if uk {"Інтелект"} else {"Интеллект"});
                        paint(14,8,"Дружба");
                        continue;
                    }
                    // Dragon feeding uses paired tiles for STR, VIT, DEX and MID.
                    if row[2..4]==[0x38d0,0x38d1] && row[8..10]==[0x38d2,0x38d3]
                        && row[14..16]==[0x38d4,0x38d5] && row[20..22]==[0x38d6,0x38d7] {
                        paint(2,3,"Сил");
                        paint(8,3,if uk {"Вит"} else {"Вын"});
                        paint(14,3,if uk {"Спр"} else {"Лов"});
                        paint(20,3,"Дух");
                        continue;
                    }
                    // The 4-bpp arena font numbers A..Z from AC, unlike the map.
                    let mut x=0;
                    while x<31 {
                        match &row[x..x+2] {
                            [0x396c,0x396d] if row.get(x+2..x+6)==Some(&[0x3812,0x38cc,0x38cd,0x38ce]) => {
                                paint(x,6,if uk {"Рів. +"} else {"Ур. +"});
                                x+=6;
                            }
                            [0x38b2,0x38fe] => {paint(x,2,"пр");x+=2;}
                            [0x38a2..=0x38ab,0x383d] if x==0 || !(0x38a2..=0x38ab).contains(&row[x-1]) => {
                                let amount=(row[x]-0x38a2) as u8;
                                paint(x,2,&format!("х{amount}"));x+=2;
                            }
                            [0x396c,0x396d] if row.get(x+2..x+6)==Some(&[0x3812;4]) => {
                                paint(x,6,if uk {"Досвід"} else {"Опыт"});
                                x+=6;
                            }
                            [0x380d,0x380e] => {paint(x,2,"Зд");x+=2;}
                            [0x380b,0x380c] => {paint(x,2,"ОМ");x+=2;}
                            [0x381c,0x381d] => {paint(x,2,"ОС");x+=2;}
                            [0x38cf,0x38a2..=0x38ab] => {paint(x,1,if uk {"Р"} else {"У"});x+=2;}
                            _ if matches!(row[x],0x38ac..=0x38c5|0x394c..=0x3965) => {
                                let start=x;
                                let first=if row[x]>=0x394c {0x394c} else {0x38ac};
                                while x<32 && (first..first+26).contains(&row[x]) {x+=1;}
                                let key:String=row[start..x].iter()
                                    .map(|w|char::from(b'A'+(*w-first) as u8)).collect();
                                if let Some(label)=self.battle_label(&key) {
                                    // Limit extra space to the current command or item slot.
                                    let mut end=x;
                                    let command=start>=2 && row[start-2..start]==[0x3803,0x3812];
                                    let item=start>0 && (0x3820..=0x382f).contains(&row[start-1]);
                                    if command || item {
                                        while end<32 && row[end]==0x3812 && end-start<10 {end+=1;}
                                    }
                                    if row.get(x)==Some(&0x38cf) {
                                        let short=match key.as_str() {
                                            "FIREWIND"=>if uk {"Вихор"} else {"Вихрь"},
                                            _=>label,
                                        };
                                        paint(start,x-start,&format!("{short} "));
                                        continue;
                                    }
                                    let label=if command && key=="ITEM" {
                                        if uk {"Речі"} else {"Вещи"}
                                    } else {label};
                                    paint(start,end-start,label);
                                }
                            }
                            _=>x+=1,
                        }
                    }
                    continue;
                }
                if menus && !squad {
                    let uk=self.lang==LocLanguage::UkrainianRwe;
                    let shop = base == 0x4800 && ppu.vram[0x4864..0x4866] == [0x2034, 0x205e]
                        && ppu.vram[0x48a4..0x48a6] == [0x205e, 0x2070];
                    if shop {
                        match y {
                            2 => { paint(11, 1, " "); paint(19, 10, " "); }
                            3 => {
                                paint(4, 4, "Куп.");
                                paint(9, 9, if uk { "Спорядити" } else { "Экипировать" });
                                paint(19, 11, if uk { "Хто носить" } else { "Кто носит" });
                            }
                            4 => paint(9, 1, " "),
                            5 => {
                                paint(4, 4, "Прод.");
                                paint(9, 9, if uk { "Огляд" } else { "Обзор" });
                            }
                            9 if row[7] == 0x203c => paint(7, 4, " шт."),
                            12 => paint(19, 1, " "),
                            13 => paint(19, 10, if uk { "Гроші" } else { "Деньги" }),
                            18 => paint(25, 1, " "),
                            19 => paint(19, 10, if uk { "У запасі" } else { "В запасе" }),
                            24 => paint(19, 10, " "),
                            25 => paint(19, 11, if uk { "Споряджено" } else { "Надето" }),
                            _ => {}
                        }
                        if matches!(y, 2..=5) { continue; }
                    }
                    if base == 0x4800 && row[3..8] == [0x2853,0x28a1,0x284f,0x2899,0x28a1] {
                        paint(3, 5, if uk { "Загін " } else { "Отряд " });
                    }
                    if base == 0x4800 && row[3..7] == [0x2846,0x2865,0x285a,0x2834] {
                        paint(3, 7, if uk { "Інші" } else { "Прочие" });
                    }
                    if base == 0x4800 && row[26..28] == [0x28c4,0x28ce] && row[11] >> 8 == 0x20 {
                        for (x,n) in [(11,7),(18,8)] {
                            let bytes: Vec<_> = row[x..x+n].iter().take_while(|w| **w >> 8 == 0x20).map(|w| *w as u8).collect();
                            if x == 11 {
                                if let Some(name) = Self::custom_party_name(&bytes, names) {
                                    paint(x,n,&name);
                                    continue;
                                }
                            }
                            if let Some(label) = self.battle_label(decode_vwf_line(&bytes).trim()) {
                                paint(x,n,&format!("{label} "));
                            } else if x == 11 {
                                if let Some(name) = crate::names::decode(&bytes) { paint(x,n,&name); }
                            }
                        }
                        paint(26,2,if uk { "Рв" } else { "Ур" });
                        continue;
                    }
                    // Equipment attribute names have kana voicing marks in
                    // the preceding row. Match the full label before clearing.
                    if stats && base==0x5000 {
                        let label=match y {
                            18|20|22|28|30 => " ",
                            19 => "Атака",
                            21 => if uk {"Захист"} else {"Защита"},
                            23 => if uk {"Сприт."} else {"Ловк."},
                            25 => if uk {"Магія"} else {"Магия"},
                            29 => if uk {"Зброя"} else {"Оруж."},
                            31 => "Броня",
                            _ => "",
                        };
                        if !label.is_empty() {paint(17,if matches!(y,29|31) {4} else {5},label);}
                    }
                    if base==0x4800 && ppu.vram[0x4ba3..0x4ba6]==[0x2046,0x205e,0x2054] {
                        match y {
                            28 => paint(5,1," "),
                            29 => paint(3,14,if uk {"Спорядження"} else {"Снаряжение"}),
                            31 => paint(3,14,if uk {"Список речей"} else {"Список вещей"}),
                            _=>{}
                        }
                    }
                    // Spell cost above the list. Preserve the native digits.
                    if row[3..9]==[0x2040,0x207e,0x205e,0x2054,0x20c5,0x20c8] {
                        paint(3,7,"ОМ:");
                    }
                    // Unavailable spells use palette 1 instead of 0. Keep the
                    // original palette and the level number at its native position.
                    if base==0x4800 && matches!(row[3]>>8,0x20|0x24) {
                        let palette=row[3]&0xff00;
                        if let Some(end)=(4..13).find(|&i|row[i]==palette|0xe6) {
                            let raw:Vec<_>=row[3..end].iter().map(|w|*w as u8).collect();
                            if let Some(label)=self.battle_label(decode_vwf_line(&raw).trim()) {
                                paint(3,end-2,&format!("{label} "));
                                continue;
                            }
                        }
                    }
                    let mut x=0;
                    while x<32 {
                        if row.get(x..x+4)==Some(&[0x28c8,0x28b9,0x28bf,0x28bd]) {
                            paint(x,4,if uk {"Стор"} else {"Стр."});
                            x+=4;continue;
                        }
                        if row.get(x..x+4)==Some(&[0x28c6,0x28c7,0x28c6,0x28bd]) {
                            paint(x,4,if uk {"Нема"} else {"Нет"});
                            x+=4;continue;
                        }
                        if let Some(pair)=row.get(x..x+2) {
                            let stat=match pair {
                                [0x28c4,0x28ce] => if uk {"Рв"} else {"Ур"},
                                [0x28c0,0x28c8] => "Зд",
                                [0x28cb,0x28c8] => "Сл",
                                [0x28c5,0x28c8] => "ОМ",
                                _ => "",
                            };
                            if !stat.is_empty() {paint(x,2,stat);x+=2;continue;}
                        }
                        // A custom name occupies the seven slots before LV.
                        if x+9<=32 && row[x+7..x+9]==[0x28c4,0x28ce] {
                            let name:Vec<_>=row[x..x+7].iter().take_while(|w|**w>>8==0x20)
                                .map(|w|*w as u8).collect();
                            if let Some(label)=Self::custom_party_name(&name,names).or_else(|| {
                                if name.iter().any(|b| (0x40..=0x89).contains(b)) {
                                    crate::names::decode(&name)
                                } else { None }
                            }) {
                                paint(x,7,&label);
                                x+=7;
                                continue;
                            }
                        }
                        if !(0x20b9..=0x20d2).contains(&row[x]) {x+=1;continue;}
                        let start=x;
                        while x<32 && matches!(row[x],0x20b9..=0x20d2|0x20a1) {x+=1;}
                        let bytes:Vec<_>=row[start..x].iter().map(|w|*w as u8).collect();
                        if let Some(label)=self.battle_label(decode_vwf_line(&bytes).trim()) {
                            let mut limit=x;
                            while limit<32 && row[limit]==0 && limit-start<9 {limit+=1;}
                            if (shop || stats) && start == 4 && limit == 13 {
                                paint(start, 8, label);
                            } else {
                                paint(start,limit-start,label);
                            }
                        }
                    }
                    continue;
                }
                if squad {
                    let uk=self.lang==LocLanguage::UkrainianRwe;
                    if base==0x4800 {
                        match y {
                            2|16|18|30 => paint(2,8," "),
                            3 => {
                                let digit=char::from_digit((row[7]&255).saturating_sub(0xaf) as u32,10).unwrap_or(' ');
                                let title=if uk {"Загін"} else {"Отряд"};
                                paint(2,8,&format!("{title} {digit}"));
                            },
                            5 => {
                                let bytes:Vec<_>=row[2..13].iter().take_while(|w| **w>>8==0x20).map(|w|*w as u8).collect();
                                if let Some(label)=self.battle_label(decode_vwf_line(&bytes).trim()) {
                                    paint(2,11,label);
                                }
                            },
                            13 if deployment => paint(3,8,if uk {"Склад"} else {"Состав"}),
                            14|20|22 if deployment => paint(3,8," "),
                            15 if deployment => paint(3,8,if uk {"Дракони"} else {"Драконы"}),
                            17 if deployment => paint(3,8,if uk {"Відомості"} else {"Сведения"}),
                            19 if deployment => paint(3,8,if uk {"Спорядж."} else {"Снаряж."}),
                            13 => paint(3,9,if uk {"Магія"} else {"Магия"}),
                            15 => paint(3,9,if uk {"Предмети"} else {"Предметы"}),
                            17 => paint(3,10,if uk {"Спорядж."} else {"Снаряж."}),
                            19 => paint(3,9,if uk {"Відомості"} else {"Сведения"}),
                            21 if row[3..6]==[0x2088,0x209d,0x2057] =>
                                paint(3,8,if uk {"Мапа"} else {"Карта"}),
                            23 if deployment =>
                                paint(3,8,if uk {"До бою"} else {"В бой"}),
                            27 if deployment => paint(3,8,if uk {"Вороги"} else {"Враги"}),
                            29|31 if deployment => {},
                            27 => paint(2,7,if uk {"Розділ"} else {"Глава"}),
                            29 => paint(7,3,if uk {"Хід"} else {"Ход"}),
                            31 => paint(8,3," пр"),
                            _ => {}
                        }
                    } else if base>=0x5000 {
                        if row[23..25]==[0x28c4,0x28ce] {
                            paint(23,2,if uk {"Рв"} else {"Ур"});
                        }
                        if row[16..18]==[0x28c0,0x28c8] {
                            paint(16,2,"Зд");
                            paint(24,2,if row[24]==0x28c5 {"ОМ"} else {"Сл"});
                        } else if row[16]>>8==0x20 {
                            let raw:Vec<_>=row[16..].iter().take_while(|w| **w>>8==0x20).map(|w|*w as u8).collect();
                            let n=if row[23]==0x28c4 {7} else {raw.len()};
                            if row[23..25]==[0x28c4,0x28ce] {
                                if let Some(name)=Self::custom_party_name(&raw,names) {
                                    paint(16,n,&name);
                                    continue;
                                }
                            }
                            if let Some(label)=self.battle_label(decode_vwf_line(&raw).trim()) {
                                paint(16,n,label);
                            } else if n==7 {
                                if let Some(label)=crate::names::decode(&raw){paint(16,n,&label);}
                            }
                        }
                    }
                    continue;
                }
                if attr==0x22 && row[17]==0x22d5 && row[21]==0x22d6 && matches!(row[27],0x22d7|0x22d8|0x22a1) {
                    // Casters also have MP. Only a dragon leaves the class column blank.
                    let mp=row[27]==0x22d7;
                    let single_name=row[9..17]==[0x22ef;8];
                    let fields=if single_name {[(1,16),(17,0)]} else {[(1,7),(8,9)]};
                    for (x,n) in fields {
                        if n==0 {continue;}
                        let raw:Vec<_>=row[x..x+n].iter().map(|w|*w as u8).collect();
                        if single_name {
                            if let Some(name) = crate::names::decode(&raw) {
                                paint(x, n, self.dragon_status_label(name.trim(), dragon_slots));
                                continue;
                            }
                        } else if x==1 {
                            if let Some(name)=Self::custom_party_name(&raw,names) {
                                paint(x,n,&name);
                                continue;
                            }
                        }
                        if let Some(label)=self.battle_label(decode_vwf_line(&raw).trim()) {
                            paint(x,n,label);
                        } else if x==1 && raw.iter().any(|b|(0x40..=0x89).contains(b)) {
                            if let Some(name)=crate::names::decode(&raw){paint(x,n,name.trim());}
                        }
                    }
                    let uk=self.lang==LocLanguage::UkrainianRwe;
                    // Narrow five-pixel initials leave room for adjacent numbers.
                    let u=[17,17,10,4,4,8,16,0];
                    let r=[30,17,17,30,16,16,16,0];
                    let v=[30,17,17,30,17,17,30,0];
                    let d=[6,10,10,10,10,31,17,0];
                    let z=[14,17,1,6,1,17,14,0];
                    let c=[14,17,16,16,16,17,14,0];
                    for (x,g) in [(17,if uk {r} else {u}), (18,if uk {v} else {r}),
                                  (21,z),(22,d),(27,if mp {[17,27,21,21,17,17,17,0]} else {c})] {
                        if x==27 && row[x]==0x22a1 {continue;}
                        labels[at+x]=Some((row[x],g.map(|bits|bits<<3)));
                    }
                    continue;
                }
                if attr==0x22 && row[23..28]==[0x22c5,0x22c7,0x22bc,0x22bd,0x22ef] {
                    let order=match &row[28..31] {
                        [0x2268,0x2269,0x226a] => "COME",
                        [0x2261,0x2262,0x2263] => "HOLD",
                        [0x22bf,0x22c7,0x22ef] => "GO",
                        _ => "",
                    };
                    if let Some(label)=self.battle_label(order) {
                        if row[17..23]==[0x22ef;6] {
                            paint(17,14,&format!("Режим: {label}"));
                            continue;
                        }
                    }
                }
                // Field magic has two columns with variable-length names.
                // Never consume the native level or cost digits.
                if attr==0x22 && row[0]==0x22e2 && row[1..3]==[0x22ef;2] {
                    let mut spell_row=false;
                    for start in [3,18] {
                        let Some(end)=(start+1..=start+8).find(|&i|row[i]==0x22d5) else {continue;};
                        if !(0x22af..=0x22b8).contains(&row[end+1]) {continue;}
                        let raw:Vec<_>=row[start..end].iter().map(|w|*w as u8).collect();
                        if let Some(label)=self.battle_label(decode_vwf_line(&raw).trim()) {
                            let level=if uk {"р."} else {"ур."};
                            let digit=(row[end+1]&255)-0xaf;
                            let mut limit=end+2;
                            while limit<start+11 && row[limit]==0x22ef {limit+=1;}
                            let long=format!("{label} {level}{digit}");
                            let compact=format!("{label} {digit}");
                            let text=if long.chars().count()>=limit-start {&compact} else {&long};
                            paint(start,limit-start,text);
                            spell_row=true;
                        }
                    }
                    if spell_row {continue;}
                }
                // Native field captions contain a fixed Lv bitmap after
                // the variable-length spell name. Match both tile halves
                // and leave the numeric tile and the name untouched.
                if attr==0x23 && y<63 && row[6]==0x2300 {
                    for col in (3..=21).step_by(3) {
                        let x=6+col;
                        let tile=0x2300+2*col as u16;
                        let addr=0x3000+32*col;
                        if row[x]!=tile || row[x+1]!=tile+2 || ppu.vram[base+32*y+x+32]!=tile+1 {
                            continue;
                        }
                        if ppu.vram[addr..addr+8].iter().map(|w|*w as u8)
                            .eq([0,0,0x8a,0x8a,0x8a,0x8a,0x8a,0x8a])
                            && ppu.vram[addr+16] as u8==0x84 && ppu.vram[addr+17] as u8==0xe4 {
                            let glyph=cyrillic_glyph_8x8(if uk {'Р'} else {'У'});
                            let mut upper=[0;8];
                            let mut lower=[0;8];
                            upper[2..].copy_from_slice(&glyph[..6]);
                            lower[..2].copy_from_slice(&glyph[6..]);
                            labels[at+x]=Some((tile,upper));
                            labels[at+x+32]=Some((tile+1,lower));
                            break;
                        }
                    }
                    continue;
                }
                let mut x=0;
                while x<32 {
                    let code=row[x] as u8;
                    if row[x]>>8!=attr {x+=1;continue;}
                    if matches!(row.get(x..x+3),Some([0x2361,0x2362,0x2363] | [0x2368,0x2369,0x236a])) {
                        let n=if row.get(x+3..x+6)==Some(&[0x23ef;3]) {6} else {3};
                        if let Some(label)=self.battle_label(if code==0x61 {"HOLD"} else {"COME"}){paint(x,n,label);}
                        x+=n;
                        continue;
                    }
                    if !(0xb9..=0xd2).contains(&code) {x+=1;continue;}
                    let start=x;
                    while x<32 && row[x]>>8==attr && matches!(row[x] as u8,0xb9..=0xd4|0xef|0xa1|0xa7) {x+=1;}
                    let bytes:Vec<_>=row[start..x].iter().map(|v|*v as u8).collect();
                    let key=decode_vwf_line(&bytes);
                    if let Some(label)=self.battle_label(key.trim()) {
                        paint(start,x-start,label);
                    }
                }
            }
        }
    }

    /// C0:0991 runs just after C0:09D2 draws one native 12x12 glyph.
    /// Replace only its twelve bits in the shared staging tiles. C0:A426
    /// still supplies the shadow, and all control codes stay native.
    pub fn battle_cell(&self, cpu: &Cpu65816, bus: &mut SnesBus) {
        if self.lang == LocLanguage::Off || cpu.d > 0x1fc0 { return; }
        let dp = usize::from(cpu.d);
        let src = usize::from(bus.wram[dp+0x1c]);
        let count = usize::from(bus.wram[dp+0x1a]);
        if src >= 240 || !(1..=64).contains(&count) || bus.wram[dp+0x1f] != 0 { return; }
        let buf = &bus.wram[0x720..0x810];
        let mut start = src;
        while start > 0 && src-start < 64 && buf[start-1] < 0xf0 { start -= 1; }
        let mut end = src;
        while end < buf.len() && end-start < 64 && buf[end] < 0xf0 { end += 1; }
        // A full-width spell header has no terminator. Old HUD values
        // follow the 16th byte and do not belong to the translation key.
        if start==0 && src<16 && buf.starts_with(&[0xcc,0xd1,0xc8,0xbd,0xd7]) {
            end=end.min(16);
        }
        if end <= src { return; }
        // The command buffer can hold adjacent fixed-width fields.
        let lookup = |lo: usize, hi: usize| {
            let mut bytes = buf[lo..hi].to_vec();
            bytes.iter_mut().filter(|v| **v == 0xa4).for_each(|v| *v = 0xef);
            // Opening dialogue marker and accented letters from the French
            // battle script. Do not reinterpret item or name bytes globally.
            // The game can draw the opening angle separately from the line.
            // Keep its cell reserved even when resuming midway through speech.
            let (dialogue, lo) = match bytes.strip_prefix(&[0xa8]) {
                Some(_) if src == lo => return None,
                Some(rest) => (rest, lo + 1),
                None => (bytes.as_slice(), lo),
            };
            let decoded = decode_script_line(dialogue);
            if let Some(prefix) = dialogue.strip_suffix(&[0xef,0xbd,0xd0,0xc8,0xef,0xcd,0xc8,0xa6]) {
                // A chosen name such as FIRE must not be translated as a spell.
                let dragon_slots = &bus.wram[0x2b10..0x2b48];
                let dragon = dragon_slots.chunks_exact(8).zip(DRAGON_NAMES).find(|(slot, _)| {
                    let end=slot.iter().position(|&b| b>=0xf0).unwrap_or(8);
                    end>0 && &slot[..end]==prefix
                });
                if let Some((slot, _)) = dragon {
                    let custom=crate::names::decode(slot)?;
                    let display = self.dragon_status_label(&custom, dragon_slots);
                    let exp=if self.lang==LocLanguage::UkrainianRwe {"досвід"} else {"опыт"};
                    return Some((format!("{display} +{exp}"),lo,hi));
                }
            }
            let name = decoded.split_whitespace().collect::<Vec<_>>()
                .join(" ").replace(", ",",").to_uppercase();
            // The first row scrolls away before the player can pause. Keep
            // the warning complete on the two remaining lines of this prompt.
            if matches!(name.as_str(), "DRAGONS..." | "SOIS PRUDENTS!!")
                && buf.starts_with(&[0xa8, 0xc4, 0x26, 0xef])
                && decode_vwf_line(&buf[1..27]) == "La magie atteint aussi les"
            {
                let uk = self.lang == LocLanguage::UkrainianRwe;
                let line = match (name.as_str(), uk) {
                    ("DRAGONS...", false) => "Чары заденут",
                    ("DRAGONS...", true) => "Чари зачеплять",
                    (_, false) => "и драконов!",
                    (_, true) => "і драконів!",
                };
                return Some((line.to_owned(), lo, hi));
            }
            let player = &bus.wram[0x2b00..0x2b08];
            let len = player.iter().position(|&b| b>=0xf0).unwrap_or(8);
            if len>0 && dialogue.starts_with(&player[..len]) {
                let suffix = decode_vwf_line(&dialogue[len..]).trim().to_uppercase();
                let call = bytes.first()==Some(&0xa8) && suffix==".";
                if call || matches!(suffix.as_str(),".WE HAVE" | ":") {
                    let custom = crate::names::decode(player)?;
                    let display = match custom.as_str() {
                        "BYU" | "BYUU" => self.battle_label("BYU").unwrap_or(&custom),
                        _ => &custom,
                    };
                    let tail = if call {"!"} else if suffix==":" {":"} else if self.lang==LocLanguage::UkrainianRwe {
                        ", нам треба"
                    } else {", нам надо"};
                    return Some((format!("{display}{tail}"),lo,hi));
                }
            }
            if name.is_empty() {return None;}
            self.battle_label(&name).or_else(||self.lookup(&name))
                .map(|text| (text.to_owned(), lo, hi))
        };
        let fixed = src / 8 * 8;
        let Some((text, lo, hi)) = lookup(start, end).or_else(|| {
            // Control bytes such as FC consume a parameter before the text.
            if start>0 && (0xf0..=0xfd).contains(&buf[start-1]) && src>start {
                lookup(start+1,end)
            } else {None}
        }).or_else(|| {
            // Equipment carries a leading icon. Keep the original graphic.
            if (0xd5..=0xde).contains(&buf[start]) && src>start {
                lookup(start+1,end)
            } else { None }
        }).or_else(|| {
            if start <= fixed && end >= fixed+8 { lookup(fixed, fixed+8) } else { None }
        }).or_else(|| {
            // Seven-letter unit names precede the class name in the HUD.
            if start==0 && src<16 && end>=16 {
                if src<7 {lookup(0,7)} else {lookup(7,16)}
            } else {None}
        }) else { return; };
        let cell = count-1;
        let base = 0xd004 + cell/2*96;
        let width = (hi-lo)*12;
        let inset = if width >= 36 { 4 } else { 2 };
        let mut glyphs = Vec::new();
        // Dialogue rows in this renderer span 20 native cells (240 px).
        // Break at a space where a word would otherwise cross the edge.
        for word in text.split_whitespace() {
            if !glyphs.is_empty() {
                let used = glyphs.len()%30;
                let spaces = if width > 240 && used+1+word.chars().count()>29 {
                    30-used
                } else {1};
                glyphs.resize(glyphs.len()+spaces,[0;8]);
            }
            glyphs.extend(word.chars().map(cyrillic_glyph_8x8));
        }
        let natural = glyphs.len()*8;
        let pixels = natural.min(width-inset);
        if pixels == 0 { return; }
        for x in 0..12 {
            let col = cell%2*12+x;
            let pos = base + col/8*32;
            let mask = 128u8 >> (col%8);
            let px = (src-lo)*12+x;
            let u = px.saturating_sub(inset)*natural/pixels;
            for y in 0..12 {
                let byte = &mut bus.wram[pos+2*y];
                *byte &= !mask;
                if px>=inset && u<natural && (2..10).contains(&y)
                    && glyphs[u/8][y-2] & (128 >> (u%8)) != 0 {
                    *byte |= mask;
                }
            }
        }
    }

    /// EE:51EF packs 12-pixel glyphs in the menu tile buffer. Repaint only
    /// the completed cell, before DMA, without changing native cursor logic.
    pub fn menu_cell(&mut self, cpu: &Cpu65816, bus: &mut SnesBus) {
        if self.lang == LocLanguage::Off || cpu.d > 0x1fc0 { return; }
        let dp = cpu.d as usize;
        let word = |off: usize| u16::from_le_bytes([bus.wram[dp+off],bus.wram[dp+off+1]]);
        let index = word(0x12) as usize;
        let ptr = word(0x14);
        let bank = bus.wram[dp+0x16];
        let limit = if cpu.pc == 0x5175 {20} else {10};
        if index >= limit || !matches!((bank,ptr), (0xee,0x2000..=0x35ff) | (0xef,0x3ca0..=0x411f | 0x5920..=0x611f | 0x6360..=0x65b7) | (0xc7,0x0460..=0x05f9) | (0x7e,0x9e00)) {return;}
        let offset = 0x7800 + index/10*1024 + (index%10*12/8)*32;
        if word(0x1c) as usize != offset {return;}
        let item = bank == 0xef && (0x3ca0..=0x411f).contains(&ptr);
        let icon = usize::from(item && (ptr-0x3ca0)%9 == 0);
        if index < icon {return;}
        let mut raw = Vec::new();
        for i in icon..=limit {
            if bank==0xef && i==8+icon {break;}
            let b = if bank!=0x7e {bus.rom.read_hirom(bank,ptr+i as u16)} else {bus.wram[ptr as usize+i]};
            if b==0xff {break;}
            if b>=0xf0 || i==limit {return;}
            raw.push(if item && b == 0xa4 {0xef} else {b});
        }
        let cell = index-icon;
        if cell>=raw.len() {return;}
        let key = decode_vwf_line(&raw).split_whitespace().collect::<Vec<_>>().join(" ").to_uppercase();
        if key.is_empty() {return;}
        if self.dump_strings && !self.seen_strings.contains(&key) { self.seen_strings.push(key.clone()); }
        let map = if self.lang==LocLanguage::RussianRwe {&self.ru_map} else {&self.uk_map};
        let battle = if bank == 0x7e {None} else {self.battle_label(&key)};
        let Some(text)=battle.or_else(||pack_get(map, &key).map(String::as_str)) else {return;};
        let glyphs: Vec<_>=text.chars().map(cyrillic_glyph_8x8).collect();
        let width = glyphs.len()*8;
        let cell_width = raw.len()*12;
        // Keep the cursor gutter inside the allocated menu cells.
        let inset = 5.min(cell_width.saturating_sub(width.div_ceil(2)));
        let pixels = cell_width - inset;
        if width==0 || width>pixels*2 {return;}
        for y in 0..12 {
            let mut previous=false;
            for x in 0..12 {
                let col=x+index%2*4;
                let pos=offset+col/8*32+y/8*512+y%8*2;
                let mask=128>>(col%8);
                let screen_x=cell*12+x;
                let u=screen_x.saturating_sub(inset)*width.max(pixels)/pixels;
                let ink=screen_x>=inset && (2..10).contains(&y) && u<width && glyphs[u/8][y-2]&(128>>(u%8))!=0;
                bus.wram[pos] &= !mask;
                bus.wram[pos+1] &= !mask;
                if ink || previous {bus.wram[pos] |= mask;}
                if !ink && previous {bus.wram[pos+1] |= mask;}
                previous=ink;
            }
        }
    }

    /// Hook called before each step at PC == $DA:7F06.
    /// Returns `true` if the line was natively rendered in Cyrillic into `$7E:E280`
    /// and CPU PC was advanced to `$DA:7F52` (native DMA/newline/exit handler).
    pub fn try_intercept_text_line(&mut self, cpu: &mut Cpu65816, bus: &mut SnesBus) -> bool {
        if (self.lang == LocLanguage::Off && !self.dump_strings) || cpu.pc24() != 0xDA_7F06 {
            return false;
        }
        let ptr_lo = bus.wram[0x76] as u16;
        let ptr_hi = bus.wram[0x77] as u16;
        let bank = bus.wram[0x78];
        let base_addr = ptr_lo | (ptr_hi << 8);
        // Only peek at ordinary memory. A speculative read of I/O can change state.
        if !matches!(bank, 0x40..=0x7F | 0xC0..=0xFF) { return false; }
        let y_start = cpu.y;
        // A positioning control can leave a fractional tile before a title.
        // Accept a new segment after a control (including its parameter),
        // but do not translate a suffix in the middle of an English sentence.
        let is_credits = (bus.wram[0x41] & 0x04) != 0;
        if is_credits && bus.wram[0xce00] != 0 { return false; }
        // The east counter points into Japanese control data 29 bytes
        // before the English hint. Skip only this verified broken prefix.
        if !is_credits && bank == 0x7f && base_addr == 0xbab0 && y_start == 0
            && bus.wram[0x1bab0..0x1bab5] == [0xf1,0x27,0xf0,0x65,0xf1]
            && bus.wram[0x1bae4] == 0xfe
            && decode_vwf_line(&bus.wram[0x1bacd..0x1bae4]) == "if you cast magics with"
        {
            if let Some(text) = self.lookup("AND IF YOU CAST MAGICS WITH") {
                if render_vwf_cyrillic_to_wram(bus, text, 0) {
                    bus.wram[0xce00] = 0;
                    cpu.y = 0xbae4 - base_addr;
                    cpu.a = (cpu.a & 0xff00) | 0xfe;
                    cpu.pc = 0x7f52;
                    return true;
                }
            }
        }
        // F4 starts a new name segment even when a word directly precedes it.
        if y_start != 0 && !is_credits && bus.read(bank, base_addr.wrapping_add(y_start)) != 0xf4 {
            let mut pos = y_start;
            while pos > 0 && bus.read(bank, base_addr.wrapping_add(pos-1)) == 0xef {
                pos -= 1;
                if y_start-pos > 40 { return false; }
            }
            if pos > 0 && bus.read(bank, base_addr.wrapping_add(pos-1)) < 0xf0 &&
                (pos < 2 || !matches!(bus.read(bank, base_addr.wrapping_add(pos-2)), 0xf4 | 0xf5)) {
                return false;
            }
        }

        // Read raw bytes from [$76],Y until control byte >= 0xF0
        let mut raw = Vec::with_capacity(40);
        let mut cur_y = y_start;
        let mut term_byte = None;
        for _ in 0..64 {
            let b = bus.read(bank, base_addr.wrapping_add(cur_y));
            if b >= 0xF0 {
                term_byte = Some(b);
                break;
            }
            raw.push(b);
            cur_y = cur_y.wrapping_add(1);
        }
        let Some(term_byte) = term_byte else { return false; };
        if raw.is_empty() && term_byte == 0xf4 && !is_credits && self.lang != LocLanguage::Off {
            let slot = bus.read(bank,base_addr.wrapping_add(cur_y).wrapping_add(1));
            if slot < 10 {
                let pos = 0x2b00 + slot as usize * 8;
                if let Some(name) = crate::names::decode(&bus.wram[pos..pos+8]) {
                    let display = self.dialogue_name(slot, &name);
                    // Render a name and its punctuation in the same proportional
                    // run. Otherwise the native cursor rounds up to a full tile.
                    let after = cur_y.wrapping_add(2);
                    let first = bus.read(bank, base_addr.wrapping_add(after));
                    if !display.is_empty() && matches!(first, 0xa5..=0xa7 | 0xd3..=0xd5 | 0xd7..=0xd8 | 0xef) {
                        let mut suffix = Vec::new();
                        for i in 0..64 {
                            let pos = after.wrapping_add(i);
                            let code = bus.read(bank, base_addr.wrapping_add(pos));
                            if code >= 0xf0 {
                                let decoded = decode_script_line(&suffix);
                                let key = decoded.split_whitespace().collect::<Vec<_>>()
                                    .join(" ").replace(", ",",").to_uppercase();
                                let punctuation = key.chars().all(|c| ".,:!?".contains(c));
                                let tail = if first == 0xef {
                                    self.lookup(&format!("{key} {{AFTER NAME}}")).unwrap_or("")
                                } else if punctuation {
                                    key.as_str()
                                } else {
                                    self.lookup(&key).unwrap_or("")
                                };
                                if tail.starts_with(['.',',',':','!','?'])
                                    && render_vwf_cyrillic_to_wram(bus, &format!("{display}{tail}"), 0) {
                                    if self.dump_strings && !self.seen_strings.contains(&key) {
                                        self.seen_strings.push(key);
                                    }
                                    cpu.y = pos;
                                    bus.wram[0xce00] = 0;
                                    return true;
                                }
                                break;
                            }
                            suffix.push(code);
                        }
                    }
                    if !display.is_empty() && render_vwf_cyrillic_to_wram(bus,display,0) {
                        cpu.y = cur_y.wrapping_add(2);
                        bus.wram[0xce00] = 0;
                        return true;
                    }
                }
            }
        }
        if raw.is_empty() {
            return false;
        }

        let decoded = if is_credits {
            decode_credits_line(&raw)
        } else if raw.iter().any(|&b| matches!(b,0xa8|0xa9)) {
            // Script quotation markers are not part of the dictionary key.
            // Battle text handles its own marker and cell spacing separately.
            let plain: Vec<u8> = raw.iter().copied()
                .filter(|&b| !matches!(b,0xa8|0xa9)).collect();
            decode_script_line(&plain)
        } else {
            decode_script_line(&raw)
        };
        let key = if is_credits { decoded.trim().to_uppercase() } else {
            decoded.split_whitespace().collect::<Vec<_>>().join(" ").replace(", ",",").to_uppercase()
        };
        if key.is_empty() {
            return false;
        }
        if self.dump_strings && !self.seen_strings.contains(&key) {
            self.seen_strings.push(key.clone());
        }

        // The cabin line needs the genitive, unlike "Princess <name>!".
        let cabin = if key == "PRINCESS" && term_byte == 0xf4 && !is_credits {
            let mut tail = Vec::new();
            for i in 2..=11 {
                let b = bus.read(bank, base_addr.wrapping_add(cur_y).wrapping_add(i));
                if b >= 0xf0 { break; }
                tail.push(b);
            }
            decode_vwf_line(&tail).trim().eq_ignore_ascii_case("is still")
        } else {
            false
        };

        let map = match self.lang {
            LocLanguage::RussianRwe => &self.ru_map,
            LocLanguage::UkrainianRwe => &self.uk_map,
            LocLanguage::Off => return false,
        };

        // A dialogue fragment immediately followed by a dynamic name may
        // have a different meaning from the identical standalone menu label.
        let variant = (term_byte == 0xf4 && !is_credits)
            .then(|| format!("{key} {{NAME}}"));
        // DeJap distinguishes standalone "You." from a continuation "you.".
        // Only apply explicit continuation entries, after name-specific overrides.
        let continuation = (!is_credits && decoded.trim_start().starts_with(|c:char| c.is_ascii_lowercase()))
            .then(|| format!("{key} {{CONT}}"));
        // The drill opens with "Go..." directly followed by "Right  Right".
        let drill = key == "GO..." && bank == 0x7f && !is_credits
            && base_addr.wrapping_add(y_start) == 0xc39e
            && bus.wram[0x1c3a5..0x1c3aa] == [0xca, 8, 6, 7, 0x13];
        // Sendack addresses the princess directly before "How are you?".
        // The other three uses finish questions about her.
        let followed_by = |phrase: &str| !is_credits && term_byte == 0xfe
            && matches!(bank, 0x7e | 0x7f) && {
                let offset = usize::from(bank - 0x7e) * 0x10000
                    + usize::from(base_addr.wrapping_add(cur_y));
                bus.wram.get(offset + 1..offset + 1 + phrase.len())
                    .is_some_and(|line| decode_script_line(line).eq_ignore_ascii_case(phrase))
            };
        let greeting = key == "PRINCESS?" && followed_by("How are you?");
        let summons = key == "KING DRAGONS!!" && followed_by("Join your forces.");
        // Jeanne addresses the commander. The same line also occurs in a list.
        let address = key == "COMMANDER." && !is_credits && matches!(bank, 0x7e | 0x7f) && {
            let offset = usize::from(bank - 0x7e) * 0x10000
                + usize::from(base_addr.wrapping_add(y_start));
            let bank_start = usize::from(bank - 0x7e) * 0x10000;
            bus.wram[bank_start..offset].strip_suffix(&[0xfe]).is_some_and(|before| {
                let window = &before[before.len().saturating_sub(64)..];
                let previous = window.rsplit(|&b| b == 0 || b >= 0xf0).next().unwrap_or_default();
                decode_script_line(previous).trim().eq_ignore_ascii_case("will serve in particular")
            })
        };
        let Some(translated) = greeting.then(|| pack_get(map, "PRINCESS? {GREETING}")).flatten()
            .or_else(|| address.then(|| pack_get(map, "COMMANDER. {ADDRESS}")).flatten())
            .or_else(|| summons.then(|| pack_get(map, "KING DRAGONS!! {SUMMONS}")).flatten())
            .or_else(|| drill.then(|| pack_get(map, "GO... {DRILL}")).flatten())
            .or_else(|| cabin.then(|| pack_get(map, "PRINCESS {NAME} {IS STILL}")).flatten())
            .or_else(|| variant.as_ref().and_then(|k| pack_get(map, k)))
            .or_else(|| continuation.as_ref().and_then(|k| pack_get(map, k)))
            .or_else(|| pack_get(map, &key)) else { return false; };
        if is_credits {
            render_credits_cyrillic_to_wram(bus, translated);
        } else {
            let mut indent = line_indent(&raw);
            // A choice block ends with FD. Reserve two complete tiles on
            // every row, including the first rows terminated by FE.
            if indent == 12 && matches!(bank, 0x7e | 0x7f) {
                let offset = usize::from(bank - 0x7e) * 0x10000
                    + usize::from(base_addr.wrapping_add(cur_y));
                if choice_terminator(&bus.wram[offset..]) {
                    indent = 16;
                }
            }
            let named = self.ship_line(&key, translated, &bus.wram[0x2b48..0x2b50]);
            let translated = named.as_deref().unwrap_or(translated);
            // Normalization strips the space before an embedded name.
            let spaced = (term_byte == 0xf4 && raw.last() == Some(&0xef)
                && !translated.ends_with(' ')).then(|| format!("{translated} "));
            let translated = spaced.as_deref().unwrap_or(translated);
            if !render_vwf_cyrillic_to_wram(bus, translated, indent) {
                return false;
            }
        }

        bus.wram[0xce00] = 0;
        // Advance Y to the terminator byte and jump to $DA:7F52 (game's native DMA + newline/exit!)
        cpu.y = cur_y;
        cpu.a = (cpu.a & 0xFF00) | (term_byte as u16);
        cpu.pc = if term_byte == 0xf4 && !is_credits { 0x7F06 } else { 0x7F52 };
        cpu.pbr = 0xDA;
        true
    }
}

fn decode_credits_line(raw: &[u8]) -> String {
    let mut s = String::with_capacity(raw.len());
    for &b in raw {
        match b {
            0x00 => s.push(' '),
            0x01..=0x1A => s.push((b'A' + (b - 1)) as char),
            // Verified tall 8x16 credits uppercase A..Z at $E8:CD55 (0x1D='A', 0x21='E', 0x30='T')
            0x1D..=0x36 => s.push((b'A' + (b - 0x1D)) as char),
            _ => s.push(' '),
        }
    }
    s
}

// The patch mixes French and English. Fold accents only for script lookup,
// leaving name slots, menu tiles and credits in their own encodings.
fn decode_script_line(raw: &[u8]) -> String {
    // Two dialogue lines have an extra AD before the line terminator.
    // Never discard it inside a sentence or in names and menu labels.
    let raw = raw.strip_suffix(&[0xad]).unwrap_or(raw);
    if !raw.iter().any(|&b| matches!(b, 0x1a..=0x1f | 0x21..=0x24 | 0x2c)) {
        return decode_vwf_line(raw);
    }
    let mut folded = Vec::with_capacity(raw.len());
    for &b in raw {
        let glyph = match b {
            0x1a..=0x1c => 0x04, // e
            0x1d..=0x1e => 0x26, // a
            0x1f | 0x21 => 0x14, // u
            0x22 => 0x0e, // o
            0x23 => 0x02, // c
            0x24 => 0x08, // i
            0x2c => {
                // One printed cell for n' in don't, waitn' and Frunze n' Reeve.
                folded.push(0x0d);
                0xd6
            }
            _ => b,
        };
        folded.push(glyph);
    }
    decode_vwf_line(&folded)
}

fn decode_vwf_line(raw: &[u8]) -> String {
    // The Teid departure prompt has a stray 9C in place of the second 'a'.
    // Keep that byte unknown in unrelated text and player-defined names.
    if raw == b"\xb9\x11\x04\xef\x13\x07\x04\xef\x0f\x11\x04\x0f\x26\x11\x9c\x13\x08\x0e\x0d\x12\xef\xc7\xc3\xa7" {
        return "Are the preparations OK?".to_owned();
    }
    let mut s = String::with_capacity(raw.len());
    for &b in raw {
        match b {
            0x26 => s.push('a'),
            0xA1 => s.push('-'),
            0xAA => s.push('['),
            0xAB => s.push(']'),
            0xAE => s.push('/'),
            0xA5 => s.push('.'),
            0xA6 => s.push_str("..."),
            0xA7 => s.push('?'),
            0x01..=0x19 => s.push((b'b' + (b - 1)) as char),
            0xAF..=0xB8 => s.push((b'0' + (b - 0xAF)) as char),
            0xB9..=0xD2 => s.push((b'A' + (b - 0xB9)) as char),
            0xD3 => s.push('.'),
            0xD4 => s.push('!'),
            0xD5 => s.push(','),
            0xD6 => s.push('\''),
            0xD7 => s.push(':'),
            0xD8 => s.push_str("!!"),
            0xD9 => s.push('%'),
            0xDC => s.push('('),
            0xDD => s.push(')'),
            0xDF => s.push('-'),
            0xEF => s.push(' '),
            _ => return String::new(),
        }
    }
    s
}

/// Renders centered Cyrillic 8x16 glyphs directly into Bahamut Lagoon's BG3 staging buffer
/// (`$7E:E280 + row*0x400 + col*0x20`) using the exact 2bpp drop-shadow format of `$DA:6EAB`.
fn render_credits_cyrillic_to_wram(bus: &mut SnesBus, text: &str) {
    let row = bus.wram[0x0960] as usize;
    let chars: Vec<char> = text.chars().take(30).collect();
    let start_col = (32usize.saturating_sub(chars.len())) / 2;

    // Clear the current row's 32 tile slots (32 * 32 = 1024 bytes)
    let row_base = 0x0E280usize + row * 0x400;
    if row_base + 0x400 <= bus.wram.len() {
        for b in &mut bus.wram[row_base..row_base + 0x400] {
            *b = 0;
        }
    }

    for (i, &ch) in chars.iter().enumerate() {
        let col = start_col + i;
        if col >= 32 {
            break;
        }
        let tile_off = row_base + col * 0x20;
        if tile_off + 0x20 > bus.wram.len() {
            break;
        }
        let g8 = cyrillic_glyph_8x8(ch);
        // Stretch 8x8 cleanly into 8x16 (row 0 = top 8px for role / row 1 = tall 14px for staff name!)
        if row == 0 {
            for r in 0..8 {
                let p0 = g8[r];
                let p1 = p0 >> 1;
                bus.wram[tile_off + r * 2] = p0;
                bus.wram[tile_off + r * 2 + 1] = p1;
            }
        } else {
            // Double-height 8x16 tall serif look matching original Bahamut Lagoon credits names
            for r in 0..8 {
                let p0 = g8[r];
                let p1 = p0 >> 1;
                let y0 = r * 2;
                let y1 = r * 2 + 1;
                for y in [y0, y1] {
                    let dst = if y < 8 {
                        tile_off + y * 2
                    } else {
                        tile_off + 0x10 + (y - 8) * 2
                    };
                    bus.wram[dst] = p0;
                    bus.wram[dst + 1] = p1;
                }
            }
        }
    }
    bus.wram[0x095F] = (start_col + chars.len()).min(31) as u8;
}

// Normalizing translation keys removes the spaces reserved for the
// selection pointer. Keep them in the layout, independent of the label.
fn choice_terminator(tail: &[u8]) -> bool {
    let mut bytes = tail.iter().copied().take(256);
    loop {
        match bytes.find(|&b| b >= 0xf0) {
            Some(0xfd) => return true,
            Some(0xfe) if bytes.next() == Some(0xef) => (),
            _ => return false,
        }
    }
}

fn save_chapter_title(first: u16, second: u16, uk: bool) -> Option<&'static str> {
    // Short captions in the order of the DeJap save-title table at EE:34A8.
    const TITLES: [(&str, &str); 26] = [
        ("Начало", "Початок"), ("Легенда", "Легенда"),
        ("Кэмпбелл", "Кемпбелл"), ("Сожаления", "Жаль"),
        ("Император", "Імператор"), ("Это не сон", "Це не сон"),
        ("Легенда драконов", "Легенда драконів"), ("Война в небе", "Війна в небі"),
        ("Лагуна Махал", "Лагуна Махал"), ("Радужный мост", "Райдужний міст"),
        ("Левиафан", "Левіафан"), ("Шпионаж", "Шпигунство"),
        ("Годранд", "Ґодранд"), ("Зло Гаруды", "Зло Ґаруди"),
        ("Горячие пески", "Гарячі піски"), ("Ёрмунганд", "Йормунґанд"),
        ("Новая эра", "Нова ера"), ("Земля обета", "Земля обітована"),
        ("Прощание", "Прощання"), ("Небо печали", "Небо смутку"),
        ("Бахамут", "Бахамут"), ("Финал", "Фінал"),
        ("Крушение", "Крах"), ("На родину", "На батьківщину"),
        ("Странник", "Мандрівник"), ("Александр", "Александр"),
    ];
    let digit = |w: u16| (0x28af..=0x28b8).contains(&w).then(|| usize::from(w - 0x28af));
    let number = match (first, second) {
        (0, b) => digit(b)?,
        (a, 0) => digit(a)?,
        (a, b) => digit(a)? * 10 + digit(b)?,
    };
    let &(ru, ua) = TITLES.get(number.checked_sub(1)?)?;
    Some(if uk { ua } else { ru })
}

const DRAGON_NAMES: [&str; 7] = ["SALAMAND", "GELDRAG", "TH HAWK", "MOLTEN", "HYDRA", "MUNIMUNI", "BABY"];

fn line_indent(raw: &[u8]) -> usize {
    // With one space the animated arrow reaches the first pixel of tile 2.
    match raw.iter().take_while(|&&b| b == 0xef).count() {
        0 => 0,
        1 => 12,
        _ => 16,
    }
}

/// Pack proportional glyphs within the remaining tiles of the current dialogue row.
fn render_vwf_cyrillic_to_wram(bus: &mut SnesBus, text: &str, indent: usize) -> bool {
    let row = bus.wram[0x0960] as usize;
    let mut start = bus.wram[0x095F] as usize;
    let base = 0xE280 + row * 0x400;
    if start >= 32 || base + 0x400 > bus.wram.len() { return false; }
    let mut glyphs = Vec::new();
    let mut width = 0;
    for ch in text.chars() {
        let g = cyrillic_glyph_8x8(ch);
        let mask = g.iter().fold(0u8, |acc, &v| acc | v);
        let left = mask.leading_zeros() as usize;
        let advance = if mask == 0 { 4 } else { 9-left-mask.trailing_zeros() as usize };
        glyphs.push((g, left, advance));
        width += advance;
    }
    let centered = text.starts_with('-') && text.ends_with('-') && start > 0;
    if centered {
        start = 256usize.saturating_sub(width) / 16;
    }
    let available = (32-start)*8;
    if width == 0 || width > available*2 { return false; }
    let pad = if centered {0} else {indent.min(available-width.div_ceil(2))};
    let pixels = width.min(available-pad);
    let tiles = (pad+pixels).div_ceil(8);
    let offset = base + start*32;
    bus.wram[offset..offset+tiles*32].fill(0);
    let mut x = 0;
    for (g,left,advance) in glyphs {
        for (y,bits) in g.into_iter().enumerate() {
            for bit in left..8 {
                if bits & (128 >> bit) == 0 { continue; }
                let px = pad+(x+bit-left)*pixels/width;
                let addr = offset + (px/8)*32 + (y+2)*2;
                bus.wram[addr] |= 128 >> (px%8);
                bus.wram[addr+1] |= 64 >> (px%8);
            }
        }
        x += advance;
    }
    bus.wram[0x095F] = (start+tiles).min(31) as u8;
    true
}

fn cyrillic_glyph_8x8(ch: char) -> [u8; 8] {
    crate::font::glyph_8x8(ch)
}


#[cfg(test)]
mod spacing_tests {
    use super::*;
    #[test]
    fn name_punctuation_shares_a_run_and_preserves_the_next_control() {
        let mut rom = vec![0; 0x20000];
        rom[0xffd5] = 0x21;
        let mut bus = SnesBus::new(crate::RomImage::from_bytes(rom).unwrap());
        let mut loc = LocalizationEngine::new();
        let mut cpu = Cpu65816::new();
        cpu.pbr = 0xda;
        cpu.pc = 0x7f06;
        bus.wram[0x78] = 0x7f;
        bus.wram[0x2b08..0x2b0c].copy_from_slice(&[0x40,0x41,0x42,0xff]);
        for lang in [LocLanguage::RussianRwe, LocLanguage::UkrainianRwe] {
            loc.lang = lang;
            for (suffix,end) in [([0xd3,0xef,0xfe],4),([0xd7,0xf4,0],3),([0xd5,0x7f,0xff],2)] {
                cpu.y = 0;
                bus.wram[0x95f] = 0;
                bus.wram[0x10000..0x10002].copy_from_slice(&[0xf4,1]);
                bus.wram[0x10002..0x10005].copy_from_slice(&suffix);
                assert!(loc.try_intercept_text_line(&mut cpu, &mut bus));
                assert_eq!(cpu.y,end);
                assert_eq!(&bus.wram[0x10002..0x10005],&suffix);
                assert_eq!(cpu.pc,0x7f06);
            }
        }
    }

    #[test]
    fn french_script_accents_use_ascii_dictionary_keys() {
        assert_eq!(decode_script_line(&[0x1a,0x1b,0x1c,0x1d]), "eeea");
        assert_eq!(decode_script_line(&[0x1e,0x1f,0x21,0x22,0x23,0x24]), "auuoci");
        assert_eq!(decode_script_line(&[0x03,0x0e,0x2c,0x13]), "don't");
        assert_eq!(decode_script_line(&[0x0e,0x21]), "ou");
        assert_eq!(decode_script_line(&[0x01,0x0e,0x26,0x13,0xad]), "boat");
        assert!(decode_script_line(&[0x01,0xad,0x13]).is_empty());
        assert!(decode_vwf_line(&[0x03,0x0e,0x2c,0x13]).is_empty());
        let mut loc = LocalizationEngine::new();
        for lang in [LocLanguage::RussianRwe, LocLanguage::UkrainianRwe] {
            loc.lang = lang;
            for key in ["DE CREER UN EMPIRE EN AGISSANT", "VOUS ETES LES REBELLES?...",
                        "GRAND-PERE,N'EST-CE PAS...?", "FACE A CE QUI VA ARRIVER...",
                        "YOU DON'T HAVE THE RIGHT", "[A L'ENDROIT OU REPOSE SON",
                        "RETOURNONS AU CHATEAU DE KANA!!", "UNE LECON."] {
                assert!(loc.lookup(key).is_some(), "{key}");
            }
        }
    }

    #[test]
    fn accented_suffix_stays_with_the_hero_name() {
        let mut rom = vec![0; 0x20000];
        rom[0xffd5] = 0x21;
        let mut bus = SnesBus::new(crate::RomImage::from_bytes(rom).unwrap());
        let mut loc = LocalizationEngine::new();
        let mut cpu = Cpu65816::new();
        cpu.pbr = 0xda;
        bus.wram[0x78] = 0x7f;
        bus.wram[0x2b00..0x2b08].copy_from_slice(&[0xba, 0xd1, 0xcd, 0xff, 0xff, 0xff, 0xff, 0xff]);
        // Hero slot 0, followed by ",sais-tu ça?" and a line break.
        let line = [0xf4, 0, 0xd5, 0x12, 0x26, 8, 0x12, 0xa1, 0x13, 0x14, 0xef, 0x23, 0x26, 0xa7, 0xfe];
        bus.wram[0x10000..0x10000 + line.len()].copy_from_slice(&line);
        for lang in [LocLanguage::RussianRwe, LocLanguage::UkrainianRwe] {
            loc.lang = lang;
            cpu.pc = 0x7f06;
            cpu.y = 0;
            bus.wram[0x95f] = 0;
            assert!(loc.try_intercept_text_line(&mut cpu, &mut bus));
            assert_eq!(usize::from(cpu.y), line.len() - 1);
            assert_eq!(&bus.wram[0x10000..0x10000 + line.len()], &line);
        }
    }

    #[test]
    fn dialogue_names_only_translate_the_default_for_their_slot() {
        let mut loc = LocalizationEngine::new();
        for (lang, muni) in [(LocLanguage::RussianRwe, "Мунимуни"), (LocLanguage::UkrainianRwe, "Мунімуні")] {
            loc.lang = lang;
            assert_eq!(loc.dialogue_name(7, "MUNIMUNI"), muni);
            for (i, name) in DRAGON_NAMES.iter().enumerate() {
                assert_ne!(loc.dialogue_name(i as u8 + 2, name), *name);
            }
            for name in ["YOYO", "BYU", "FIRE", "Мрія", "HYDRA"] {
                assert_eq!(loc.dialogue_name(7, name), name);
            }
            assert_eq!(loc.dialogue_name(0, "MUNIMUNI"), "MUNIMUNI");
        }
        loc.lang = LocLanguage::Off;
        assert_eq!(loc.dialogue_name(7, "MUNIMUNI"), "MUNIMUNI");
    }

    #[test]
    fn party_name_fields_preserve_spell_names_and_the_eighth_character() {
        for (slot, name) in [(0, "FIRE"), (1, "ICE"), (0, "Мрія"), (1, "ABCDEFGH"), (1, "BYU")] {
            let mut slots = [0xff; 16];
            let mut field = [0xef; 7];
            for (i, c) in name.chars().enumerate() {
                let code = crate::names::encode(c).unwrap();
                slots[slot * 8 + i] = code;
                if i < field.len() { field[i] = code; }
            }
            assert_eq!(LocalizationEngine::custom_party_name(&field, &slots).as_deref(), Some(name));
            field[0] = 0xb2;
            assert_eq!(LocalizationEngine::custom_party_name(&field, &slots), None);
        }
        let byu = [0xba, 0xd1, 0xcd, 0xff, 0xff, 0xff, 0xff, 0xff];
        assert_eq!(LocalizationEngine::custom_party_name(&byu[..3], &byu), None);
    }

    #[test]
    fn shared_party_name_prefix_never_borrows_another_ending() {
        for (left, right, expected) in [
            ("ABCDEFGH", "ABCDEFGX", "ABCDEFG"),
            ("ABCDEFGH", "ABCDEFG", "ABCDEFG"),
            ("ABCDEFGH", "ABCDEFGH", "ABCDEFGH"),
            ("ABCDEF A", "ABCDEF B", "ABCDEF"),
            ("Мирослав", "Мирослав", "Мирослав"),
            ("ЯрославА", "ЯрославБ", "Ярослав"),
        ] {
            for pair in [[left, right], [right, left]] {
                let mut slots = [0xff; 16];
                for (slot, name) in slots.chunks_exact_mut(8).zip(pair) {
                    for (byte, c) in slot.iter_mut().zip(name.chars()) {
                        *byte = crate::names::encode(c).unwrap();
                    }
                }
                let read = |n| LocalizationEngine::custom_party_name(&slots[..n], &slots);
                assert_eq!(read(7).as_deref(), Some(expected));
                assert_eq!(read(8), crate::names::decode(&slots[..8]));
            }
        }
    }

    #[test]
    fn dragon_status_preserves_custom_names_and_uses_full_dictionary() {
        let mut loc = LocalizationEngine::new();
        let mut slots = [0xff; 56];
        for (slot, name) in slots.chunks_exact_mut(8).zip(DRAGON_NAMES) {
            for (byte, c) in slot.iter_mut().zip(name.chars()) {
                *byte = crate::names::encode(c).unwrap();
            }
        }
        for lang in [LocLanguage::RussianRwe, LocLanguage::UkrainianRwe] {
            loc.lang = lang;
            for name in DRAGON_NAMES {
                assert_eq!(loc.dragon_status_label(name, &slots), loc.lookup(name).unwrap());
            }
            let mut duplicate = slots;
            duplicate.copy_within(40..48, 0);
            assert_eq!(loc.dragon_status_label("MUNIMUNI", &duplicate), "MUNIMUNI");
            assert_eq!(loc.dragon_status_label("FIRE", &slots), "FIRE");
            assert_eq!(loc.dragon_status_label("Іскра", &slots), "Іскра");
        }
    }

    #[test]
    fn shop_ledger_and_scout_report_are_localized() {
        let ledger = [0xef,0xc1,19,4,12,18,0xef,0xef,0xef,0xef,0xef,0xef,
                      0xc8,17,14,15,14,17,19,8,14,13,0xef,0xb0,0xd9];
        let key = decode_script_line(&ledger).split_whitespace().collect::<Vec<_>>().join(" ").to_uppercase();
        assert_eq!(key, "ITEMS PROPORTION 1%");
        assert_eq!(decode_script_line(&[0xb1, 0xd9]), "2%");
        let mut rom = vec![0; 0x20000];
        rom[0xffd5] = 0x21;
        let mut bus = SnesBus::new(crate::RomImage::from_bytes(rom).unwrap());
        let mut loc = LocalizationEngine::new();
        let mut cpu = Cpu65816::new();
        cpu.pbr = 0xda;
        bus.wram[0x78] = 0x7f;
        bus.wram[0x2b00..0x2b08].copy_from_slice(&[0xba,0xd1,0xcd,0xff,0xff,0xff,0xff,0xff]);
        bus.wram[0x2b38..0x2b40].copy_from_slice(&[0xc5,0xcd,0xc6,0xc1,0xc5,0xcd,0xc6,0xc1]);
        let line = [0xf4,7,0xd5,18,7,4,0xd5,7,0x26,18,0xef,11,4,5,19,0xef,14,13,0xef,0xfe];
        for lang in [LocLanguage::RussianRwe, LocLanguage::UkrainianRwe] {
            loc.lang = lang;
            assert!(loc.lookup(&key).is_some());
            bus.wram[0x10000..0x10000 + line.len()].copy_from_slice(&line);
            cpu.pc = 0x7f06;
            cpu.y = 0;
            bus.wram[0x95f] = 0;
            assert!(loc.try_intercept_text_line(&mut cpu, &mut bus));
            assert_eq!(usize::from(cpu.y), line.len() - 1);
        }
    }

    #[test]
    fn quoted_greeting_leaves_the_line_break_intact() {
        let mut rom = vec![0; 0x20000];
        rom[0xffd5] = 0x21;
        let mut bus = SnesBus::new(crate::RomImage::from_bytes(rom).unwrap());
        let mut loc = LocalizationEngine::new();
        let mut cpu = Cpu65816::new();
        cpu.pbr = 0xda;
        cpu.pc = 0x7f06;
        bus.wram[0x78] = 0x7f;
        let greeting = [0xa8, 0xc0, 8, 0xd8, 0xa9, 0xfe];
        bus.wram[0x10000..0x10006].copy_from_slice(&greeting);
        for lang in [LocLanguage::RussianRwe, LocLanguage::UkrainianRwe] {
            loc.lang = lang;
            cpu.pc = 0x7f06;
            cpu.y = 0;
            bus.wram[0x95f] = 0;
            assert!(loc.try_intercept_text_line(&mut cpu, &mut bus));
            assert_eq!(cpu.y, 5);
            assert_eq!(&bus.wram[0x10000..0x10006], &greeting);
        }
    }

    #[test]
    fn commander_address_and_kana_battle_call_are_contextual() {
        let mut rom = vec![0; 0x20000];
        rom[0xffd5] = 0x21;
        let mut loc = LocalizationEngine::new();
        let encode = |s: &str| s.chars().map(|c| crate::names::encode(c).unwrap()).collect::<Vec<_>>();
        for (lang, address, call, imitation) in [
            (LocLanguage::RussianRwe, "командир.", "Король Каны!", "королю Каны!"),
            (LocLanguage::UkrainianRwe, "командире.", "Королю Кани!", "короля Кани!"),
        ] {
            loc.lang = lang;
            assert_eq!(loc.battle_label("KING OF KANA!!"), Some(call));
            assert_eq!(loc.lookup("KING OF KANA!!"), Some(imitation));
            for (previous, text) in [("will serve in particular  ", address), ("Matelight.", "Командир.")] {
                let mut bus = SnesBus::new(crate::RomImage::from_bytes(rom.clone()).unwrap());
                let mut cpu = Cpu65816::new();
                cpu.pbr = 0xda;
                cpu.pc = 0x7f06;
                bus.wram[0x78] = 0x7f;
                let mut line = encode(previous);
                line.push(0xfe);
                cpu.y = line.len() as u16;
                line.extend(encode("Commander. "));
                line.push(0xff);
                bus.wram[0x10000..0x10000+line.len()].copy_from_slice(&line);
                let mut expected = SnesBus::new(crate::RomImage::from_bytes(rom.clone()).unwrap());
                assert!(render_vwf_cyrillic_to_wram(&mut expected, text, 0));
                assert!(loc.try_intercept_text_line(&mut cpu, &mut bus));
                assert_eq!(cpu.y as usize, line.len()-1);
                assert_eq!(bus.wram[0xe280..0xe680], expected.wram[0xe280..0xe680]);
            }
        }
    }

    #[test]
    fn direct_addresses_depend_on_following_line() {
        let mut rom = vec![0; 0x20000];
        rom[0xffd5] = 0x21;
        let mut loc = LocalizationEngine::new();
        for lang in [LocLanguage::RussianRwe, LocLanguage::UkrainianRwe] {
            loc.lang = lang;
            let princess = [0xc8,17,8,13,2,4,18,18,0xa7,0xef,0xfe];
            let dragons = [0xc3,8,13,6,0xef,0xbc,17,0x26,6,14,13,18,0xd8,0xef,0xef,0xfe];
            let how = [0xc0,14,22,0xef,0x26,17,4,0xef,24,14,20,0xa7,0xfe];
            let join = [0xc2,14,8,13,0xef,24,14,20,17,0xef,5,14,17,2,4,18,0xa5,0xfe];
            for (first, second, key) in [
                (&princess[..], &how[..], "PRINCESS? {GREETING}"),
                (&princess[..], &join[..], "PRINCESS?"),
                (&dragons[..], &join[..], "KING DRAGONS!! {SUMMONS}"),
                (&dragons[..], &how[..], "KING DRAGONS!!"),
            ] {
                let mut bus = SnesBus::new(crate::RomImage::from_bytes(rom.clone()).unwrap());
                let mut cpu = Cpu65816::new();
                cpu.pbr = 0xda;
                cpu.pc = 0x7f06;
                cpu.y = 0;
                bus.wram[0x78] = 0x7f;
                let line = [first, second].concat();
                bus.wram[0x10000..0x10000+line.len()].copy_from_slice(&line);
                let mut expected = SnesBus::new(crate::RomImage::from_bytes(rom.clone()).unwrap());
                render_vwf_cyrillic_to_wram(&mut expected, loc.lookup(key).unwrap(), 0);
                assert!(loc.try_intercept_text_line(&mut cpu, &mut bus));
                assert_eq!(cpu.y as usize, first.len()-1);
                assert_eq!(bus.wram[0x95f], expected.wram[0x95f]);
            }
        }
    }

    #[test]
    fn teid_ether_reward_has_translations() {
        let bytes = [0xbe,0x0e,0x14,0x0d,0x03,0xef,0xb4,0xaa,0xbd,0xcc,0xc0,0xbd,0xca,0xab,0xd3];
        let key = decode_vwf_line(&bytes).to_uppercase();
        assert_eq!(key, "FOUND 5[ETHER].");
        let mut loc = LocalizationEngine::new();
        for (lang, word) in [(LocLanguage::RussianRwe,"эфира"), (LocLanguage::UkrainianRwe,"ефіру")] {
            loc.lang = lang;
            assert!(loc.lookup(&key).unwrap().contains(word));
        }
    }

    #[test]
    fn choice_gutter_survives_translation() {
        let mut rom = vec![0; 0x20000];
        rom[0xffd5] = 0x21;
        let mut bus = SnesBus::new(crate::RomImage::from_bytes(rom).unwrap());
        let mut loc = LocalizationEngine::new();
        let mut cpu = Cpu65816::new();
        bus.wram[0x76..0x79].copy_from_slice(&[0, 0x40, 0x7e]);
        // Two selectable rows: " Yes" and " No ".
        bus.wram[0x4000..0x400a].copy_from_slice(&[
            0xef, 0xd1, 4, 18, 0xfe, 0xef, 0xc6, 14, 0xef, 0xfd,
        ]);
        for lang in [LocLanguage::RussianRwe, LocLanguage::UkrainianRwe] {
            loc.lang = lang;
            for row in 0..2 {
                cpu.pbr = 0xda;
                cpu.pc = 0x7f06;
                cpu.y = (row * 5) as u16;
                bus.wram[0x95f] = 1;
                bus.wram[0x960] = row as u8;
                let pos = 0xe280 + row * 0x400 + 32;
                bus.wram[pos..pos + 96].fill(255);
                assert!(loc.try_intercept_text_line(&mut cpu, &mut bus));
                assert_eq!(cpu.y as usize, row * 5 + 4);
                assert!(bus.wram[pos..pos + 64].iter().all(|&v| v == 0));
                assert!(bus.wram[pos + 64..pos + 96].iter().any(|&v| v != 0));
            }
        }
        assert_eq!(line_indent(&[0xd1, 4, 18]), 0);
        assert!(choice_terminator(&[0xfe,0xef,1,0xfe,0xef,2,0xfd]));
        assert!(!choice_terminator(&[0xfe,0xef,1,0xff,0xfd]));
        assert!(!choice_terminator(&[0xfe,0xf4,0,0xfd]));
        assert_eq!(line_indent(&[0xef, 0xef, 0xd1]), 16);
    }
}

#[test]
fn item_targets_share_save_maps_but_translate_names_and_stats() {
    let mut loc = LocalizationEngine::new();
    let mut ppu = crate::ppu::Ppu::new();
    ppu.bgmode = 9;
    ppu.obsel = 3;
    for (reg, value) in [(0x2107,0x38),(0x2108,0x53),(0x2109,0x4a),(0x210b,0x10)] {
        ppu.write_reg(reg, value);
    }
    assert!(ppu.save_maps() && ppu.squad_maps());
    for member in [0, 3] {
        let start = 0x5033 + member * 6 * 32;
        ppu.vram[start..start+3].copy_from_slice(&[0x20ba,0x20d1,0x20cd]);
        ppu.vram[start+7..start+9].copy_from_slice(&[0x28c4,0x28ce]);
        ppu.vram[start+64..start+67].copy_from_slice(&[0x28c0,0x28c8,0x28d4]);
        ppu.vram[start+96..start+99].copy_from_slice(&[0x28cb,0x28c8,0x28d4]);
        let at = start - 0x4800;
        for (lang, level) in [(LocLanguage::RussianRwe,'У'),(LocLanguage::UkrainianRwe,'Р')] {
            loc.lang = lang;
            loc.prepare_battle_tiles(&mut ppu);
            for (off, ch) in [(0,'Б'),(7,level),(64,'З'),(96,'С')] {
                assert_eq!(ppu.labels[at+off].unwrap().1, cyrillic_glyph_8x8(ch));
            }
            for off in [9, 66, 68, 98, 100] {
                assert!(ppu.labels[at+off].is_none());
            }
        }
        let mut slots = [0xff; 16];
        for (i, c) in "ABCDEFGX".chars().enumerate() {
            slots[i] = crate::names::encode(c).unwrap();
            if i < 7 { ppu.vram[start+i] = 0x2000 | u16::from(slots[i]); }
        }
        loc.prepare_battle_tiles_with_names(&mut ppu, &slots);
        let last = ppu.labels[at+6].unwrap().1;
        assert!(last.iter().any(|&bits| bits != 0));
        assert!(last.iter().all(|&bits| bits & 0x0f == 0));
        ppu.vram[start..start+101].fill(0);
    }
}

#[test]
fn deployment_takes_priority_over_save_map_layout() {
    let mut loc=LocalizationEngine::new();
    let mut ppu=crate::ppu::Ppu::new();
    ppu.bgmode=9;
    ppu.obsel=3;
    ppu.write_reg(0x2107,0x38);
    ppu.write_reg(0x2108,0x50);
    ppu.write_reg(0x210b,0x10);
    ppu.write_reg(0x2109,0x48);
    assert!(ppu.save_maps());
    ppu.vram[0x4862..0x4867].copy_from_slice(&[0x2053,0x20a1,0x204f,0x2099,0x20a1]);
    ppu.vram[0x4ae3..0x4ae8].copy_from_slice(&[0x2040,0x207d,0x204c,0x203a,0x2036]);
    ppu.vram[0x50f7..0x50f9].copy_from_slice(&[0x28c4,0x28ce]);
    for lang in [LocLanguage::RussianRwe,LocLanguage::UkrainianRwe] {
        loc.lang=lang;
        loc.prepare_battle_tiles(&mut ppu);
        assert!(ppu.labels[0x8f7].is_some());
        assert!(ppu.labels[0x2e3].is_some());
        assert!(ppu.labels[31*32+8].is_none());
    }
}

#[test]
fn dragon_order_is_localized_without_changing_vram() {
    let mut loc=LocalizationEngine::new();
    let mut ppu=crate::ppu::Ppu::new();
    ppu.bgmode=9;
    ppu.obsel=3;
    let command=[0x2368,0x2369,0x236a,0x23ef,0x23ef,0x23ef];
    ppu.vram[0x4800..0x4806].copy_from_slice(&command);
    loc.lang=LocLanguage::RussianRwe;
    loc.prepare_battle_tiles(&mut ppu);
    let ru=ppu.labels[..6].to_vec();
    assert!(ru.iter().all(Option::is_some));
    loc.lang=LocLanguage::UkrainianRwe;
    loc.prepare_battle_tiles(&mut ppu);
    assert_ne!(ru,ppu.labels[..6]);
    loc.lang=LocLanguage::Off;
    loc.prepare_battle_tiles(&mut ppu);
    assert!(ppu.labels.is_empty());
    assert_eq!(ppu.vram[0x4800..0x4806],command);
}

#[test]
fn battle_dictionary_has_both_languages_and_renderable_glyphs() {
    let loc=LocalizationEngine::new();
    assert!(!loc.battle.is_empty());
    for (key,pair) in &loc.battle {
        for text in pair {
            assert!(!text.trim().is_empty(),"{key}");
            for c in text.chars().filter(|c|!c.is_whitespace()) {
                assert_ne!(cyrillic_glyph_8x8(c),[0;8],"{key} / {c}");
            }
        }
    }
}

#[test]
fn casters_and_dragons_have_distinct_name_layouts() {
    let mut loc=LocalizationEngine::new();
    let mut ppu=crate::ppu::Ppu::new();
    ppu.bgmode=9;
    ppu.obsel=3;
    let row=&mut ppu.vram[0x5800..0x5820];
    row.fill(0x22ef);
    row[17]=0x22d5;
    row[21]=0x22d6;
    row[27]=0x22d7;
    for (i,c) in "SENDAC SORCEROR".chars().enumerate() {
        row[i+1]=0x2200|u16::from(crate::names::encode(c).unwrap());
    }
    for lang in [LocLanguage::RussianRwe,LocLanguage::UkrainianRwe] {
        loc.lang=lang;
        loc.prepare_battle_tiles(&mut ppu);
        assert_eq!(ppu.labels[0x1001].unwrap().1,cyrillic_glyph_8x8('С'));
        assert!(ppu.labels[0x1008..0x1010].iter().all(Option::is_some));
    }
    let mut hero = [0xff; 16];
    ppu.vram[0x5801..0x5808].fill(0x22ef);
    for (i,c) in "FIRE".chars().enumerate() {
        hero[i] = crate::names::encode(c).unwrap();
        ppu.vram[0x5801+i] = 0x2200 | u16::from(hero[i]);
    }
    for lang in [LocLanguage::RussianRwe, LocLanguage::UkrainianRwe] {
        loc.lang = lang;
        loc.prepare_battle_tiles_with_names(&mut ppu, &hero);
        assert_eq!(ppu.labels[0x1001].unwrap().1, cyrillic_glyph_8x8('F'));
        assert_eq!(loc.battle_label("FIRE"), Some(if lang == LocLanguage::RussianRwe { "Огонь" } else { "Вогонь" }));
    }
    ppu.vram[0x5801..0x5811].fill(0x22ef);
    for (i,c) in "SALAMAND".chars().enumerate() {
        ppu.vram[0x5801+i]=0x2200|u16::from(crate::names::encode(c).unwrap());
    }
    loc.prepare_battle_tiles(&mut ppu);
    assert_eq!(ppu.labels[0x100a].unwrap().1,cyrillic_glyph_8x8('р'));
    ppu.vram[0x5801..0x5811].fill(0x22ef);
    for (i,c) in "FIRE".chars().enumerate() {
        ppu.vram[0x5801+i]=0x2200|u16::from(crate::names::encode(c).unwrap());
    }
    loc.prepare_battle_tiles(&mut ppu);
    assert_eq!(ppu.labels[0x1001].unwrap().1,cyrillic_glyph_8x8('F'));
    for lang in [LocLanguage::RussianRwe, LocLanguage::UkrainianRwe] {
        loc.lang = lang;
        for name in DRAGON_NAMES {
            ppu.vram[0x5801..0x5811].fill(0x22ef);
            for (i,c) in name.chars().enumerate() {
                ppu.vram[0x5801+i] = 0x2200 | u16::from(crate::names::encode(c).unwrap());
            }
            let text = loc.lookup(name).unwrap();
            assert!(text.chars().count()*8 <= 16*8-4);
            let stats = ppu.vram[0x5811..0x5820].to_vec();
            loc.prepare_battle_tiles(&mut ppu);
            for (i,c) in text.chars().enumerate() {
                assert_eq!(ppu.labels[0x1001+i].unwrap().1, cyrillic_glyph_8x8(c));
            }
            assert_eq!(&ppu.vram[0x5811..0x5820], stats.as_slice());
        }
    }
}

#[test]
fn victory_caption_has_a_localized_subtitle() {
    let mut loc=LocalizationEngine::new();
    let mut ppu=crate::ppu::Ppu::new();
    ppu.bgmode=9;
    ppu.obsel=3;
    ppu.vram[0x5004..0x500e].copy_from_slice(
        &[0x2000,0x2001,0x2002,0x2003,0x2004,0x2005,0x200f,0x200a,0x200b,0x2008]);
    loc.lang=LocLanguage::RussianRwe;
    loc.prepare_battle_tiles(&mut ppu);
    let ru=ppu.phase_ink.clone();
    assert!(ru[48*96..].contains(&1));
    loc.lang=LocLanguage::UkrainianRwe;
    loc.prepare_battle_tiles(&mut ppu);
    assert_ne!(ru[..48*96],ppu.phase_ink[..48*96]);
    assert_ne!(ru[48*96..],ppu.phase_ink[48*96..]);
    ppu.vram[0x500d]=0;
    loc.prepare_battle_tiles(&mut ppu);
    assert!(ppu.phase_ink.is_empty());
}

#[test]
fn phase_captions_follow_language_without_touching_tiles() {
    let mut loc=LocalizationEngine::new();
    let mut ppu=crate::ppu::Ppu::new();
    ppu.bgmode=9;
    ppu.obsel=3;
    ppu.vram[0x5009..0x500e].copy_from_slice(&[0x2000,0x2006,0x2002,0x2007,0x2004]);
    for prefix in [[0x2000,0x2001,0x2002,0x2003,0x2004,0x2005],
                    [0x200f,0x2004,0x2008,0x2004,0x2009,0x2003]] {
        ppu.vram[0x5002..0x5008].copy_from_slice(&prefix);
        loc.lang=LocLanguage::RussianRwe;
        loc.prepare_battle_tiles(&mut ppu);
        let ru=ppu.phase_ink.clone();
        assert!(ru.contains(&1));
        loc.lang=LocLanguage::UkrainianRwe;
        loc.prepare_battle_tiles(&mut ppu);
        assert_ne!(ru,ppu.phase_ink);
        loc.lang=LocLanguage::Off;
        loc.prepare_battle_tiles(&mut ppu);
        assert!(ppu.phase_ink.is_empty());
        assert_eq!(ppu.vram[0x5002..0x5008],prefix);
    }
}


#[test]
fn arena_highlight_and_rewards_preserve_totals() {
    let mut loc=LocalizationEngine::new();
    let mut ppu=crate::ppu::Ppu::new();
    ppu.bgmode=10;
    ppu.obsel=0x63;
    let base=0x5c00;
    ppu.vram[base..base+3].copy_from_slice(&[0x394d,0x3964,0x3960]);
    ppu.vram[base+32..base+38].copy_from_slice(&[0x396c,0x396d,0x3812,0x38cc,0x38cd,0x38ce]);
    ppu.vram[base+64..base+70].copy_from_slice(&[0x38a4,0x38a6,0x38a2,0x3812,0x38b2,0x38fe]);
    let before=ppu.vram[base..base+96].to_vec();
    let i=base-0x4800;
    for language in [LocLanguage::RussianRwe,LocLanguage::UkrainianRwe] {
        loc.lang=language;
        loc.prepare_battle_tiles(&mut ppu);
        assert!(ppu.labels[i..i+3].iter().all(Option::is_some));
        assert!(ppu.labels[i+32..i+38].iter().all(Option::is_some));
        assert!(ppu.labels[i+64..i+67].iter().all(Option::is_none));
        assert!(ppu.labels[i+68..i+70].iter().all(Option::is_some));
        assert_eq!(before,ppu.vram[base..base+96]);
    }
    loc.lang=LocLanguage::Off;
    loc.prepare_battle_tiles(&mut ppu);
    assert!(ppu.labels.is_empty());
}

#[test]
fn arena_description_requires_the_complete_tilemap() {
    use crate::rom::{RomImage, HIROM_HEADER_OFFSET};
    let mut rom=vec![0;0x10000];
    rom[HIROM_HEADER_OFFSET..HIROM_HEADER_OFFSET+14].copy_from_slice(b"Bahamut Lagoon");
    rom[HIROM_HEADER_OFFSET+0x15]=0x31;
    rom[0x2000..0x200b].copy_from_slice(&[0xbe,0xc1,0xca,0xbd,0xef,0xc5,0xb9,0xbf,0xc1,0xbb,0xff]);
    rom[0x88b7..0x88c8].copy_from_slice(&[0xc1,0xd6,0x0b,0x0b,0xef,1,0x11,4,0x26,0x0a,0xef,0x13,7,8,0x12,0xa6,0xfc]);
    let mut bus=SnesBus::new(RomImage::from_bytes(rom).unwrap());
    bus.ppu.bgmode=10;
    bus.ppu.obsel=0x63;
    bus.wram[0x5e..0x61].copy_from_slice(&[0,0x20,0xee]);
    for x in 0..28 {
        bus.ppu.vram[0x62c2+x]=0x2018+x as u16*2;
        bus.ppu.vram[0x62e2+x]=0x2019+x as u16*2;
    }
    let mut loc=LocalizationEngine::new();
    let mut rendered=Vec::new();
    for language in [LocLanguage::RussianRwe,LocLanguage::UkrainianRwe] {
        loc.lang=language;
        loc.prepare_battle_tiles(&mut bus.ppu);
        loc.arena_description(&mut bus);
        assert_eq!(bus.ppu.labels.iter().flatten().count(),56);
        rendered.push(bus.ppu.labels.clone());
    }
    assert_ne!(rendered[0],rendered[1]);
    bus.ppu.vram[0x62fd]=0;
    loc.prepare_battle_tiles(&mut bus.ppu);
    loc.arena_description(&mut bus);
    assert!(bus.ppu.labels.iter().all(Option::is_none));
    bus.wram[0x5e..0x61].copy_from_slice(&[0xb7,0x88,0xdd]);
    for x in 0..30 {
        bus.ppu.vram[0x4461+x]=0x2098+x as u16*2;
        bus.ppu.vram[0x4481+x]=0x2099+x as u16*2;
    }
    loc.arena_description(&mut bus);
    assert_eq!(bus.ppu.labels.iter().flatten().count(),60);
    bus.ppu.vram[0x449e]=0;
    loc.prepare_battle_tiles(&mut bus.ppu);
    loc.arena_description(&mut bus);
    assert!(bus.ppu.labels.iter().all(Option::is_none));
}

#[test]
fn ship_name_uses_player_spelling_in_both_languages() {
    let mut loc = LocalizationEngine::new();
    let encode = |s: &str| s.chars().map(|c| crate::names::encode(c).unwrap()).collect::<Vec<_>>();
    for lang in [LocLanguage::RussianRwe, LocLanguage::UkrainianRwe] {
        loc.lang = lang;
        // A hashed pack cannot supply the source key for template lookup through iteration.
        for key in ["ON FARENHEIT.", "YOU ARE ON FARENHEIT...", "FRONT OF FARENHEIT!!"] {
            let text = loc.lookup(key).unwrap();
            assert!(loc.ship_line(key, text, &encode("FARENEIT")).is_none());
            let line = loc.ship_line(key, text, &encode("Луна")).unwrap();
            assert!(line.contains("Луна") && !line.contains("{SHIP}"), "{key}: {line}");
            for ending in ["а", "е", "і", "ом"] {
                assert!(!line.contains(&format!("Луна{ending}")), "{key}: {line}");
            }
        }
        assert_eq!(loc.ship_line("FARENHEIT!!", "Фаренгейт!", &encode("FIRE")).unwrap(), "FIRE!");
    }
}

#[test]
fn short_save_titles_fit_the_slot() {
    for n in 1..=26 {
        let first = if n < 10 { 0x28af + n } else { 0x28af + n / 10 };
        let second = if n < 10 { 0 } else { 0x28af + n % 10 };
        for uk in [false, true] {
            assert!(save_chapter_title(first, second, uk).unwrap().chars().count() <= 16);
        }
    }
    assert_eq!(save_chapter_title(0x28b1, 0, true), Some("Легенда"));
    assert_eq!(save_chapter_title(0, 0, false), None);
    assert_eq!(save_chapter_title(0x28b8, 0x28b8, true), None);
}

#[test]
fn shop_captions_preserve_prices_and_cursor() {
    let mut loc = LocalizationEngine::new();
    let mut ppu = crate::ppu::Ppu::new();
    ppu.bgmode = 9;
    ppu.obsel = 3;
    ppu.write_reg(0x2108, 0x50);
    ppu.write_reg(0x2109, 0x48);
    ppu.vram[0x4864..0x4866].copy_from_slice(&[0x2034, 0x205e]);
    ppu.vram[0x48a4..0x48a6].copy_from_slice(&[0x205e, 0x2070]);
    ppu.vram[0x49a4..0x49a8].copy_from_slice(&[0x20c4, 0x20c7, 0x20c6, 0x20bf]);
    ppu.vram[0x49ad..0x49b1].copy_from_slice(&[0x20b0, 0x20af, 0x20af, 0x20af]);
    for language in [LocLanguage::RussianRwe, LocLanguage::UkrainianRwe] {
        loc.lang = language;
        loc.prepare_battle_tiles(&mut ppu);
        assert!(ppu.labels[0x63].is_none());
        assert_eq!(ppu.labels[0x64].unwrap().1, cyrillic_glyph_8x8('К'));
        assert!(ppu.labels[0x1a4].is_some());
        assert!(ppu.labels[0x1ac..0x1b1].iter().all(Option::is_none));
    }
}

#[test]
fn equipment_panel_is_not_a_save_slot() {
    let mut loc = LocalizationEngine::new();
    let mut ppu = crate::ppu::Ppu::new();
    ppu.bgmode = 9;
    ppu.obsel = 3;
    ppu.write_reg(0x2107, 0x38);
    ppu.write_reg(0x2108, 0x50);
    ppu.write_reg(0x2109, 0x48);
    ppu.write_reg(0x210b, 0x10);
    assert!(ppu.save_maps());
    ppu.vram[0x5271..0x5275].copy_from_slice(&[0x283c,0x285e,0x283a,0x2836]);
    ppu.vram[0x5278..0x527a].copy_from_slice(&[0x20b3,0x20b8]);
    ppu.vram[0x527c..0x527e].copy_from_slice(&[0x24b4,0x24b7]);
    for language in [LocLanguage::RussianRwe, LocLanguage::UkrainianRwe] {
        loc.lang = language;
        loc.prepare_battle_tiles(&mut ppu);
        assert_eq!(ppu.labels[0xa71].unwrap().1, cyrillic_glyph_8x8('А'));
        assert!(ppu.labels[0xa78..0xa7e].iter().all(Option::is_none));
        assert!(ppu.labels[0xab1].is_some());
    }
}
