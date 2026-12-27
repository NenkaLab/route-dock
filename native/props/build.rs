#[cfg(windows)]
include!("../version_info.rs");

/// the app's own words for them (src/text.rs)
const TEXTS: [&str; 10] = [
    "Cards",
    "Exits",
    "Other blocks",
    "Routines",
    "Profiles",
    "Snippets",
    "Prefabs",
    "Encrypted",
    "Not encrypted",
    "Without its passwords and keys",
];

fn main() {
    let mut out = String::from("pub const LANGUAGES: &[(&str, [&str; 10])] = &[\n");
    for lang in ["en", "ko", "ja", "zh_CN", "zh_TW", "de", "fr", "es"] {
        let path = format!("../../locales/{lang}.json");
        println!("cargo:rerun-if-changed={path}");
        let texts = std::fs::read_to_string(&path).unwrap_or_else(|_| "{}".into());
        let texts: serde_json::Value = serde_json::from_str(&texts).unwrap();
        out += &format!("({lang:?}, {:?}),\n", TEXTS.map(|t| texts[t].as_str().unwrap_or(t)));
    }
    let path = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("languages.rs");
    std::fs::write(path, out + "];\n").unwrap();
    #[cfg(windows)]
    {
        let rc = version_rc("routedock_props.dll", "RouteDock file details", 2);
        embed_resource::compile_for_cdylib(rc, embed_resource::NONE).manifest_optional().unwrap();
        // (the two exports are not marked private: that matters to who links to the DLL, and nobody does)
        println!("cargo:rustc-cdylib-link-arg=/IGNORE:4104");
    }
}
