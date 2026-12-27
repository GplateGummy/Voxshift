fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut r = winresource::WindowsResource::new();
    if cfg!(not(windows)) {
        r.set_windres_path("x86_64-w64-mingw32-windres").set_ar_path("x86_64-w64-mingw32-ar");
    }
    r.set_icon("assets/icon.ico").set("ProductName", "Voxshift").set("FileDescription", "Voxshift").set("LegalCopyright", "MIT licence");
    if let Err(e) = r.compile() {
        println!("cargo:warning=The app icon was not added: {e}");
    }
}
