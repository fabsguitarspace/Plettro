fn main() {
    let file = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("ping.wav");
    if !file.exists() {
        assert!(std::process::Command::new("afconvert")
            .args([
                "-f",
                "WAVE",
                "-d",
                "LEI16",
                "/System/Library/Sounds/Ping.aiff"
            ])
            .arg(file)
            .status()
            .unwrap()
            .success());
    }
    println!("cargo:rerun-if-changed=build.rs");
}
