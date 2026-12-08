// Embeds the app icon and version details in trees.exe when building for
// Windows (also when cross-compiling from Linux with mingw).
fn main() {
    println!("cargo:rerun-if-changed=assets/trees.ico");
    println!("cargo:rerun-if-changed=assets/trees.manifest");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut res = winresource::WindowsResource::new();
    if std::env::var("HOST").is_ok_and(|h| !h.contains("windows")) {
        res.set_toolkit_path("/usr/bin").set_windres_path("x86_64-w64-mingw32-windres").set_ar_path("x86_64-w64-mingw32-ar");
    }
    res.set_manifest_file("assets/trees.manifest");
    res.set_icon("assets/trees.ico").set("FileDescription", "trees").set("ProductName", "trees");
    if let Err(e) = res.compile() {
        println!("cargo:warning=couldn't embed the icon: {e}");
    }
}
