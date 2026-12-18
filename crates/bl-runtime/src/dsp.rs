/// S-DSP 8-voice BRR audio synthesizer (32 kHz stereo output).
#[derive(Clone)]
struct Voice {
    brr_addr: u16,
    brr_header: u8,
    buf: [i16; 16],
    buf_pos: usize,
    old1: i16,
    old2: i16,
    pitch_counter: u16,
    env: i32, // 0..2047
    env_mode: EnvMode,
    env_counter: u32,
    keyed_on: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum EnvMode {
    Attack,
    Decay,
    Sustain,
    Release,
}

impl Default for Voice {
    fn default() -> Self {
        Self {
            brr_addr: 0,
            brr_header: 0,
            buf: [0; 16],
            buf_pos: 0,
            old1: 0,
            old2: 0,
            pitch_counter: 0,
            env: 0,
            env_mode: EnvMode::Release,
            env_counter: 0,
            keyed_on: false,
        }
    }
}

pub struct SnesDsp {
    pub regs: [u8; 128],
    voices: [Voice; 8],
    pub sample_buf: Vec<i16>, // interleaved stereo L, R at 32000 Hz
    effects: Vec<i16>,
    cycle_acc: u32,
}

impl Default for SnesDsp {
    fn default() -> Self {
        Self::new()
    }
}

impl SnesDsp {
    pub fn new() -> Self {
        let mut regs = [0u8; 128];
        regs[0x6C] = 0xE0; // FLG: reset + mute + echo disable
        Self {
            regs,
            voices: std::array::from_fn(|_| Voice::default()),
            sample_buf: Vec::with_capacity(2048),
            effects: Vec::with_capacity(2048),
            cycle_acc: 0,
        }
    }

    pub fn read(&self, addr: u8) -> u8 {
        self.regs[(addr & 0x7F) as usize]
    }

    pub fn write(&mut self, addr: u8, val: u8, aram: &[u8; 0x10000]) {
        if (addr & 0x80) != 0 {
            return;
        }
        let a = (addr & 0x7F) as usize;
        self.regs[a] = val;

        if a == 0x4C && val != 0 {
            // KON: Key On
            let dir_base = (self.regs[0x5D] as u16) << 8;
            for v in 0..8 {
                if (val & (1 << v)) != 0 {
                    let srcn = self.regs[v * 0x10 + 4] as u16;
                    let entry = dir_base.wrapping_add(srcn * 4) as usize;
                    let start = u16::from_le_bytes([
                        aram[entry & 0xFFFF],
                        aram[(entry + 1) & 0xFFFF],
                    ]);
                    let voice = &mut self.voices[v];
                    voice.brr_addr = start;
                    voice.buf = [0; 16];
                    voice.buf_pos = 0;
                    voice.old1 = 0;
                    voice.old2 = 0;
                    voice.pitch_counter = 0;
                    voice.env = 0;
                    voice.env_mode = EnvMode::Attack;
                    voice.keyed_on = true;
                    self.regs[0x7C] &= !(1 << v); // clear ENDX
                    Self::decode_brr_block(voice, aram);
                }
            }
        } else if a == 0x5C && val != 0 {
            // KOF: Key Off
            for v in 0..8 {
                if (val & (1 << v)) != 0 {
                    self.voices[v].env_mode = EnvMode::Release;
                }
            }
        } else if a == 0x7C {
            self.regs[0x7C] = 0; // any write clears ENDX
        }
    }

    /// Advance S-DSP by `spc_cycles` (SPC700 runs at 1.024 MHz, DSP outputs 1 sample per 32 SPC cycles = 32 kHz).
    pub fn tick(&mut self, spc_cycles: u32, aram: &[u8; 0x10000]) {
        self.cycle_acc += spc_cycles;
        while self.cycle_acc >= 32 {
            self.cycle_acc -= 32;
            let (l, r, fx_l, fx_r) = self.render_sample(aram);
            if self.sample_buf.len() < 32768 {
                self.sample_buf.push(l);
                self.sample_buf.push(r);
                self.effects.extend_from_slice(&[fx_l, fx_r]);
            }
        }
    }

    pub fn take_samples(&mut self) -> Vec<i16> {
        self.effects.clear();
        std::mem::take(&mut self.sample_buf)
    }

    /// Both streams cover the same DSP ticks. Only use the isolated stream
    /// with the verified Bahamut Lagoon driver.
    pub fn take_mix(&mut self) -> (Vec<i16>, Vec<i16>) {
        (std::mem::take(&mut self.sample_buf), std::mem::take(&mut self.effects))
    }

    fn decode_brr_block(v: &mut Voice, aram: &[u8; 0x10000]) {
        let addr = v.brr_addr as usize;
        let hdr = aram[addr & 0xFFFF];
        v.brr_header = hdr;
        let shift = (hdr >> 4) & 0x0F;
        let filter = (hdr >> 2) & 0x03;

        let mut samples = [0i16; 16];
        for i in 0..8 {
            let b = aram[(addr + 1 + i) & 0xFFFF];
            let nibs = [((b >> 4) as i8) << 4 >> 4, ((b & 0x0F) as i8) << 4 >> 4];
            for (j, nib) in nibs.into_iter().enumerate() {
                let mut s: i32 = if shift <= 12 {
                    ((nib as i32) << shift) >> 1
                } else {
                    if nib < 0 { -2048 } else { 0 }
                };
                let o1 = v.old1 as i32;
                let o2 = v.old2 as i32;
                s += match filter {
                    1 => o1 + ((-o1) >> 4),
                    2 => (o1 << 1) + ((-o1 * 3) >> 5) - o2 + (o2 >> 4),
                    3 => (o1 << 1) + ((-o1 * 13) >> 6) - o2 + ((o2 * 3) >> 4),
                    _ => 0,
                };
                let clamped = s.clamp(-32768, 32767) as i16;
                v.old2 = v.old1;
                v.old1 = clamped;
                samples[i * 2 + j] = clamped;
            }
        }
        v.buf = samples;
        v.brr_addr = v.brr_addr.wrapping_add(9);
    }

    fn render_sample(&mut self, aram: &[u8; 0x10000]) -> (i16, i16, i16, i16) {
        let flg = self.regs[0x6C];
        if (flg & 0xC0) != 0 {
            return (0, 0, 0, 0);
        }

        // SPC direct page $4A is the active effect voice mask. Voices are
        // borrowed from the score and returned during playback.
        let effect_mask = aram[0x4a];
        let (mut fx_l, mut fx_r) = (0i32, 0i32);
        let mut mix_l: i32 = 0;
        let mut mix_r: i32 = 0;
        let dir_base = (self.regs[0x5D] as u16) << 8;

        for vi in 0..8 {
            let base = vi * 0x10;
            let voice = &mut self.voices[vi];
            if !voice.keyed_on {
                continue;
            }

            let pitch = (self.regs[base + 2] as u16)
                | (((self.regs[base + 3] as u16) & 0x3F) << 8);

            // Envelope step
            let adsr1 = self.regs[base + 5];
            let adsr2 = self.regs[base + 6];
            let gain = self.regs[base + 7];
            voice.env_counter = voice.env_counter.wrapping_add(1);
            match voice.env_mode {
                EnvMode::Release => {
                    voice.env = (voice.env - 8).max(0);
                    if voice.env == 0 {
                        voice.keyed_on = false;
                    }
                }
                _ if (adsr1 & 0x80) == 0 => {
                    // GAIN mode
                    if (gain & 0x80) == 0 {
                        voice.env = ((gain & 0x7F) as i32) << 4;
                    } else {
                        let mode = (gain >> 5) & 3;
                        let rate = (gain & 0x1F) as u32;
                        if rate > 0 && (voice.env_counter % (32 - rate).max(1)) == 0 {
                            match mode {
                                0 => voice.env = (voice.env - 32).max(0),
                                1 => voice.env -= ((voice.env - 1) >> 8) + 1,
                                2 => voice.env = (voice.env + 32).min(2047),
                                _ => {
                                    let step = if voice.env < 0x600 { 32 } else { 8 };
                                    voice.env = (voice.env + step).min(2047);
                                }
                            }
                        }
                    }
                }
                EnvMode::Attack => {
                    let ar = (adsr1 & 0x0F) as u32;
                    let step = if ar == 15 { 1024 } else { 32 };
                    if (voice.env_counter % (16 - ar).max(1)) == 0 {
                        voice.env += step;
                        if voice.env >= 2047 {
                            voice.env = 2047;
                            voice.env_mode = EnvMode::Decay;
                        }
                    }
                }
                EnvMode::Decay => {
                    let dr = ((adsr1 >> 4) & 7) as u32;
                    let sl = ((((adsr2 >> 5) & 7) as i32) + 1) << 8;
                    if (voice.env_counter % (16 - dr * 2).max(1)) == 0 {
                        voice.env -= ((voice.env - 1) >> 8) + 1;
                        if voice.env <= sl {
                            voice.env_mode = EnvMode::Sustain;
                        }
                    }
                }
                EnvMode::Sustain => {
                    let sr = (adsr2 & 0x1F) as u32;
                    if sr > 0 && (voice.env_counter % (32 - sr).max(1)) == 0 {
                        voice.env = (voice.env - (((voice.env - 1) >> 8) + 1)).max(0);
                    }
                }
            }

            let s0 = voice.buf[voice.buf_pos] as i32;
            let s1 = voice.buf[(voice.buf_pos + 1).min(15)] as i32;
            let frac = (voice.pitch_counter & 0x0FFF) as i32;
            let interp = s0 + (((s1 - s0) * frac) >> 12);
            let out = (interp * voice.env) >> 11;

            self.regs[base + 8] = (voice.env >> 4) as u8;
            self.regs[base + 9] = (out >> 8) as u8;

            let vol_l = self.regs[base] as i8 as i32;
            let vol_r = self.regs[base + 1] as i8 as i32;
            let l = (out * vol_l) >> 7;
            let r = (out * vol_r) >> 7;
            mix_l += l;
            mix_r += r;
            if effect_mask & (1 << vi) != 0 {
                fx_l += l;
                fx_r += r;
            }

            let next_pc = voice.pitch_counter as u32 + pitch as u32;
            let advance = (next_pc >> 12) as usize;
            voice.pitch_counter = (next_pc & 0x0FFF) as u16;
            voice.buf_pos += advance;
            if voice.buf_pos >= 16 {
                voice.buf_pos -= 16;
                let end_bit = (voice.brr_header & 1) != 0;
                let loop_bit = (voice.brr_header & 2) != 0;
                if end_bit {
                    self.regs[0x7C] |= 1 << vi;
                    if loop_bit {
                        let srcn = self.regs[base + 4] as u16;
                        let entry = dir_base.wrapping_add(srcn * 4) as usize;
                        voice.brr_addr = u16::from_le_bytes([
                            aram[(entry + 2) & 0xFFFF],
                            aram[(entry + 3) & 0xFFFF],
                        ]);
                    } else {
                        voice.env = 0;
                        voice.keyed_on = false;
                        continue;
                    }
                }
                Self::decode_brr_block(voice, aram);
            }
        }

        let mvol_l = self.regs[0x0C] as i8 as i32;
        let mvol_r = self.regs[0x1C] as i8 as i32;
        let out_l = ((mix_l * mvol_l) >> 7).clamp(-32768, 32767) as i16;
        let out_r = ((mix_r * mvol_r) >> 7).clamp(-32768, 32767) as i16;
        (out_l, out_r,
         ((fx_l * mvol_l) >> 7).clamp(-32768, 32767) as i16,
         ((fx_r * mvol_r) >> 7).clamp(-32768, 32767) as i16)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn borrowed_voice_returns_to_score_without_leaking_music() {
        let mut dsp = SnesDsp::new();
        let mut ram = [0; 65536];
        dsp.regs[0x6c] = 0;
        dsp.regs[0x0c] = 127;
        dsp.regs[0x1c] = 127;
        for vi in [1, 6] {
            dsp.voices[vi].keyed_on = true;
            dsp.voices[vi].env_mode = EnvMode::Sustain;
            dsp.voices[vi].buf.fill(2048);
            dsp.regs[vi*16+7] = 127;
            dsp.regs[vi*16+usize::from(vi==6)] = 127;
        }
        for mask in [0, 64, 0] {
            ram[0x4a] = mask;
            dsp.tick(32, &ram);
        }
        let (all, fx) = dsp.take_mix();
        assert!(all.iter().all(|&s| s > 0));
        assert_eq!(fx, [0,0,0,all[3],0,0]);
        dsp.tick(32, &ram);
        dsp.take_samples();
        assert!(dsp.take_mix().1.is_empty());
    }

    #[test]
    fn brr_keeps_last_four_samples() {
        let mut voice = Voice::default();
        let mut ram = [0; 65536];
        ram[0] = 0x10;
        ram[7] = 0x12;
        ram[8] = 0x34;
        SnesDsp::decode_brr_block(&mut voice, &ram);
        assert_eq!(&voice.buf[12..], &[1,2,3,4]);
    }
}
