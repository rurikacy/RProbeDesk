fn main() {
    #[cfg(feature = "mobile")]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("android") {
        tauri_build::build();
        // Resolve the Android plugin sources from the same locked Tauri crate as Rust.
        let out = std::env::var_os("WRY_ANDROID_KOTLIN_FILES_OUT_DIR").unwrap();
        let lib = std::env::var("DEP_TAURI_ANDROID_LIBRARY_PATH").unwrap();
        std::fs::write(std::path::Path::new(&out).join("tauri-library.txt"), lib).unwrap();
    }
}
