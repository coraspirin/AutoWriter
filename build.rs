// Windows sürüm kaynağı, simge ve manifest. Yalnızca Windows hedefinde çalışır.
const APP_NAME: &str = "Coraspirin Auto Writer";

fn main() {
    println!("cargo:rerun-if-changed=assets/app.ico");
    println!("cargo:rerun-if-changed=assets/app.manifest");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let version = std::env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.0.0".into());
    let mut res = winres::WindowsResource::new();
    res.set_icon("assets/app.ico")
        .set_manifest_file("assets/app.manifest")
        .set("FileDescription", APP_NAME)
        .set("ProductName", APP_NAME)
        .set("FileVersion", &version)
        .set("ProductVersion", &version);
    if let Err(e) = res.compile() {
        panic!("Windows kaynakları derlenemedi: {e}");
    }
}
