use sha2::{Digest, Sha256};
use std::{env, fs, path::PathBuf};

fn main() {
    if cfg!(feature = "portable") { return; }
    println!("cargo:rerun-if-env-changed=BL_SPC700_IPL");
    let path = PathBuf::from(env::var_os("BL_SPC700_IPL").expect(
        "Supply a lawfully obtained SPC700 IPL: build.ps1 -RomPath <ROM> -IplPath <IPL>, or set BL_SPC700_IPL for Cargo.",
    ));
    println!("cargo:rerun-if-changed={}", path.display());
    let bytes = fs::read(&path).expect("Cannot read the supplied SPC700 IPL file");
    assert_eq!(bytes.len(), 64, "SPC700 IPL must be exactly 64 bytes");
    assert_eq!(format!("{:x}", Sha256::digest(&bytes)), "c95f88b299030d5afa55b1031e2b5ef2dff650c4b4e6bb6f8b1359436521278f",
               "SPC700 IPL checksum mismatch; supply the supported 64-byte image");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(out.join("spc700-ipl.bin"), bytes).expect("Cannot stage local firmware for compilation");
}
