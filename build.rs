fn main() {
    println!("cargo:rerun-if-changed=assets/grayscalenote.rc");
    println!("cargo:rerun-if-changed=assets/grayscalenote.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        // icon + version info for the .exe (Explorer, taskbar, Alt+Tab)
        embed_resource::compile("assets/grayscalenote.rc", embed_resource::NONE);
    }
}
