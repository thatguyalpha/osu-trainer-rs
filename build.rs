fn main() {
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/oof.ico")
            .set("ProductName", "osu trainer")
            .set("FileDescription", "osu trainer")
            .set("OriginalFilename", "osu-trainer.exe");
        res.compile().expect("failed to compile Windows icon resource");
    }
    println!("cargo:rerun-if-changed=assets/oof.ico");
}
