// Embeds assets/icon.ico as the Windows .exe icon (Explorer, taskbar
// pins, shortcuts). Other platforms skip this; the window icon itself is set
// at runtime in main.rs.
fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    #[cfg(windows)]
    {
        if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
            let mut res = winresource::WindowsResource::new();
            res.set_icon("assets/icon.ico");
            if let Err(e) = res.compile() {
                println!("cargo:warning=Couldn't embed the .exe icon: {e}");
            }
        }
    }
}
