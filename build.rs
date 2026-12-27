fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    #[cfg(target_os = "windows")]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        res.set("ProductName", "Goida AI Unlocker");
        res.set("FileDescription", "Goida AI Unlocker");
        res.set("CompanyName", "avencores");
        res.set("LegalCopyright", "© 2026 avencores");
        res.set("FileVersion", env!("CARGO_PKG_VERSION"));
        res.set("ProductVersion", env!("CARGO_PKG_VERSION"));
        res.set("OriginalFilename", "Goida_AI_Unlocker.exe");
        res.set("InternalName", "Goida_AI_Unlocker");
        res.compile().expect("Failed to embed Windows resources");
    }
}
