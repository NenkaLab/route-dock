use std::{
    cell::RefCell,
    ffi::c_void,
    io::Read,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::atomic::{AtomicIsize, Ordering},
};

use windows::{
    Win32::{
        Foundation::{
            CLASS_E_CLASSNOTAVAILABLE, CLASS_E_NOAGGREGATION, E_FAIL, E_INVALIDARG, E_POINTER,
            ERROR_ALREADY_INITIALIZED, FILETIME, PROPERTYKEY, S_FALSE, S_OK, STG_E_ACCESSDENIED,
        },
        Globalization::GetUserDefaultUILanguage,
        Storage::EnhancedStorage::{PKEY_ApplicationName, PKEY_Comment, PKEY_ContentStatus, PKEY_Document_DateCreated},
        System::Com::{
            IClassFactory, IClassFactory_Impl, IStream,
            StructuredStorage::{
                IEnumSTATPROPSETSTG, IPropertySetStorage, IPropertySetStorage_Impl, IPropertyStorage,
                InitPropVariantFromFileTime, PROPVARIANT,
            },
        },
        UI::Shell::PropertiesSystem::{
            IInitializeWithStream, IInitializeWithStream_Impl, IPropertyStore, IPropertyStore_Impl,
            IPropertyStoreCapabilities, IPropertyStoreCapabilities_Impl, PSCoerceToCanonicalValue,
            PSCreateAdapterFromPropertyStore,
        },
    },
    core::{BOOL, Error, GUID, HRESULT, IUnknown, Interface, Ref, Result, implement},
};

use crate::{head, text};

/// (tools/RouteDock.iss registers it)
pub const CLSID: GUID = GUID::from_u128(0x3b6c1f0e_7d52_4c8a_9e41_5a0f2d8b6c17);

/// objects and server locks there are: the DLL stays loaded for them
static IN_USE: AtomicIsize = AtomicIsize::new(0);

struct Use;

impl Use {
    fn new() -> Use {
        IN_USE.fetch_add(1, Ordering::SeqCst);
        Use
    }
}

impl Drop for Use {
    fn drop(&mut self) {
        IN_USE.fetch_sub(1, Ordering::SeqCst);
    }
}

/// (this is Explorer's process: nothing may end it)
fn guarded<T>(f: impl FnOnce() -> Result<T>) -> Result<T> {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or_else(|_| Err(E_FAIL.into()))
}

struct Stream<'a>(&'a IStream);

impl Read for Stream<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let (mut n, len) = (0, u32::try_from(buf.len()).unwrap_or(u32::MAX));
        // SAFETY: at most `len` bytes are written to `buf`
        let r = unsafe { self.0.Read(buf.as_mut_ptr().cast(), len, Some(&mut n)) };
        r.ok().map_err(|e| std::io::Error::other(e.message()))?;
        Ok(n as usize)
    }
}

/// the app's language closest to that of Windows
fn language() -> &'static str {
    // SAFETY: it only returns a number
    let id = unsafe { GetUserDefaultUILanguage() };
    match (id & 0x3ff, id) {
        (0x12, _) => "ko",
        (0x11, _) => "ja",
        // (Taiwan, Hong Kong, Macau)
        (0x04, 0x0404 | 0x0c04 | 0x1404) => "zh_TW",
        (0x04, _) => "zh_CN",
        (0x07, _) => "de",
        (0x0c, _) => "fr",
        (0x0a, _) => "es",
        _ => "en",
    }
}

type Properties = Vec<(PROPERTYKEY, PROPVARIANT)>;

fn properties(file: &mut impl Read) -> Option<Properties> {
    let h = head::read(file)?;
    let lang = language();
    let mut all = vec![(PKEY_ApplicationName, PROPVARIANT::from(h.app.as_str()))];
    if let Some(t) = text::holds(&h, lang) {
        all.push((PKEY_Comment, PROPVARIANT::from(t.as_str())));
    }
    all.push((PKEY_ContentStatus, PROPVARIANT::from(text::encrypted(&h, lang).as_str())));
    // (100 ns ticks since 1601)
    let ticks = h.created.and_then(|s| u64::try_from(s.checked_add(11_644_473_600)?).ok()?.checked_mul(10_000_000));
    if let Some(t) = ticks {
        let time = FILETIME { dwLowDateTime: t as u32, dwHighDateTime: (t >> 32) as u32 };
        // SAFETY: `time` outlives the call
        if let Ok(v) = unsafe { InitPropVariantFromFileTime(&time) } {
            all.push((PKEY_Document_DateCreated, v));
        }
    }
    for (key, value) in &mut all {
        // SAFETY: both are ours
        let _ = unsafe { PSCoerceToCanonicalValue(key, value) };
    }
    Some(all)
}

#[implement(IInitializeWithStream, IPropertyStore, IPropertyStoreCapabilities)]
struct Handler {
    /// None: not given a file yet
    all: RefCell<Option<Properties>>,
    _use: Use,
}

impl IInitializeWithStream_Impl for Handler_Impl {
    fn Initialize(&self, stream: Ref<IStream>, _mode: u32) -> Result<()> {
        guarded(|| {
            if self.all.borrow().is_some() {
                return Err(ERROR_ALREADY_INITIALIZED.into());
            }
            *self.all.borrow_mut() = Some(properties(&mut Stream(stream.ok()?)).ok_or(E_FAIL)?);
            Ok(())
        })
    }
}

/// The same for whoever asks for `IPropertySetStorage`, the way before Windows Vista's. Windows still does where a file
/// type names the class under Software\Classes, which each user has too; the newer way can only be registered for every
/// user, by an administrator. (A class of its own: one that has both interfaces is not read.)
#[implement(IInitializeWithStream, IPropertySetStorage)]
struct OldHandler {
    /// Windows' own bridge to the newer way
    sets: RefCell<Option<IPropertySetStorage>>,
    _use: Use,
}

impl IInitializeWithStream_Impl for OldHandler_Impl {
    fn Initialize(&self, stream: Ref<IStream>, mode: u32) -> Result<()> {
        guarded(|| {
            let new: IInitializeWithStream = Handler { all: RefCell::new(None), _use: Use::new() }.into();
            let mut out = std::ptr::null_mut();
            // SAFETY: on success `out` is the interface asked for, a reference to it ours
            let sets = unsafe {
                new.Initialize(stream.ok()?, mode)?;
                PSCreateAdapterFromPropertyStore(&new.cast::<IPropertyStore>()?, &IPropertySetStorage::IID, &mut out)?;
                IPropertySetStorage::from_raw(out)
            };
            *self.sets.borrow_mut() = Some(sets);
            Ok(())
        })
    }
}

impl IPropertySetStorage_Impl for OldHandler_Impl {
    fn Create(&self, _: *const GUID, _: *const GUID, _: u32, _: u32) -> Result<IPropertyStorage> {
        Err(STG_E_ACCESSDENIED.into())
    }

    fn Open(&self, set: *const GUID, mode: u32) -> Result<IPropertyStorage> {
        // SAFETY: the caller's pointer goes on as it came
        guarded(|| unsafe { self.sets.borrow().as_ref().ok_or(E_FAIL)?.Open(set, mode) })
    }

    fn Delete(&self, _: *const GUID) -> Result<()> {
        Err(STG_E_ACCESSDENIED.into())
    }

    fn Enum(&self) -> Result<IEnumSTATPROPSETSTG> {
        // SAFETY: no arguments
        guarded(|| unsafe { self.sets.borrow().as_ref().ok_or(E_FAIL)?.Enum() })
    }
}

impl IPropertyStore_Impl for Handler_Impl {
    fn GetCount(&self) -> Result<u32> {
        Ok(self.all.borrow().as_ref().map_or(0, |a| a.len() as u32))
    }

    fn GetAt(&self, i: u32, key: *mut PROPERTYKEY) -> Result<()> {
        if key.is_null() {
            return Err(E_POINTER.into());
        }
        let found = self.all.borrow().as_ref().and_then(|a| a.get(i as usize)).map(|(k, _)| *k);
        // SAFETY: the caller's, and not null
        unsafe { key.write(found.ok_or(E_INVALIDARG)?) };
        Ok(())
    }

    fn GetValue(&self, key: *const PROPERTYKEY) -> Result<PROPVARIANT> {
        // SAFETY: the caller's, or null
        let key = unsafe { key.as_ref() }.ok_or(E_POINTER)?;
        guarded(|| {
            let all = self.all.borrow();
            // (one that is not there is empty, no error)
            Ok(all.iter().flatten().find(|(k, _)| k == key).map(|(_, v)| v.clone()).unwrap_or_default())
        })
    }

    fn SetValue(&self, _: *const PROPERTYKEY, _: *const PROPVARIANT) -> Result<()> {
        Err(STG_E_ACCESSDENIED.into())
    }

    fn Commit(&self) -> Result<()> {
        Err(STG_E_ACCESSDENIED.into())
    }
}

impl IPropertyStoreCapabilities_Impl for Handler_Impl {
    /// Nothing can be edited in the Details tab.
    fn IsPropertyWritable(&self, _: *const PROPERTYKEY) -> HRESULT {
        S_FALSE
    }
}

#[implement(IClassFactory)]
struct Factory {
    _use: Use,
}

impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(&self, outer: Ref<IUnknown>, iid: *const GUID, out: *mut *mut c_void) -> Result<()> {
        if out.is_null() || iid.is_null() {
            return Err(E_POINTER.into());
        }
        // SAFETY: the caller's, and not null
        unsafe { out.write(std::ptr::null_mut()) };
        if !outer.is_null() {
            return Err(CLASS_E_NOAGGREGATION.into());
        }
        // SAFETY: as above
        let old = unsafe { *iid } == IPropertySetStorage::IID;
        let handler: IUnknown = if old {
            OldHandler { sets: RefCell::new(None), _use: Use::new() }.into()
        } else {
            Handler { all: RefCell::new(None), _use: Use::new() }.into()
        };
        // SAFETY: as above
        unsafe { handler.query(iid, out).ok() }
    }

    fn LockServer(&self, lock: BOOL) -> Result<()> {
        IN_USE.fetch_add(if lock.as_bool() { 1 } else { -1 }, Ordering::SeqCst);
        Ok(())
    }
}

/// # Safety
/// As COM calls it: the pointers are valid or null.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn DllGetClassObject(
    clsid: *const GUID,
    iid: *const GUID,
    out: *mut *mut c_void,
) -> HRESULT {
    if clsid.is_null() || iid.is_null() || out.is_null() {
        return E_POINTER;
    }
    // SAFETY: not null
    unsafe {
        out.write(std::ptr::null_mut());
        if *clsid != CLSID {
            return CLASS_E_CLASSNOTAVAILABLE;
        }
        let made = guarded(|| Ok(IUnknown::from(Factory { _use: Use::new() })));
        made.map_or_else(|e: Error| e.code(), |f| f.query(iid, out))
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn DllCanUnloadNow() -> HRESULT {
    if IN_USE.load(Ordering::SeqCst) == 0 { S_OK } else { S_FALSE }
}
