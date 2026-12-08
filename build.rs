// Embeds the app icon and version details in sift.exe when building for
// Windows (also when cross-compiling from Linux with mingw).
fn main() {
    println!("cargo:rerun-if-changed=assets/sift.ico");
    println!("cargo:rerun-if-changed=assets/sift.manifest");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut res = winresource::WindowsResource::new();
    if std::env::var("HOST").is_ok_and(|h| !h.contains("windows")) {
        res.set_toolkit_path("/usr/bin").set_windres_path("x86_64-w64-mingw32-windres").set_ar_path("x86_64-w64-mingw32-ar");
    }
    res.set_manifest_file("assets/sift.manifest");
    res.set_icon("assets/sift.ico").set("FileDescription", "sift").set("ProductName", "sift");
    if let Err(e) = res.compile() {
        println!("cargo:warning=couldn't embed the icon: {e}");
    }
}
