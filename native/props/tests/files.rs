//! Files the core writes, read back as Explorer does.

use routedock_core::setfile::{self, Content, Payload};
use routedock_props::{head, text};
use serde_json::{Map, Value, json};

fn file(password: Option<&str>) -> Vec<u8> {
    let graph = json!({"inbounds": [{"id": "i"}, {"id": "j"}], "outbounds": [{"id": "o"}]});
    let graph: Map<String, Value> = graph.as_object().unwrap().clone();
    let kind = if password.is_some() { Content::Settings } else { Content::Snippet };
    let what = Payload { secrets_left_out: password.is_none(), ..Payload::blocks("Name", &graph) };
    setfile::write(kind, &what, password).unwrap()
}

#[test]
fn what_the_core_wrote_is_read() {
    let h = head::read(&mut &file(Some("made up 1"))[..]).unwrap();
    assert!(h.app.starts_with("RouteDock ") && h.app.ends_with(')') && h.created > Some(1_700_000_000));
    assert_eq!(text::holds(&h, "en").unwrap(), "Cards 2 · Exits 1");
    assert_eq!(text::holds(&h, "ko").unwrap(), "카드 2 · 출구 1");
    assert_eq!(text::encrypted(&h, "en"), "Encrypted");
    let h = head::read(&mut &file(None)[..]).unwrap();
    assert_eq!(text::encrypted(&h, "en"), "Not encrypted · Without its passwords and keys");
}

#[test]
fn what_is_no_such_file_is_not() {
    let whole = file(None);
    for bad in [&b"{}"[..], b"", &whole[..10], &whole[..24], &[0x89; 100]] {
        assert_eq!(head::read(&mut &*bad), None);
    }
    // a head that says it is longer than the file
    let mut long = whole.clone();
    long[16..20].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(head::read(&mut &long[..]).is_some());
    let mut noise = whole;
    noise[20..].iter_mut().for_each(|b| *b ^= 0x5a);
    let _ = head::read(&mut &noise[..]);
}

/// the COM class itself, without it being registered
#[cfg(windows)]
#[test]
fn the_handler_gives_the_properties() {
    use windows::Win32::{
        Storage::EnhancedStorage::{PKEY_ApplicationName, PKEY_Comment, PKEY_Document_DateCreated, PKEY_Title},
        System::Com::{IClassFactory, StructuredStorage::PropVariantToString},
        UI::Shell::{PropertiesSystem::*, SHCreateMemStream},
    };
    use windows::core::{Interface, PCWSTR};
    #[link(name = "ole32")]
    unsafe extern "system" {
        fn CoInitializeEx(reserved: *const std::ffi::c_void, how: u32) -> i32;
    }
    unsafe {
        CoInitializeEx(std::ptr::null(), 2);
        let mut out = std::ptr::null_mut();
        let other = windows::core::GUID::zeroed();
        assert!(routedock_props::DllGetClassObject(&other, &IClassFactory::IID, &mut out).is_err());
        assert!(routedock_props::DllCanUnloadNow().0 == 0);
        routedock_props::DllGetClassObject(&routedock_props::CLSID, &IClassFactory::IID, &mut out).unwrap();
        let factory = IClassFactory::from_raw(out);
        let make = || factory.CreateInstance::<_, IInitializeWithStream>(None).unwrap();
        let h = make();
        h.Initialize(&SHCreateMemStream(Some(&file(None))).unwrap(), 0).unwrap();
        assert!(h.Initialize(&SHCreateMemStream(Some(&file(None))).unwrap(), 0).is_err());
        let store: IPropertyStore = h.cast().unwrap();
        assert_eq!(store.GetCount().unwrap(), 4);
        let text = |key| {
            let mut buf = [0u16; 200];
            PropVariantToString(&store.GetValue(&key).unwrap(), &mut buf)
                .map(|()| PCWSTR(buf.as_ptr()).to_string().unwrap())
        };
        assert!(text(PKEY_ApplicationName).unwrap().starts_with("RouteDock "));
        assert!(text(PKEY_Comment).unwrap().contains('2'));
        assert!(!text(PKEY_Document_DateCreated).unwrap().is_empty());
        assert!(store.GetValue(&PKEY_Title).unwrap().is_empty());
        assert!(store.SetValue(&PKEY_Title, &store.GetValue(&PKEY_Comment).unwrap()).is_err());
        assert!(make().Initialize(&SHCreateMemStream(Some(b"hello")).unwrap(), 0).is_err());
        assert!(routedock_props::DllCanUnloadNow().0 == 1);
        drop((h, store, factory));
        assert!(routedock_props::DllCanUnloadNow().0 == 0);
    }
}
