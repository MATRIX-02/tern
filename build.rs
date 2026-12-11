fn main() {
    println!("cargo:rerun-if-changed=assets/tern.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/tern.ico");
        res.set("ProductName", "Tern");
        res.set("FileDescription", "Tern: a control center for your shell");
        if let Err(e) = res.compile() {
            println!("cargo:warning=icon not embedded: {e}");
        }
    }
}
