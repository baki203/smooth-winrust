fn main() {
    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=app.ico");
    embed_resource::compile("app.rc", embed_resource::NONE).manifest_optional().unwrap();
    // The GNU linker uses ordinary imports, as in topbar.
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        // Windows Server may lack WLAN and Security Center (#390). Load them on first use.
        for dll in ["wlanapi", "wscapi", "d2d1", "dwrite", "dxva2"] {
            println!("cargo:rustc-link-arg=/DELAYLOAD:{dll}.dll");
        }
        println!("cargo:rustc-link-arg=/IGNORE:4199"); // the test build uses only some of them
        println!("cargo:rustc-link-arg=delayimp.lib");
    }
}
