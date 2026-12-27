//! What the keyboard would put into a password without it being seen: Caps Lock, an input method that is not on
//! plain letters, and letters of another script already typed.

use gpui::Window;
use routedock_core::i18n::tr;

/// What the input method types now, when that is not plain Latin letters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Script {
    Hangul,
    Kana,
    Chinese,
    /// Latin letters and digits as wide as Han ones
    FullWidth,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Keys {
    pub caps: bool,
    /// (None too where the system does not tell)
    pub script: Option<Script>,
}

pub fn keys(window: &Window) -> Keys {
    Keys { caps: window.capslock().on, script: script(window) }
}

/// The line under a password's field. `digits`: only those go in, so letters do not matter.
pub fn hint(keys: Keys, text: &str, digits: bool) -> Option<String> {
    let mut out = Vec::new();
    if keys.caps && !digits {
        out.push(tr("Caps Lock is on"));
    }
    match keys.script {
        Some(Script::FullWidth) => out.push(tr("Full-width input is on")),
        Some(Script::Hangul) if !digits => out.push(tr("Hangul input is on")),
        Some(Script::Kana) => out.push(tr("Kana input is on")),
        Some(Script::Chinese) if !digits => out.push(tr("Chinese input is on")),
        _ => {}
    }
    if text.chars().any(other_script) {
        out.push(tr("Some characters are not Latin letters"));
    }
    (!out.is_empty()).then(|| out.join(" · "))
}

/// (é or ß is on the keyboards of those who type it on purpose)
fn other_script(c: char) -> bool {
    let latin = matches!(c, '\0'..='\u{24f}' | '\u{1e00}'..='\u{1eff}');
    let wide = matches!(c, '\u{3000}' | '\u{ff01}'..='\u{ff5e}');
    wide || (c.is_alphanumeric() && !latin)
}

/// From an IME's conversion mode (`IME_CMODE_*`) and the language of the keyboard it belongs to.
#[cfg(any(windows, test))]
fn from_mode(lang: u16, open: bool, mode: u32) -> Option<Script> {
    const NATIVE: u32 = 0x1;
    const FULL_SHAPE: u32 = 0x8;
    if !open {
        return None;
    }
    // (the primary language: the low ten bits)
    match (lang & 0x3ff, mode & NATIVE != 0) {
        (0x12, true) => Some(Script::Hangul),
        (0x11, true) => Some(Script::Kana),
        (0x04, true) => Some(Script::Chinese),
        (0x12 | 0x11 | 0x04, false) if mode & FULL_SHAPE != 0 => Some(Script::FullWidth),
        _ => None,
    }
}

/// From a macOS input source: its mode's (or its own) ID, and the language it is for.
#[cfg(any(target_os = "macos", test))]
fn from_source(id: &str, lang: &str) -> Option<Script> {
    if id.contains("FullWidthRoman") {
        return Some(Script::FullWidth);
    }
    if id.contains(".keylayout.") || id.ends_with(".Roman") {
        return None;
    }
    match lang.split('-').next()? {
        "ko" => Some(Script::Hangul),
        "ja" => Some(Script::Kana),
        "zh" | "yue" => Some(Script::Chinese),
        _ => None,
    }
}

#[cfg(all(windows, not(test)))]
fn script(window: &Window) -> Option<Script> {
    use windows_sys::Win32::UI::Input::{
        Ime::{ImmGetContext, ImmGetConversionStatus, ImmGetOpenStatus, ImmReleaseContext},
        KeyboardAndMouse::GetKeyboardLayout,
    };
    let hwnd = crate::lock::device::owner(window) as windows_sys::Win32::Foundation::HWND;
    if hwnd.is_null() {
        return None;
    }
    // SAFETY: the window is alive and this is its thread; the context is given back
    unsafe {
        let lang = GetKeyboardLayout(0) as usize as u16;
        let imc = ImmGetContext(hwnd);
        if imc.is_null() {
            return None;
        }
        let (mut mode, mut sentence) = (0, 0);
        let open = ImmGetOpenStatus(imc) != 0;
        let told = ImmGetConversionStatus(imc, &mut mode, &mut sentence) != 0;
        ImmReleaseContext(hwnd, imc);
        if told { from_mode(lang, open, mode) } else { None }
    }
}

#[cfg(all(target_os = "macos", not(test)))]
fn script(_: &Window) -> Option<Script> {
    mac::source().and_then(|(id, lang)| from_source(&id, &lang))
}

#[cfg(all(not(any(windows, target_os = "macos")), not(test)))]
fn script(_: &Window) -> Option<Script> {
    None
}

#[cfg(test)]
fn script(_: &Window) -> Option<Script> {
    tests::SCRIPT.get()
}

#[cfg(target_os = "macos")]
#[cfg_attr(test, allow(dead_code))]
mod mac {
    use std::ffi::{CStr, c_char, c_void};

    type Ref = *const c_void;

    #[link(name = "Carbon", kind = "framework")]
    unsafe extern "C" {
        fn TISCopyCurrentKeyboardInputSource() -> Ref;
        fn TISGetInputSourceProperty(source: Ref, key: Ref) -> Ref;
        static kTISPropertyInputSourceID: Ref;
        static kTISPropertyInputModeID: Ref;
        static kTISPropertyInputSourceLanguages: Ref;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFRelease(r: Ref);
        fn CFArrayGetCount(a: Ref) -> isize;
        fn CFArrayGetValueAtIndex(a: Ref, i: isize) -> Ref;
        fn CFStringGetCString(s: Ref, buf: *mut c_char, size: isize, encoding: u32) -> u8;
    }

    const UTF8: u32 = 0x0800_0100;

    unsafe fn text(s: Ref) -> Option<String> {
        let mut buf = [0 as c_char; 256];
        if s.is_null() || unsafe { CFStringGetCString(s, buf.as_mut_ptr(), buf.len() as isize, UTF8) } == 0 {
            return None;
        }
        Some(unsafe { CStr::from_ptr(buf.as_ptr()) }.to_string_lossy().into_owned())
    }

    /// (its ID, its first language); on the main thread only, as the system asks
    pub fn source() -> Option<(String, String)> {
        // SAFETY: what a property gives belongs to the source, which is let go last
        unsafe {
            let source = TISCopyCurrentKeyboardInputSource();
            if source.is_null() {
                return None;
            }
            let get = |key| TISGetInputSourceProperty(source, key);
            let id = text(get(kTISPropertyInputModeID)).or_else(|| text(get(kTISPropertyInputSourceID)));
            let langs = get(kTISPropertyInputSourceLanguages);
            let lang = if langs.is_null() || CFArrayGetCount(langs) == 0 {
                None
            } else {
                text(CFArrayGetValueAtIndex(langs, 0))
            };
            CFRelease(source);
            Some((id?, lang.unwrap_or_default()))
        }
    }
}

#[cfg(test)]
pub mod tests {
    use std::cell::Cell;

    use super::*;

    thread_local! {
        /// what the input method of a test's window types
        pub static SCRIPT: Cell<Option<Script>> = const { Cell::new(None) };
    }

    #[test]
    fn windows_modes() {
        let (ko, ja, zh_tw, en) = (0x0412, 0x0411, 0x0404, 0x0409);
        assert_eq!(from_mode(ko, true, 0x1), Some(Script::Hangul));
        assert_eq!(from_mode(ko, false, 0x1), None);
        assert_eq!(from_mode(ko, true, 0x0), None);
        // hiragana, katakana, wide letters, plain ones
        assert_eq!(from_mode(ja, true, 0x9), Some(Script::Kana));
        assert_eq!(from_mode(ja, true, 0xb), Some(Script::Kana));
        assert_eq!(from_mode(ja, true, 0x8), Some(Script::FullWidth));
        assert_eq!(from_mode(ja, true, 0x0), None);
        assert_eq!(from_mode(zh_tw, true, 0x1), Some(Script::Chinese));
        assert_eq!(from_mode(en, true, 0x1), None);
    }

    #[test]
    fn mac_sources() {
        assert_eq!(from_source("com.apple.keylayout.ABC", "en"), None);
        assert_eq!(from_source("com.apple.inputmethod.Korean.2SetKorean", "ko"), Some(Script::Hangul));
        assert_eq!(from_source("com.apple.inputmethod.Japanese", "ja"), Some(Script::Kana));
        assert_eq!(from_source("com.apple.inputmethod.Roman", "en"), None);
        assert_eq!(from_source("com.apple.inputmethod.Japanese.FullWidthRoman", "ja"), Some(Script::FullWidth));
        assert_eq!(from_source("com.apple.inputmethod.SCIM.ITABC", "zh-Hans"), Some(Script::Chinese));
    }

    #[test]
    fn what_is_said() {
        let none = Keys::default();
        let caps = Keys { caps: true, script: Some(Script::Hangul) };
        assert_eq!(hint(none, "Abc 1!é ß", false), None);
        assert_eq!(hint(caps, "", false).unwrap(), format!("{} · {}", tr("Caps Lock is on"), tr("Hangul input is on")));
        for text in ["\u{3141}", "\u{ac00}b", "\u{3042}", "\u{4e2d}", "\u{ff11}", "\u{0444}"] {
            assert_eq!(hint(none, text, false).unwrap(), tr("Some characters are not Latin letters"), "{text}");
        }
        // a PIN: digits come out the same with either, but not wide
        assert_eq!(hint(caps, "123456", true), None);
        assert!(hint(Keys { caps: true, script: Some(Script::FullWidth) }, "", true).is_some());
        assert!(hint(none, "\u{ff11}", true).is_some());
    }
}
