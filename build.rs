//! On Windows, embeds the app icon in the executable.

fn main() {
    println!("cargo:rerun-if-changed=assets/icon/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon/icon.ico");
        res.set("ProductName", "Zerosize Manager");
        res.set("FileDescription", "Zerosize Manager");
        res.compile().expect("embed the Windows icon");
    }
}
