fn main() {
    // Only run on Windows
    #[cfg(target_os = "windows")]
    {
        let mut res = winres::WindowsResource::new();
        res.set_icon("resources/chest.ico");
        res.set_manifest_file("resources/manifest.xml");
        if let Err(e) = res.compile() {
            eprintln!("Failed to compile resources: {}", e);
        }
    }
}
