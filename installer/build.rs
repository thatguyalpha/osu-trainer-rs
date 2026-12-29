fn main() {
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../assets/oof.ico")
            .set("FileDescription", "osu trainer setup")
            .set("ProductName", "osu trainer")
            .set("OriginalFilename", "osu-trainer-setup.exe")
            .set("InternalName", "osu-trainer-setup")
            .set_manifest(
                r#"<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
    </windowsSettings>
  </application>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
      </requestedPrivileges>
    </security>
  </trustInfo>
</assembly>"#,
            );
        res.compile()
            .expect("Failed to compile installer Windows resources");
    }
    println!("cargo:rerun-if-changed=../assets/oof.ico");
}
