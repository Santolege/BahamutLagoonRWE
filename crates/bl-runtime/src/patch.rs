/// Standard IPS (International Patching System) binary patcher for optional
/// community translation patches (e.g., Chief-Net RU or UA patches).
pub fn apply_ips(rom: &[u8], patch: &[u8]) -> Result<Vec<u8>, String> {
    if patch.len() < 8 || &patch[0..5] != b"PATCH" {
        return Err("Invalid IPS header (expected 'PATCH')".into());
    }
    let mut out = rom.to_vec();
    let mut pos = 5usize;
    while pos + 3 <= patch.len() {
        if &patch[pos..pos + 3] == b"EOF" {
            return Ok(out);
        }
        let offset = ((patch[pos] as usize) << 16)
            | ((patch[pos + 1] as usize) << 8)
            | (patch[pos + 2] as usize);
        pos += 3;
        if pos + 2 > patch.len() {
            return Err("Truncated IPS record size".into());
        }
        let size = u16::from_be_bytes([patch[pos], patch[pos + 1]]) as usize;
        pos += 2;
        if size == 0 {
            if pos + 3 > patch.len() {
                return Err("Truncated IPS RLE record".into());
            }
            let rle_len = u16::from_be_bytes([patch[pos], patch[pos + 1]]) as usize;
            let val = patch[pos + 2];
            pos += 3;
            let end = offset.saturating_add(rle_len);
            if end > out.len() {
                out.resize(end, 0);
            }
            for b in &mut out[offset..end] {
                *b = val;
            }
        } else {
            if pos + size > patch.len() {
                return Err("Truncated IPS payload".into());
            }
            let end = offset.saturating_add(size);
            if end > out.len() {
                out.resize(end, 0);
            }
            out[offset..end].copy_from_slice(&patch[pos..pos + size]);
            pos += size;
        }
    }
    Ok(out)
}
