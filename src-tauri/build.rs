fn main() {
    println!("cargo:rerun-if-changed=icons/icon.ico");
    println!("cargo:rerun-if-changed=icons/icon.png");
    println!("cargo:rerun-if-changed=icons/icon.icns");
    if std::env::var_os("CARGO_FEATURE_EMBEDDED_TOOLS").is_some() {
        println!("cargo:rerun-if-changed=../resources/embedded-tools.pack.gz");
        println!("cargo:rerun-if-changed=../resources/embedded-tools.sha256");
    }
    tauri_build::build()
}
