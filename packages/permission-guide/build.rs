fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return;
    }

    println!("cargo:rerun-if-changed=native/PermissionGuide.m");
    println!("cargo:rerun-if-changed=native/PermissionGuide.h");
    let mut build = cc::Build::new();
    build.file("native/PermissionGuide.m").flag("-fobjc-arc");
    if std::env::var_os("CARGO_FEATURE_ACCESSIBILITY").is_some() {
        build.define("MPG_ACCESSIBILITY", "1");
        println!("cargo:rustc-link-lib=framework=ApplicationServices");
    }
    build.compile("mac_permission_guide");
    for framework in ["AppKit", "CoreGraphics", "Foundation", "QuartzCore"] {
        println!("cargo:rustc-link-lib=framework={framework}");
    }
}
