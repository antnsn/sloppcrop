//! Puts the icon and name into the program file, so Windows shows them everywhere.
fn main() {
    println!("cargo:rerun-if-changed=icon.ico");
    println!("cargo:rerun-if-changed=tray.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") && std::path::Path::new("icon.ico").exists() {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("icon.ico");
        res.set_icon_with_id("tray.ico", "2");
        res.set("ProductName", "SloppCrop");
        res.set("FileDescription", "SloppCrop");
        res.compile().expect("the icon could not be added to the program");
    }
}
