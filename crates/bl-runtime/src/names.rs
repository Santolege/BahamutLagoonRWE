pub const EXTRA: &str = r#"0123456789.,!?;:+-*/=()[]<>%&#_'"|\ "#;
// One byte per glyph in the DeJap name slots. Control codes start at F0.
const PUNCT:&str=r#";+*/=()[]<>%&#_"|\"#;
pub const RU: &str = "АБВГДЕЁЖЗИЙКЛМНОПРСТУФХЦЧШЩЪЫЬЭЮЯ";
pub const UK: &str = "АБВГҐДЕЄЖЗИІЇЙКЛМНОПРСТУФХЦЧШЩЬЮЯ";
pub const EN: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";
const CYR: &str = "АБВГДЕЁЖЗИЙКЛМНОПРСТУФХЦЧШЩЪЫЬЭЮЯҐЄІЇабвгдеёжзийклмнопрстуфхцчшщъыьэюяґєії";

pub fn encode(c: char) -> Option<u8> {
    Some(match c {
        'A'..='Z' => c as u8 - b'A' + 0xb9,
        'a' => 0x26,
        'b'..='z' => c as u8 - b'a',
        '-' => 0xa1,
        '\'' => 0xd6,
        ' ' => 0xef,
        '0'..='9'=>c as u8-b'0'+0xaf,
        '.'=>0xd3, '!'=>0xd4, ','=>0xd5, ':'=>0xd7, '?'=>0xa7,
        _ if PUNCT.contains(c)=>0x8a+PUNCT.chars().position(|v|v==c)? as u8,
        _ => 0x40 + CYR.chars().position(|v| v == c)? as u8,
    })
}

pub fn decode(data: &[u8]) -> Option<String> {
    data.iter().take(8).take_while(|&&b| b < 0xf0).map(|&b| Some(match b {
        0xb9..=0xd2 => (b - 0xb9 + b'A') as char,
        0x26 => 'a',
        1..=25 => (b + b'a') as char,
        0xaf..=0xb8=>(b-0xaf+b'0') as char,
        0xd3|0xa5=>'.',0xd4=>'!',0xd5=>',',0xd7=>':',0xa7=>'?',
        0x8a..=0xa0 => PUNCT.chars().nth((b-0x8a) as usize)?,
        0xa1 => '-',
        0xd6 => '\'',
        0xef => ' ',
        0x40..=0x89 => CYR.chars().nth((b-0x40) as usize)?,
        _ => return None,
    })).collect()
}

#[test]
fn name_round_trip() {
    for alphabet in [RU, UK, EN, EXTRA, "Б'ю-Їґ"] {
        for c in alphabet.chars().chain(alphabet.to_lowercase().chars()) {
            let b = encode(c).unwrap();
            assert!(b < 0xf0);
            assert_eq!(decode(&[b,0xff]).unwrap(), c.to_string());
        }
    }
}
