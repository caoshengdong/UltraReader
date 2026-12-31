fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var_os("CARGO_FEATURE_PDFIUM").is_none() {
        return;
    }
    let manifest = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let library = manifest.join("../../third_party/pdfium/lib");
    let library = library.canonicalize().unwrap_or(library);
    println!("cargo:rustc-link-search=native={}", library.display());
    println!("cargo:rustc-link-lib=dylib=pdfium");
    // The tests and examples of this package find the library where it lies. An application
    // that uses the package says itself where its libraries are.
    if std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|system| system == "linux") {
        println!("cargo:rustc-link-arg=-Wl,-rpath,{}", library.display());
    }
}
