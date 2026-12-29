//! Secrets that do not stay in memory: what is typed as a password, keys, tokens, and the messages and buffers that
//! carry them are written over once they are done with. None of them shows in `{:?}`.
//!
//! It makes what is left behind less, not nothing: the system's input method, the clipboard, the text as it is drawn
//! when it is shown, and what a parser puts aside have copies of their own.

use std::io::{ErrorKind, Read, Write};
use std::ops::{Deref, Range};

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;
use zeroize::{Zeroize, Zeroizing};

const HIDDEN: &str = "[hidden]";

/// A text that is wiped when it goes, and also where it was when it has to move for more room.
#[derive(Default, PartialEq, Eq)]
pub struct Wiped(String);

impl Wiped {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn clear(&mut self) {
        self.0.zeroize();
    }

    pub fn replace_range(&mut self, range: Range<usize>, new: &str) {
        self.make_room(new.len());
        self.0.replace_range(range, new);
    }

    pub fn push_str(&mut self, new: &str) {
        self.make_room(new.len());
        self.0.push_str(new);
    }

    fn make_room(&mut self, more: usize) {
        let needs = self.0.len() + more;
        if needs > self.0.capacity() {
            let mut roomy = String::with_capacity(room(needs));
            roomy.push_str(&self.0);
            self.0.zeroize();
            self.0 = roomy;
        }
    }

    /// What `text` says (`format_args!`).
    pub fn of(text: std::fmt::Arguments) -> Self {
        let mut out = Self::default();
        std::fmt::Write::write_fmt(&mut out, text).expect("writing to memory");
        out
    }
}

fn room(needs: usize) -> usize {
    (needs * 2).max(64)
}

impl Drop for Wiped {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

impl Clone for Wiped {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl Deref for Wiped {
    type Target = str;

    fn deref(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for Wiped {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(HIDDEN)
    }
}

impl From<String> for Wiped {
    fn from(text: String) -> Self {
        Self(text)
    }
}

impl std::fmt::Write for Wiped {
    fn write_str(&mut self, part: &str) -> std::fmt::Result {
        self.push_str(part);
        Ok(())
    }
}

impl From<Zeroizing<String>> for Wiped {
    fn from(mut text: Zeroizing<String>) -> Self {
        Self(std::mem::take(&mut *text))
    }
}

impl From<&str> for Wiped {
    fn from(text: &str) -> Self {
        Self(text.into())
    }
}

impl PartialEq<str> for Wiped {
    fn eq(&self, other: &str) -> bool {
        self.0 == other
    }
}

impl PartialEq<&str> for Wiped {
    fn eq(&self, other: &&str) -> bool {
        self.0 == *other
    }
}

impl Serialize for Wiped {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for Wiped {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        String::deserialize(d).map(Self)
    }
}

/// `bytes` as the text they are, moved rather than copied.
pub fn utf8(mut bytes: Zeroizing<Vec<u8>>) -> Option<Zeroizing<String>> {
    match String::from_utf8(std::mem::take(&mut *bytes)) {
        Ok(text) => Some(Zeroizing::new(text)),
        Err(e) => {
            e.into_bytes().zeroize();
            None
        }
    }
}

/// A message whose texts are wiped when it goes.
#[derive(Clone, Default, PartialEq)]
pub struct Message(Value);

impl From<Value> for Message {
    fn from(v: Value) -> Self {
        Self(v)
    }
}

impl Deref for Message {
    type Target = Value;

    fn deref(&self) -> &Value {
        &self.0
    }
}

impl Drop for Message {
    fn drop(&mut self) {
        texts(&mut self.0);
    }
}

impl std::fmt::Debug for Message {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(HIDDEN)
    }
}

/// Wipes every text in `v`.
pub fn texts(v: &mut Value) {
    match v {
        Value::String(s) => s.zeroize(),
        Value::Array(a) => a.iter_mut().for_each(texts),
        Value::Object(o) => o.values_mut().for_each(texts),
        _ => {}
    }
}

/// `v` as one line of a connection.
pub fn line(v: &Value) -> std::io::Result<Bytes> {
    let mut out = Bytes::default();
    serde_json::to_writer(&mut out, v)?;
    out.add(b"\n");
    Ok(out)
}

#[derive(Default)]
pub struct Bytes(Vec<u8>);

impl Bytes {
    fn add(&mut self, more: &[u8]) {
        let needs = self.0.len() + more.len();
        if needs > self.0.capacity() {
            let mut roomy = Vec::with_capacity(room(needs));
            roomy.extend_from_slice(&self.0);
            self.0.zeroize();
            self.0 = roomy;
        }
        self.0.extend_from_slice(more);
    }
}

impl Deref for Bytes {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        &self.0
    }
}

impl Drop for Bytes {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

impl Write for Bytes {
    fn write(&mut self, part: &[u8]) -> std::io::Result<usize> {
        self.add(part);
        Ok(part.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// The lines of a connection (`BufReader` keeps what it has read until something else is written over it).
pub struct Lines<R> {
    from: R,
    read: Box<[u8]>,
    /// what of `read` is not given out yet
    left: Range<usize>,
}

impl<R: Read> Lines<R> {
    pub fn new(from: R) -> Self {
        Self { from, read: vec![0; 8192].into(), left: 0..0 }
    }

    pub fn get_ref(&self) -> &R {
        &self.from
    }

    /// The next one, without its end. None: there is no more, or it is longer than `max`.
    pub fn next(&mut self, max: u64) -> Option<Bytes> {
        let mut line = Bytes::default();
        loop {
            if self.left.is_empty() {
                self.left = match self.from.read(&mut self.read) {
                    Ok(0) => return (!line.is_empty()).then_some(line),
                    Ok(n) => 0..n,
                    Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                    Err(_) => return None,
                };
            }
            let part = &mut self.read[self.left.clone()];
            let end = part.iter().position(|b| *b == b'\n');
            let n = end.unwrap_or(part.len());
            line.add(&part[..n]);
            part[..n].zeroize();
            self.left.start += n + usize::from(end.is_some());
            if line.len() as u64 > max {
                return None;
            }
            if end.is_some() {
                return Some(line);
            }
        }
    }
}

impl<R> Drop for Lines<R> {
    fn drop(&mut self) {
        self.read.zeroize();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn it_is_edited_like_a_text_and_never_shown() {
        let mut t = Wiped::from("ab");
        t.replace_range(1..1, "한글");
        assert_eq!(t, "a한글b");
        let long = "x".repeat(500);
        t.replace_range(0..1, &long);
        assert!(t.len() == 507 && t.ends_with("한글b"));
        t.replace_range(0..500, "");
        assert_eq!(t, "한글b");
        assert_eq!(Wiped::of(format_args!("{}-{}", long, 7)).len(), 502);
        assert_eq!(utf8(Zeroizing::new("한글".into())).unwrap().as_str(), "한글");
        assert!(utf8(Zeroizing::new(vec![0xff])).is_none());
        let message = Message::from(json!({"text": t}));
        assert_eq!(message["text"], "한글b");
        assert_eq!(format!("{t:?} {message:?}"), "[hidden] [hidden]");
        assert_eq!(serde_json::from_value::<Wiped>(json!("a")).unwrap(), "a");
    }

    #[test]
    fn every_text_of_a_message_goes() {
        let mut v = json!({"cmd": "x", "n": 5, "in": [{"text": "made up"}, "two"]});
        texts(&mut v);
        assert_eq!(v, json!({"cmd": "", "n": 5, "in": [{"text": ""}, ""]}));
    }

    /// Gives its bytes a few at a time, as a connection may.
    struct Slow(Vec<u8>);

    impl Read for Slow {
        fn read(&mut self, to: &mut [u8]) -> std::io::Result<usize> {
            let n = self.0.len().min(to.len()).min(3);
            to[..n].copy_from_slice(&self.0[..n]);
            self.0.drain(..n);
            Ok(n)
        }
    }

    #[test]
    fn lines_come_whole_and_leave_nothing_in_the_buffer() {
        let v = json!({"text": "가나다 made up"});
        let one = line(&v).unwrap();
        assert!(one.ends_with(b"\n") && one.iter().filter(|b| **b == b'\n').count() == 1);
        let all = [&one[..], b"\nshort\nrest"].concat();
        let mut lines = Lines::new(Slow(all.clone()));
        assert_eq!(serde_json::from_slice::<Value>(&lines.next(100).unwrap()).unwrap(), v);
        assert!(lines.read.iter().all(|b| *b == 0 || *b == b'\n'));
        assert_eq!(lines.next(100).unwrap().len(), 0);
        assert_eq!(&lines.next(5).unwrap()[..], b"short");
        assert_eq!(&lines.next(5).unwrap()[..], b"rest");
        assert!(lines.next(5).is_none());
        // (one that is too long ends it; several in one read)
        assert!(Lines::new(&all[..]).next(5).is_none());
        let mut lines = Lines::new(&all[..]);
        assert_eq!(std::iter::from_fn(|| lines.next(100)).count(), 4);
    }
}
