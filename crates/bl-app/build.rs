fn main() {
    println!("cargo:rerun-if-changed=../../assets/branding/bahamut-lagoon-rwe.png");
    println!("cargo:rerun-if-changed=../../assets/branding/bahamut-lagoon-rwe.ico");
    println!("cargo:rerun-if-changed=../../tools/pack-logo.ps1");
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let status = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File",
               "../../tools/pack-logo.ps1", "-Destination"])
        .arg(out.join("title.bgra"))
        .status().expect("Could not start PowerShell to decode title PNG");
    assert!(status.success(), "Cannot decode title PNG");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winres::WindowsResource::new();
        let ico = std::path::Path::new("../../assets/branding/bahamut-lagoon-rwe.ico");
        if ico.exists() {
            res.set_icon(ico.to_str().unwrap());
        }
        res.set("ProductName", "Bahamut Lagoon RUST Windows Edition");
        res.set("FileDescription", "BahamutLagoonRWE");
        res.set("OriginalFilename", "BahamutLagoonRWE.exe");
        res.set("InternalName", "BahamutLagoonRWE");
        if let Err(e) = res.compile() {
            println!("cargo:warning=winres failed: {e}");
        }
    }
}
