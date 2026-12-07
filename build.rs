fn main() {
    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=assets/app/icon.ico");
        let var = |name| std::env::var(name).expect("set by cargo");
        let version = var("CARGO_PKG_VERSION");
        let numbers = [
            var("CARGO_PKG_VERSION_MAJOR"),
            var("CARGO_PKG_VERSION_MINOR"),
            var("CARGO_PKG_VERSION_PATCH"),
        ]
        .join(",");
        let icon = format!("{}/assets/app/icon.ico", var("CARGO_MANIFEST_DIR")).replace('\\', "/");
        let resources = format!(
            r#"1 ICON "{icon}"
1 VERSIONINFO
FILEVERSION {numbers},0
PRODUCTVERSION {numbers},0
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "CompanyName", "xacnio"
      VALUE "FileDescription", "Radiocove"
      VALUE "FileVersion", "{version}"
      VALUE "OriginalFilename", "radiocove.exe"
      VALUE "ProductName", "Radiocove"
      VALUE "ProductVersion", "{version}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#
        );
        let script = format!("{}/radiocove.rc", var("OUT_DIR"));
        std::fs::write(&script, resources).expect("write resource script");
        embed_resource::compile(script, embed_resource::NONE)
            .manifest_optional()
            .expect("embed Radiocove executable resources");
    }
}
