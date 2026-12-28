//! Build settings for mello.
//!
//! Parakeet runs through sherpa-onnx's DLLs. Windows ships an unrelated, tiny
//! `System32\onnxruntime.dll`, and if Windows picks that one mello can't even start.
//! So the sherpa-onnx DLL is "delay-loaded": Windows loads it only when Parakeet is first
//! used, after `stt::parakeet` has said exactly which folder to load it from.

use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rustc-link-arg=/DELAYLOAD:sherpa-onnx-c-api.dll");
        println!("cargo:rustc-link-lib=delayimp");
        // The graphics-card build needs vulkan-1.dll, which some PCs lack. Delay-loading it lets
        // mello start anyway and use the processor (see src/stt/vulkan.rs).
        if std::env::var_os("CARGO_FEATURE_GPU").is_some() {
            println!("cargo:rustc-link-arg=/DELAYLOAD:vulkan-1.dll");
        }
        // Programs that never call Parakeet (some examples) have nothing to delay; that is fine.
        println!("cargo:rustc-link-arg=/IGNORE:4199");
        // The Quiet Type icon and name inside mello.exe.
        println!("cargo:rerun-if-changed=assets/quiet-type.rc");
        println!("cargo:rerun-if-changed=assets/logo/quiet-type.ico");
        let version = std::env::var("CARGO_PKG_VERSION").unwrap();
        let commas = format!("{},0", version.split('.').take(3).collect::<Vec<_>>().join(","));
        let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
        let icon = manifest.join("assets/logo/quiet-type.ico").display().to_string().replace('\\', "/");
        let rc = std::fs::read_to_string(manifest.join("assets/quiet-type.rc"))
            .expect("assets/quiet-type.rc is readable")
            .replace("@ICON@", &icon)
            .replace("@VERSION_COMMAS@", &commas)
            .replace("@VERSION@", &version);
        let rc_out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("quiet-type.rc");
        std::fs::write(&rc_out, rc).expect("the filled-in resource file is written");
        embed_resource::compile(&rc_out, embed_resource::NONE)
            .manifest_optional()
            .expect("the icon resource compiles");
    }
    // A Mac and Linux look for the speech library only where the program says: beside itself.
    // Without this the installed app can't start at all.
    match std::env::var("CARGO_CFG_TARGET_OS").as_deref() {
        Ok("macos") => println!("cargo:rustc-link-arg=-Wl,-rpath,@executable_path"),
        Ok("linux") => println!("cargo:rustc-link-arg=-Wl,-rpath,$ORIGIN"),
        _ => {}
    }
    // The profile folder (target\debug or target\release), where sherpa-onnx copies its DLLs.
    // Test programs run from deeper folders, so they need to be told where it is.
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let profile = out
        .ancestors()
        .find(|p| p.file_name().is_some_and(|n| n == "build"))
        .and_then(|p| p.parent())
        .expect("OUT_DIR is inside target/<profile>/build");
    println!("cargo:rustc-env=MELLO_BUILD_PROFILE_DIR={}", profile.display());
}
