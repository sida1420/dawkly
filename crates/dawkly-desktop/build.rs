fn main() -> std::io::Result<()> {
    println!("cargo:rerun-if-changed=../../src-tauri/icons/icon.ico");
    // The caption subclass uses GetWindowSubclass from Common Controls v6.
    tauri_winres::WindowsResource::new()
        .set("FileDescription", "Dawkly Iced Preview")
        .set("ProductName", "Dawkly Iced Preview")
        .set_icon("../../src-tauri/icons/icon.ico")
        .set_manifest(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <dependency><dependentAssembly>
    <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls"
      version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
  </dependentAssembly></dependency>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges>
    <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
  </requestedPrivileges></security></trustInfo>
</assembly>"#,
        )
        .compile()
}
