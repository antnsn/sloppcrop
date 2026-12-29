//! Puts the icon and name into the program file, so Windows shows them everywhere.
fn main() {
    println!("cargo:rerun-if-changed=icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") && std::path::Path::new("icon.ico").exists() {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("icon.ico");
        res.set("ProductName", "Quick Capture");
        res.set("FileDescription", "Quick Capture");
        res.compile().expect("the icon could not be added to the program");
    }
}
