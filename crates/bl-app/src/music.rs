//! Optional PCM replacements. Keep emulating the SPC even while a WAV plays.
#[path = "ost_loops.rs"]
mod ost_loops;
use std::{fs::File,io::{BufReader,Read,Seek,SeekFrom},path::PathBuf};

struct Track<R> {
    reader:R, start:u64, end:u64, pos:u64, size:usize, rate:u32,
    overlap:Vec<[i16;2]>,
    phase:u32, a:[i16;2], b:[i16;2],
}
impl<R:Read+Seek> Track<R>{
    fn open(mut reader:R)->Option<Self>{
        let len=reader.seek(SeekFrom::End(0)).ok()?;
        reader.rewind().ok()?;
        let mut head=[0;12];
        reader.read_exact(&mut head).ok()?;
        if &head[..4]!=b"RIFF" || &head[8..]!=b"WAVE" {return None;}
        let limit=u32::from_le_bytes(head[4..8].try_into().ok()?) as u64+8;
        if limit>len{return None;}
        let mut format=None;
        let mut pos=12;
        for _ in 0..128 {
            let mut header=[0;8];
            reader.seek(SeekFrom::Start(pos)).ok()?;
            reader.read_exact(&mut header).ok()?;
            pos+=8;
            let n=u32::from_le_bytes(header[4..].try_into().ok()?) as u64;
            if pos+n>limit {return None;}
            match &header[..4]{
                b"fmt " if n>=16=>{
                    let mut f=[0;16]; reader.read_exact(&mut f).ok()?;
                    let rate=u32::from_le_bytes(f[4..8].try_into().ok()?);
                    let channels=u16::from_le_bytes([f[2],f[3]]);
                    if f[..2]!=[1,0] || f[14..]!=[16,0] || !(1..=2).contains(&channels)
                        || !(8000..=192000).contains(&rate) || f[12..14]!=(channels*2).to_le_bytes(){return None;}
                    format=Some((rate,channels as usize*2));
                }
                b"data"=>{
                    let (rate,size)=format?;
                    if n==0 || n%size as u64!=0{return None;}
                    let mut t=Self {reader,start:pos,end:pos+n,pos,size,rate,overlap:Vec::new(),phase:0,a:[0;2],b:[0;2]};
                    t.prepare_loop()?;
                    t.a=t.next_frame()?;t.b=t.next_frame()?;return Some(t)
                }
                _=>()
            }
            pos+=n+(n&1);
        }
        None
    }
    fn prepare_loop(&mut self) -> Option<()> {
        let base = self.start;
        let size = self.size as u64;
        let frames = (self.end-base)/size;
        if frames < self.rate as u64 * 4 { return Some(()); }
        let mut prefix = [0;4096];
        self.reader.read_exact(&mut prefix).ok()?;
        let hash = prefix.iter().fold(0xcbf29ce484222325u64, |h,&b| {
            (h ^ b as u64).wrapping_mul(0x100000001b3)
        });
        // Cache audio immediately BEFORE the loop entry. This keeps the
        // overlap from shortening the measured musical period.
        let points = if self.rate==44100 && size==4 {
            ost_loops::points(frames,hash)
        } else { None };
        let (start,end,fade) = match points {
            Some((a,b)) if a>=1024 && a+1024<b && b<=frames => (a,b,1024),
            _ => (self.rate as u64,frames,self.rate as u64),
        };
        self.reader.seek(SeekFrom::Start(base+(start-fade)*size)).ok()?;
        let mut head=Vec::with_capacity(fade as usize);
        for _ in 0..fade { head.push(self.read_frame()?); }
        self.reader.seek(SeekFrom::Start(base)).ok()?;
        self.start=base+start*size;
        self.end=base+end*size;
        self.overlap=head;
        self.pos=base;
        Some(())
    }
    fn next_frame(&mut self)->Option<[i16;2]>{
        if self.pos==self.end {
            self.reader.seek(SeekFrom::Start(self.start)).ok()?;
            self.pos=self.start;
        }
        let mut frame=self.read_frame()?;
        let remaining=((self.end-self.pos)/self.size as u64) as usize;
        let len=self.overlap.len();
        if remaining<len {
            let i=len-1-remaining;
            for (v,head) in frame.iter_mut().zip(self.overlap[i]) {
                *v=((*v as i64*remaining as i64+head as i64*(i+1) as i64)/len as i64) as i16;
            }
        }
        Some(frame)
    }
    fn read_frame(&mut self)->Option<[i16;2]>{
        let mut bytes=[0;4];
        self.reader.read_exact(&mut bytes[..self.size]).ok()?;
        self.pos+=self.size as u64;
        let l=i16::from_le_bytes([bytes[0],bytes[1]]);
        Some([l,if self.size==2 {l}else{i16::from_le_bytes([bytes[2],bytes[3]])}])
    }
    fn render(&mut self,pcm:&mut [i16])->Option<()>{
        for pair in pcm.chunks_exact_mut(2){
            for (i,v) in pair.iter_mut().enumerate(){
                let t=self.phase as i32;
                *v=((self.a[i] as i32*(32000-t)+self.b[i] as i32*t)/32000) as i16;
            }
            self.phase+=self.rate;
            while self.phase>=32000 {
                self.phase-=32000;
                self.a=self.b;
                self.b=self.next_frame()?;
            }
        }
        Some(())
    }
}

#[derive(Default)]
pub struct Player {
    levels:Option<(u8,u8)>,
    outgoing:Option<Track<BufReader<File>>>,
    tail:Vec<i16>,
    transition:usize,
    scratch:Vec<i16>,current:Option<u8>,track:Option<Track<BufReader<File>>>,
}
impl Player {
    pub fn set_levels(&mut self, music:u8, effects:u8) {
        self.levels=Some((music.min(100),effects.min(100)));
    }
    pub fn id(ram:&[u8])->Option<u8> {
        let id=ram[0x1d04];
        (id!=0 && id!=255).then_some(id)
    }
    pub fn play(&mut self,enabled:bool,ram:&[u8],pcm:&mut [i16],effects:&[i16]){
        // The command argument at 1D01 changes with every effect.
        // 1D04 retains the track selected by the game's music driver.
        let key=if enabled {Self::id(ram)} else {None};
        if key!=self.current {
            self.current=key;
            self.outgoing=self.track.take();
            self.transition=0;
            if let Some(id)=key {
                let name=format!("track-{id:02X}.wav");
                let mut dirs=vec![PathBuf::from("assets/music")];
                // Cargo runs unit tests from crates/bl-app.
                #[cfg(test)]
                dirs.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/music"));
                if let Ok(exe)=std::env::current_exe(){
                    if let Some(d)=exe.parent(){dirs.push(d.join("assets/music"));dirs.push(d.join("../../assets/music"));}
                }
                self.track=dirs.iter().find_map(|d|Track::open(BufReader::new(File::open(d.join(&name)).ok()?)));
                eprintln!("[Music] {name} {}",if self.track.is_some(){"WAV"}else{"SNES"});
            }
        }
        if effects.len()!=pcm.len() {return;}
        let levels=self.levels.unwrap_or((100,100));
        if let Some(track)=&mut self.track {
            self.scratch.resize(pcm.len(),0);
            if track.render(&mut self.scratch).is_none(){
                self.track=None;
                self.outgoing=None;
            }
        }
        const FADE: usize = 8000; // 250 ms at 32 kHz
        if let Some(old)=&mut self.outgoing {
            self.tail.resize(pcm.len(),0);
            if old.render(&mut self.tail).is_none(){ self.outgoing=None; }
        }
        if self.track.is_none() && self.outgoing.is_none() && levels==(100,100) {return;}
        for (i,(sample,&fx)) in pcm.iter_mut().zip(effects).enumerate() {
            let native=i32::from(*sample)-i32::from(fx);
            let target=if self.track.is_some() {i32::from(self.scratch[i])*3/5} else {native};
            let step=(self.transition+i/2).min(FADE) as i32;
            let score=if step < FADE as i32 && (self.outgoing.is_some() || self.track.is_some()) {
                let previous=if self.outgoing.is_some(){i32::from(self.tail[i])*3/5}else{native};
                previous + (target-previous)*step/FADE as i32
            } else {target};
            *sample=mix_sample(score,fx,levels);
        }
        self.transition=(self.transition+pcm.len()/2).min(FADE);
        if self.transition==FADE {self.outgoing=None;}
    }
}

fn mix_sample(score:i32,fx:i16,(music,effects):(u8,u8))->i16 {
    ((score*i32::from(music)+i32::from(fx)*i32::from(effects))/100)
        .clamp(-32768,32767) as i16
}
#[cfg(test)]
mod tests{
    use super::*;
    use std::io::Cursor;
    #[test]
    fn driver_id_ignores_effects_and_disabled_player_preserves_audio(){
        let mut ram=[0u8;0x1d20];
        let mut player=Player::default();
        let mut pcm=[-4,12,256,0];
        assert_eq!(Player::id(&ram),None);
        ram[0x1d04]=0x23;
        ram[0x1d0a]=0x0e;
        assert_eq!(Player::id(&ram),Some(0x23));
        player.play(false,&ram,&mut pcm,&[0;4]);
        assert_eq!(pcm,[-4,12,256,0]);
        ram[0x1d04]=0xff;
        player.play(true,&ram,&mut pcm,&[0;4]);
        assert_eq!(pcm,[-4,12,256,0]);
    }
    #[test]
    fn effects_survive_and_sum_saturates(){
        assert_eq!(mix_sample(600,40,(100,100)),640);
        assert_eq!(mix_sample(600,40,(0,100)),40);
        assert_eq!(mix_sample(600,40,(50,0)),300);
        assert_eq!(mix_sample(19200,30000,(100,100)),32767);
        assert_eq!(mix_sample(-19200,-30000,(100,100)),-32768);
    }
    #[test]
    fn mono_interpolation_and_loop(){
        let mut bytes=b"RIFF\x28\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x80\x3e\0\0\0\x7d\0\0\x02\0\x10\0data\x04\0\0\0\0\0\x64\0".to_vec();
        let mut t=Track::open(Cursor::new(&bytes)).unwrap();
        let mut pcm=[0;10];t.render(&mut pcm).unwrap();
        assert_eq!(pcm,[0,0,50,50,100,100,50,50,0,0]);
        bytes.pop();assert!(Track::open(Cursor::new(&bytes)).is_none());
    }
}
// Requires the verified game and installed title WAV, neither is a test fixture.
#[cfg(test)]
#[test]
#[ignore = "set BL_TEST_ROM and install track-23.wav"]
fn title_confirmation_mix() {
    use bl_runtime::{loc, RomImage, SnesSystem};

    let rom = RomImage::from_file(std::env::var("BL_TEST_ROM").unwrap()).unwrap();
    assert!(rom.is_verified_build());
    let mut sys = SnesSystem::new(rom);
    sys.set_loc_language(loc::LocLanguage::RussianRwe);
    let mut player = Player::default();
    let mut wav_only = Player::default();
    let mut audible = 0;
    for frame in 0..900 {
        let pad = match frame {
            600..=605 | 840..=845 => 4096,
            _ => 0,
        };
        sys.set_joypad1(pad);
        sys.run_frame(Some(bl_game::dispatch_recompiled));
        let (mut pcm, fx) = sys.bus.apu.dsp.take_mix();
        let mut clean = pcm.clone();
        let silent = vec![0; fx.len()];
        let ram = &sys.bus.wram[..];
        player.play(true, ram, &mut pcm, &fx);
        wav_only.play(true, ram, &mut clean, &silent);
        if (500..590).contains(&frame) {
            assert!(player.track.is_some());
            assert_eq!(pcm, clean);
        }
        if (840..870).contains(&frame) && pcm != clean {
            assert_eq!(Player::id(ram), Some(0x23));
            assert!(player.track.is_some());
            audible += 1;
        }
    }
    assert!(audible > 0);
    println!("Confirmed {audible} frames of mixed confirmation sound");
}


#[test]
fn unknown_wav_continues_after_overlap() {
    let mut data=b"RIFF0000WAVEfmt \x10\0\0\0\x01\0\x01\0".to_vec();
    data.extend(8000u32.to_le_bytes());
    data.extend(16000u32.to_le_bytes());
    data.extend(b"\x02\0\x10\0data");
    data.extend(80000u32.to_le_bytes());
    for i in 0..40000u16 {data.extend(i.to_le_bytes());}
    data[4..8].copy_from_slice(&80036u32.to_le_bytes());
    let mut t=Track::open(std::io::Cursor::new(data)).unwrap();
    for _ in 2..39999 {t.next_frame().unwrap();}
    assert_eq!(t.next_frame(),Some([7999;2]));
    assert_eq!(t.next_frame(),Some([8000;2]));
}
