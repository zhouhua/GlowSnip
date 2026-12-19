fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rerun-if-changed=src/capture.m");
        println!("cargo:rerun-if-changed=src/ocr.m");
        println!("cargo:rerun-if-changed=src/record.m");
        println!("cargo:rerun-if-changed=src/translate.m");
        println!("cargo:rerun-if-changed=src/http.m");
        println!("cargo:rerun-if-changed=src/autostart.m");
        println!("cargo:rerun-if-changed=src/audio.m");
        println!("cargo:rerun-if-changed=src/ax.m");
        println!("cargo:rerun-if-changed=src/PinVault.swift");
        let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
        let arch = match std::env::var("CARGO_CFG_TARGET_ARCH").unwrap().as_str() {
            "aarch64" => "arm64",
            "x86_64" => "x86_64",
            _ => panic!("Unsupported Mac architecture"),
        };
        let swift = std::process::Command::new("xcrun")
            .args([
                "--sdk",
                "macosx",
                "swiftc",
                "-parse-as-library",
                "-O",
                "-target",
                &format!("{arch}-apple-macosx14.0"),
                "-emit-library",
                "-static",
                "src/PinVault.swift",
                "-o",
            ])
            .arg(out.join("libpin_vault.a"))
            .status()
            .expect("Swift compiler");
        assert!(swift.success(), "Failed to compile PinVault");
        let sdk = std::process::Command::new("xcrun")
            .args(["--sdk", "macosx", "--show-sdk-path"])
            .output()
            .unwrap();
        println!("cargo:rustc-link-search=native={}", out.display());
        println!(
            "cargo:rustc-link-search=native={}/usr/lib/swift",
            String::from_utf8_lossy(&sdk.stdout).trim()
        );
        println!("cargo:rustc-link-lib=static=pin_vault");
        println!("cargo:rustc-link-lib=framework=Security");
        println!("cargo:rustc-link-lib=framework=CryptoKit");
        cc::Build::new()
            .file("src/capture.m")
            .file("src/ocr.m")
            .file("src/record.m")
            .file("src/translate.m")
            .file("src/http.m")
            .file("src/autostart.m")
            .file("src/audio.m")
            .file("src/ax.m")
            .flag("-fobjc-arc")
            .flag("-mmacosx-version-min=14.0")
            .compile("capture");
        for framework in [
            "ScreenCaptureKit",
            "CoreGraphics",
            "AppKit",
            "Foundation",
            "Vision",
            "ApplicationServices",
            "AVFoundation",
            "CoreMedia",
            "CoreVideo",
            "ServiceManagement",
            "AudioToolbox",
            "CoreAudio",
            "Metal",
        ] {
            println!("cargo:rustc-link-lib=framework={framework}");
        }
    }
    tauri_build::build()
}
