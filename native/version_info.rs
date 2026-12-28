// What Windows shows a program as (Task Manager, firewall questions, a file's properties): without it, its file name.
// Included by the build.rs of app, ui and props.

#[allow(dead_code)]
fn version_info(bin: &str, description: &str) {
    let rc = version_rc(bin, description, 1);
    embed_resource::compile_for(&rc, [bin], embed_resource::NONE).manifest_optional().unwrap();
}

/// (`kind`: 1 a program, 2 a DLL)
fn version_rc(bin: &str, description: &str, kind: u32) -> std::path::PathBuf {
    println!("cargo:rerun-if-changed=../version_info.rs");
    println!("cargo:rerun-if-changed=../Cargo.toml");
    println!("cargo:rerun-if-env-changed=ROUTEDOCK_VERSION");
    // (the window is a workspace of its own, without the version)
    let version = std::env::var("ROUTEDOCK_VERSION").unwrap_or_else(|_| {
        let toml = std::fs::read_to_string("../Cargo.toml").unwrap();
        let line = toml.lines().find_map(|l| l.strip_prefix("version = ")).unwrap();
        line.trim_matches('"').to_string()
    });
    let mut numbers = version.split(['.', '-', '+']).map_while(|n| n.parse::<u16>().ok()).collect::<Vec<_>>();
    numbers.resize(4, 0);
    let numbers = numbers.iter().map(u16::to_string).collect::<Vec<_>>().join(",");
    // (040904b0: US English in Unicode, which Windows falls back to)
    let rc = format!(
        r#"1 VERSIONINFO
FILEVERSION {numbers}
PRODUCTVERSION {numbers}
FILEOS 0x40004
FILETYPE {kind}
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        BLOCK "040904b0"
        BEGIN
            VALUE "CompanyName", "NenkaLab"
            VALUE "FileDescription", "{description}"
            VALUE "FileVersion", "{version}"
            VALUE "InternalName", "{bin}"
            VALUE "ProductName", "RouteDock"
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
    let path = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join(format!("version-{bin}.rc"));
    std::fs::write(&path, rc).unwrap();
    path
}
