fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rerun-if-changed=src/insert.m");
        println!("cargo:rustc-link-lib=framework=ApplicationServices");
        println!("cargo:rustc-link-lib=framework=AppKit");
        cc::Build::new()
            .file("src/insert.m")
            .flag("-fobjc-arc")
            .flag("-fblocks")
            .compile("insert");
    }
    tauri_build::build()
}
