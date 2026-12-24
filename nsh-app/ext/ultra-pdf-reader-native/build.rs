fn main() {
    let manifest = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let root = manifest.join("../../..").canonicalize().unwrap();
    let sources = [
        "pdf_document.cpp",
        "unicode.cpp",
        "hand_pose.cpp",
        "gesture_tracker.cpp",
        "gesture_engine.cpp",
        "gesture_camera.cpp",
        "gesture_controller.cpp",
        "frame_rotation.cpp",
        "ffi.cpp",
    ];
    let mut build = cc::Build::new();
    build.cpp(true)
        .std("c++20")
        .warnings(false)
        .include(root.join("src"))
        .include(root.join("third_party/pdfium/include"))
        .include(root.join("third_party/onnxruntime/include"));
    for source in sources {
        build.file(root.join("src").join(source));
        println!("cargo:rerun-if-changed={}", root.join("src").join(source).display());
    }
    build.compile("ultrapdf_native");
    println!("cargo:rustc-link-search=native={}", root.join("third_party/pdfium/lib").display());
    println!("cargo:rustc-link-search=native={}", root.join("third_party/onnxruntime/lib").display());
    println!("cargo:rustc-link-lib=dylib=pdfium");
    println!("cargo:rustc-link-lib=dylib=onnxruntime");
    println!("cargo:rustc-link-lib=dylib=SDL3");
    let apple = std::env::var("CARGO_CFG_TARGET_VENDOR").is_ok_and(|vendor| vendor == "apple");
    println!("cargo:rustc-link-lib=dylib={}", if apple { "c++" } else { "stdc++" });
}
