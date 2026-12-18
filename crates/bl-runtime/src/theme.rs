pub const GOLD:u32=0xffdb85;
pub const WHITE:u32=0xf3f6ff;
pub const ACTIVE:u32=0x344780;

pub fn panel(buf:&mut [u32],stride:usize,x:usize,y:usize,w:usize,h:usize){
 for dy in 0..h.min((buf.len()/stride).saturating_sub(y)){
   for dx in 0..w.min(stride.saturating_sub(x)){
    let edge=dx.min(w-1-dx).min(dy).min(h-1-dy);
    buf[(y+dy)*stride+x+dx]=match edge{
    0=>0x111330,1=>0xc5d2f0,2=>0x526699,
    _=>0x11183c+((h-1-dy)*56/h/3) as u32*0x010204,
    };
   }
 }
}

pub fn arrow(buf:&mut [u32],stride:usize,x:usize,y:usize){
 for j in 0usize..7 {
  let p=(y+j)*stride+x;
  buf[p..p+4-j.abs_diff(3)].fill(GOLD);
 }
}