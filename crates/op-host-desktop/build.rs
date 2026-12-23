//! Embeds the app icon and version details into the Windows executable.
//!
//! Explorer, the Start menu, the taskbar and shortcuts read both from the exe
//! itself, and the zip / Scoop builds ship nothing else to read them from.

const WINDOWS_ICON: &str = "assets/icon.ico";

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={WINDOWS_ICON}");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    // FileVersion / ProductVersion default to the Cargo package version.
    // `set_icon` stores the icon under id 1, which `src/windows_icon.rs` loads.
    winresource::WindowsResource::new()
        .set_icon(WINDOWS_ICON)
        .set("ProductName", "OP Studio")
        .set("FileDescription", "OP Studio")
        .set("OriginalFilename", "openpencil-desktop.exe")
        .compile()
        .expect("compile the Windows icon and version resources");
}
