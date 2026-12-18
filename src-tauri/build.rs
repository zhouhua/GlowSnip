fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rerun-if-changed=src/capture.m");
        println!("cargo:rerun-if-changed=src/permissions.m");
        cc::Build::new()
            .files(["src/capture.m", "src/permissions.m"])
            .flag("-fobjc-arc")
            .flag("-mmacosx-version-min=14.0")
            .compile("capture");
        for framework in [
            "ScreenCaptureKit",
            "CoreGraphics",
            "AppKit",
            "Foundation",
            "QuartzCore",
        ] {
            println!("cargo:rustc-link-lib=framework={framework}");
        }
    }
    tauri_build::build()
}
