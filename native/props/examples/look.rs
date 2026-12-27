//! What Windows shows of a file, through the handler registered for it: `cargo run -p routedock-props --example look <file>`.
//! A file that is not there is written first (`tools/check_setup.ps1`).

#[cfg(windows)]
fn main() -> windows::core::Result<()> {
    use windows::Win32::UI::Shell::PropertiesSystem::*;
    use windows::core::HSTRING;
    #[link(name = "ole32")]
    unsafe extern "system" {
        fn CoInitializeEx(reserved: *const std::ffi::c_void, how: u32) -> i32;
    }
    let path = std::path::absolute(std::env::args().nth(1).expect("a file")).unwrap();
    if !path.exists() {
        use routedock_core::setfile::{Content, Payload, save};
        let graph = serde_json::json!({"inbounds": [{"id": "i"}, {"id": "j"}], "outbounds": [{"id": "o"}]});
        let what = Payload::settings(&Default::default(), graph.as_object().unwrap());
        save(&path, Content::Settings, &what, Some("made up 1")).unwrap();
    }
    unsafe {
        CoInitializeEx(std::ptr::null(), 2);
        let store: IPropertyStore =
            SHGetPropertyStoreFromParsingName(&HSTRING::from(path.as_path()), None, GPS_DEFAULT)?;
        for name in ["System.ApplicationName", "System.Comment", "System.ContentStatus", "System.Document.DateCreated"]
        {
            let mut key = Default::default();
            PSGetPropertyKeyFromName(&HSTRING::from(name), &mut key)?;
            let shown = PSFormatForDisplayAlloc(&key, &store.GetValue(&key)?, PDFF_DEFAULT);
            println!("{name}: {}", shown.ok().and_then(|t| t.to_string().ok()).unwrap_or_default());
        }
    }
    Ok(())
}

#[cfg(not(windows))]
fn main() {}
