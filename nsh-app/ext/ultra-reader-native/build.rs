fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    // The camera and what looks at its images stay out of the app of a phone: see `no_camera.rs`.
    if std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|system| system == "ios") {
        return;
    }
    let manifest = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let root = manifest.join("../../..").canonicalize().unwrap();
    let sources = [
        "hand_pose.cpp",
        "gesture_tracker.cpp",
        "gesture_engine.cpp",
        "gesture_camera.cpp",
        "gesture_controller.cpp",
        "gesture_recorder.cpp",
        "frame_rotation.cpp",
        "screen_turn.cpp",
        "ffi.cpp",
    ];
    let mut build = cc::Build::new();
    build.cpp(true)
        .std("c++20")
        .warnings(false)
        // Every camera frame passes through this code. Without optimization a development build
        // follows the hand at half the speed and misses quick pinches.
        .opt_level(2)
        .include(root.join("src"))
        .include(root.join("third_party/onnxruntime/include"));
    for source in sources {
        build.file(root.join("src").join(source));
        println!("cargo:rerun-if-changed={}", root.join("src").join(source).display());
    }
    build.compile("ultrareader_native");
    println!("cargo:rustc-link-search=native={}", root.join("third_party/onnxruntime/lib").display());
    println!("cargo:rustc-link-lib=dylib=onnxruntime");
    println!("cargo:rustc-link-lib=dylib=SDL3");
    let apple = std::env::var("CARGO_CFG_TARGET_VENDOR").is_ok_and(|vendor| vendor == "apple");
    println!("cargo:rustc-link-lib=dylib={}", if apple { "c++" } else { "stdc++" });
    if apple {
        println!("cargo:rustc-link-lib=framework=CoreGraphics");
    }
}
