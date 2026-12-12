fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rerun-if-changed=src/insert.m");
        println!("cargo:rerun-if-changed=src/restore.m");
        println!("cargo:rustc-link-lib=framework=ApplicationServices");
        println!("cargo:rustc-link-lib=framework=AppKit");
        println!("cargo:rerun-if-changed=src/appearance.m");
        println!("cargo:rustc-link-lib=framework=QuartzCore");
        cc::Build::new()
            .file("src/insert.m")
            .file("src/restore.m")
            .file("src/appearance.m")
            .flag("-fobjc-arc")
            .flag("-fblocks")
            .compile("insert");
    }
    tauri_build::build()
}
