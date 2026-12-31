fn main() {
    // This program also runs as administrator, from a folder that needs no rights to write to. The
    // libraries it starts with come from System32 only, never from beside it.
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
    }
    tauri_build::build();
}
