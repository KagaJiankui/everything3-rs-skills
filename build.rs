fn main() {
    // Tell cargo to link with Everything3 SDK
    let sdk_path = std::path::PathBuf::from("everything-sdk");
    let lib_path = sdk_path.join("lib");

    // Add lib path for linking
    println!("cargo:rustc-link-search=native={}", lib_path.display());

    // Link with the static library based on target architecture
    // Note: The lib file is named Everything3_x64.lib, so we link with "Everything3_x64"
    #[cfg(target_arch = "x86_64")]
    println!("cargo:rustc-link-lib=static=Everything3_x64");

    #[cfg(target_arch = "x86")]
    println!("cargo:rustc-link-lib=static=Everything3_x86");

    #[cfg(target_arch = "aarch64")]
    println!("cargo:rustc-link-lib=static=Everything3_ARM64");

    // Link with user32 for Windows API
    println!("cargo:rustc-link-lib=user32");

    // Rerun if SDK files change
    println!("cargo:rerun-if-changed=everything-sdk/include/Everything3.h");
    println!("cargo:rerun-if-changed=everything-sdk/lib/");
}