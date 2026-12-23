fn main() {
    // Copy embedded Equicord binaries into OUT_DIR so include_bytes! can reference them
    let out_dir = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let bin_dir = std::path::Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("bin");

    std::fs::copy(bin_dir.join("equicord-inject.exe"), out_dir.join("equicord-inject.exe"))
        .expect("equicord-inject.exe missing from src-tauri/bin/");
    std::fs::copy(bin_dir.join("equicord.dll"), out_dir.join("equicord.dll"))
        .expect("equicord.dll missing from src-tauri/bin/");

    tauri_build::build();
}
