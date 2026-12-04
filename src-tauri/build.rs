fn main() {
    println!("cargo:rerun-if-changed=native/capture_guard.cpp");
    cc::Build::new()
        .cpp(true)
        .file("native/capture_guard.cpp")
        .opt_level(2)
        .flag("/EHsc")
        .compile("casual_capture_guard");
    println!("cargo:rustc-link-lib=runtimeobject");
    println!("cargo:rustc-link-lib=user32");
    tauri_build::build()
}
