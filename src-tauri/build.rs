fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rerun-if-changed=src/insert.m");
        println!("cargo:rerun-if-changed=src/restore.m");
        println!("cargo:rustc-link-lib=framework=ApplicationServices");
        println!("cargo:rustc-link-lib=framework=AppKit");
        println!("cargo:rerun-if-changed=src/appearance.m");
        println!("cargo:rerun-if-changed=src/tray.m");
        println!("cargo:rustc-link-lib=framework=QuartzCore");
        cc::Build::new()
            .file("src/insert.m")
            .file("src/restore.m")
            .file("src/appearance.m")
            .file("src/tray.m")
            .flag("-fobjc-arc")
            .flag("-fblocks")
            .compile("insert");
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rerun-if-changed=src/windows.c");
        println!("cargo:rerun-if-changed=src/windows_paste.c");
        println!("cargo:rerun-if-changed=src/windows_tray.c");
        let mut build = cc::Build::new();
        if build.get_compiler().is_like_msvc() {
            build.flag("/utf-8");
        }
        build
            .file("src/windows.c")
            .file("src/windows_paste.c")
            .file("src/windows_tray.c")
            .compile("animood_windows");
        for lib in [
            "user32", "ole32", "oleaut32", "uuid", "comctl32", "gdi32", "shell32",
        ] {
            println!("cargo:rustc-link-lib={lib}");
        }
    }
    tauri_build::build()
}
