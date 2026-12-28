//! What Explorer shows of RouteDock's files without opening them. On Windows a property handler: a COM class that
//! Explorer gives the file to and asks for its properties. They are ones Windows has already (with their names in its
//! language), so nothing but the handler has to be registered.

#[cfg(windows)]
mod handler;
pub mod head;
pub mod text;

#[cfg(windows)]
pub use handler::{CLSID, DllCanUnloadNow, DllGetClassObject};
