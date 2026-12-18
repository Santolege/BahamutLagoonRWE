//! Composite the premultiplied title art at presentation resolution.
use bl_runtime::ppu::Ppu;
const SOURCE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/title.bgra"));

#[derive(Default)]
pub struct TitleLogo {
    art: Layer,
    credits: Layer,
    pub output: Vec<u32>,
}
#[derive(Default)]
struct Layer {
    width: usize,
    height: usize,
    scaled: Vec<[u8; 4]>,
}

impl Layer {
    // Box filter once per window scale. Filtering premultiplied channels
    // keeps the edges of the wings clean against moving white clouds.
    fn prepare(&mut self, width: usize, source:&[u8]) {
        if self.width == width { return; }
        let w = u32::from_le_bytes(source[..4].try_into().unwrap()) as usize;
        let h = u32::from_le_bytes(source[4..8].try_into().unwrap()) as usize;
        assert_eq!(source.len(), 8 + w*h*4);
        self.width = width;
        self.height = (width*h+w/2)/w;
        self.scaled.clear();
        for y in 0..self.height {
            for x in 0..width {
                let mut sum = [0u32; 4];
                let mut count = 0;
                let y0 = y*h/self.height;
                let x0 = x*w/width;
                for sy in y0..((y+1)*h/self.height).max(y0+1) {
                    for sx in x0..((x+1)*w/width).max(x0+1) {
                        let p = 8+(sy*w+sx)*4;
                        for i in 0..4 { sum[i] += source[p+i] as u32; }
                        count += 1;
                    }
                }
                self.scaled.push(sum.map(|v| ((v+count/2)/count) as u8));
            }
        }
    }

    fn paint(&self, frame:&mut [u32], width:usize, ppu:&Ppu, top:usize) {
        let left = (width-self.width)/2;
        let brightness = (ppu.inidisp & 15) as u32;
        for (dy,row) in self.scaled.chunks_exact(self.width).enumerate() {
            let start = (top+dy)*width+left;
            for (dst, &[b,g,r,a]) in frame[start..start+self.width].iter_mut().zip(row) {
                if a == 0 { continue; }
                let mix = |src:u8,shift:u32| {
                    let back = (*dst >> shift) & 255;
                    ((src as u32*brightness+7)/15 + (back*(255-a as u32)+127)/255).min(255)
                };
                *dst = mix(r,16)<<16 | mix(g,8)<<8 | mix(b,0);
            }
        }
    }

}
impl TitleLogo {
    pub fn paint(&mut self, frame: &mut [u32], width: usize, ppu: &Ppu) {
        if !ppu.title_logo_visible() { return; }
        self.art.prepare(width*15/16,SOURCE);
        self.credits.prepare(width*7/8,include_bytes!(concat!(env!("OUT_DIR"), "/title.credits")));
        self.art.paint(frame,width,ppu,(width*138/256-self.art.height)/2 + width/48);
        self.credits.paint(frame,width,ppu,width*201/256);
    }
    pub fn present(&mut self, src:&[u32], width:usize, scale:usize, ppu:&Ppu) -> &[u32] {
        let mut buf = std::mem::take(&mut self.output);
        buf.resize(src.len()*scale*scale,0);
        for (src_row,rows) in src.chunks_exact(width).zip(buf.chunks_exact_mut(width*scale*scale)) {
            let stride = width*scale;
            for (dest,pixel) in rows[..stride].chunks_exact_mut(scale).zip(src_row) {
                dest.fill(*pixel);
            }
            for y in 1..scale { rows.copy_within(..stride,y*stride); }
        }
        self.paint(&mut buf,width*scale,ppu);
        self.output = buf;
        &self.output
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_is_opt_in_and_preserves_menu_and_transparency() {
        let mut ppu = Ppu::new();
        ppu.bgmode = 7;
        ppu.obsel = 0x63;
        ppu.tm = 0x11;
        ppu.inidisp = 15;
        ppu.oam[4..8].copy_from_slice(&[36,81,0,51]);
        ppu.oam[36..40].copy_from_slice(&[36,97,32,51]);
        ppu.oam[108..112].copy_from_slice(&[228,111,108,51]);
        assert!(!ppu.title_logo_visible());
        ppu.host_title_logo = true;
        assert!(ppu.title_logo_visible());

        let mut logo = TitleLogo::default();
        let background = vec![0x445566;512*448];
        for scale in [1, 2, 3, 4] {
            let result = logo.present(&background,512,scale,&ppu);
            let menu = 276*scale*512*scale;
            assert!(result[..menu].iter().any(|&v|v!=0x445566));
            let bottom = 400*scale*512*scale;
            assert!(result[bottom..].iter().any(|&v|v!=0x445566));
            assert!(result[menu..bottom].iter().all(|&v|v==0x445566));
            assert_eq!(result[50*scale*512*scale+24*scale],0x445566);
        }
        ppu.oam[4] = 0;
        let mut untouched = background.clone();
        logo.paint(&mut untouched,512,&ppu);
        assert_eq!(untouched,background);
    }
}
