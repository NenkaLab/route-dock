//! Passkeys of the web app's accounts (WebAuthn): a browser at one site makes a key pair in the user's phone or PC and
//! signs with it what this PC says, after the device has checked the user (fingerprint, face or its PIN).
//! What a page of another site gets signed is worth nothing here: the browser signs the site's name along.

use ring::signature::{ECDSA_P256_SHA256_ASN1, RSA_PKCS1_2048_8192_SHA256, RsaPublicKeyComponents, UnparsedPublicKey};

use crate::seckey::passkey::{Cbor, KEY_LEN};

/// the authenticator data's flags: the user was there, was checked, and a new key is included
const PRESENT: u8 = 0x01;
const CHECKED: u8 = 0x04;
const KEY: u8 = 0x40;
/// the longest ID of a key
const ID_MOST: usize = 1023;

/// Where the page is, as the browser signs it.
pub struct Site {
    /// the host's name (the relying party's ID)
    pub host: String,
    pub origin: String,
}

pub fn b64(b: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b)
}

pub fn unb64(s: &str) -> Option<Vec<u8>> {
    use base64::Engine;
    base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(s.trim_end_matches('=')).ok()
}

/// The browser's part (JSON) and the device's: both for this site and this challenge, with the user checked.
fn fits(site: &Site, kind: &str, challenge: &[u8], client: &[u8], auth: &[u8]) -> bool {
    let Ok(said) = serde_json::from_slice::<serde_json::Value>(client) else { return false };
    let host = ring::digest::digest(&ring::digest::SHA256, site.host.as_bytes());
    !challenge.is_empty()
        && said["type"] == kind
        && said["challenge"].as_str() == Some(b64(challenge).as_str())
        && said["origin"].as_str() == Some(site.origin.as_str())
        && said["crossOrigin"] != true
        && auth.len() >= 37
        && &auth[..32] == host.as_ref()
        && auth[32] & (PRESENT | CHECKED) == PRESENT | CHECKED
}

/// A key just made: its ID and itself, as they are kept.
pub fn made(site: &Site, challenge: &[u8], client: &[u8], auth: &[u8]) -> Option<(String, String)> {
    if !fits(site, "webauthn.create", challenge, client, auth) || auth[32] & KEY == 0 {
        return None;
    }
    // site(32) flags(1) count(4) model(16) length(2) ID, then the key
    let n = u16::from_be_bytes([*auth.get(53)?, *auth.get(54)?]) as usize;
    let id = auth.get(55..55 + n).filter(|id| !id.is_empty() && id.len() <= ID_MOST)?;
    Some((b64(id), key(auth.get(55 + n..)?)?))
}

/// A COSE key as it is kept: ES256, or RS256 (Windows Hello on some PCs).
fn key(cose: &[u8]) -> Option<String> {
    let mut c = Cbor::new(cose);
    let (mut kind, mut alg, mut curve, mut a, mut b) = (None, None, None, None, None);
    for _ in 0..c.map()? {
        match c.int()? {
            1 => kind = c.int(),
            3 => alg = c.int(),
            -1 if kind == Some(3) => a = c.bytes(),
            -1 => curve = c.int(),
            -2 if kind == Some(3) => b = c.bytes(),
            -2 => a = c.bytes(),
            -3 => b = c.bytes(),
            _ => c.skip()?,
        }
    }
    let (a, b) = (a?, b?);
    match (kind, alg, curve) {
        (Some(2), Some(-7), Some(1)) if a.len() == 32 && b.len() == 32 => {
            Some(format!("es256:{}", b64(&[&[4], a, b].concat())))
        }
        (Some(3), Some(-257), None) if a.len() >= 256 => Some(format!("rs256:{}.{}", b64(a), b64(b))),
        _ => None,
    }
}

/// Whether `sig` is by the key kept as `key`, over this challenge at this site.
pub fn right(site: &Site, challenge: &[u8], key: &str, client: &[u8], auth: &[u8], sig: &[u8]) -> bool {
    if !fits(site, "webauthn.get", challenge, client, auth) {
        return false;
    }
    let said = [auth, ring::digest::digest(&ring::digest::SHA256, client).as_ref()].concat();
    let by = || match key.split_once(':')? {
        ("es256", k) => {
            let k = unb64(k).filter(|k| k.len() == KEY_LEN)?;
            UnparsedPublicKey::new(&ECDSA_P256_SHA256_ASN1, k).verify(&said, sig).ok()
        }
        ("rs256", k) => {
            let (n, e) = k.split_once('.')?;
            let k = RsaPublicKeyComponents { n: unb64(n)?, e: unb64(e)? };
            k.verify(&RSA_PKCS1_2048_8192_SHA256, &said, sig).ok()
        }
        _ => None,
    };
    by().is_some()
}

/// A device with one key, for tests.
#[doc(hidden)]
pub struct TestDevice {
    pair: ring::signature::EcdsaKeyPair,
    pub id: Vec<u8>,
}

#[doc(hidden)]
impl TestDevice {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        use ring::signature::{ECDSA_P256_SHA256_ASN1_SIGNING as KIND, EcdsaKeyPair};
        let rng = ring::rand::SystemRandom::new();
        let made = EcdsaKeyPair::generate_pkcs8(&KIND, &rng).unwrap();
        let pair = EcdsaKeyPair::from_pkcs8(&KIND, made.as_ref(), &rng).unwrap();
        TestDevice { pair, id: crate::util::random_bytes(16) }
    }

    fn told(&self, site: &Site, kind: &str, challenge: &[u8], flags: u8) -> (Vec<u8>, Vec<u8>) {
        let client = serde_json::json!({"type": kind, "challenge": b64(challenge), "origin": site.origin});
        let mut auth = ring::digest::digest(&ring::digest::SHA256, site.host.as_bytes()).as_ref().to_vec();
        auth.extend([flags, 0, 0, 0, 0]);
        (client.to_string().into_bytes(), auth)
    }

    /// (the browser's part, the device's)
    pub fn make(&self, site: &Site, challenge: &[u8]) -> (Vec<u8>, Vec<u8>) {
        use ring::signature::KeyPair;
        let (client, mut auth) = self.told(site, "webauthn.create", challenge, PRESENT | CHECKED | KEY);
        auth.extend([0; 16]);
        auth.extend((self.id.len() as u16).to_be_bytes());
        auth.extend(&self.id);
        let key = self.pair.public_key().as_ref();
        // {1: 2, 3: -7, -1: 1, -2: x, -3: y}
        auth.extend([0xa5, 1, 2, 3, 0x26, 0x20, 1, 0x21, 0x58, 32]);
        auth.extend(&key[1..33]);
        auth.extend([0x22, 0x58, 32]);
        auth.extend(&key[33..]);
        (client, auth)
    }

    /// (the browser's part, the device's, the signature); `checked`: the device looked who it is
    pub fn sign(&self, site: &Site, challenge: &[u8], checked: bool) -> (Vec<u8>, Vec<u8>, Vec<u8>) {
        let flags = if checked { PRESENT | CHECKED } else { PRESENT };
        let (client, auth) = self.told(site, "webauthn.get", challenge, flags);
        let said = [&auth[..], ring::digest::digest(&ring::digest::SHA256, &client).as_ref()].concat();
        let sig = self.pair.sign(&ring::rand::SystemRandom::new(), &said).unwrap();
        (client, auth, sig.as_ref().to_vec())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn site(host: &str) -> Site {
        Site { host: host.into(), origin: format!("https://{host}:8892") }
    }

    #[test]
    fn a_key_signs_for_its_site_and_challenge_alone() {
        let (at, device) = (site("rd.example"), TestDevice::new());
        let (client, auth) = device.make(&at, b"one");
        let (id, key) = made(&at, b"one", &client, &auth).unwrap();
        assert!(id == b64(&device.id) && key.starts_with("es256:"));
        assert!(
            made(&at, b"two", &client, &auth).is_none()
                && made(&site("evil.example"), b"one", &client, &auth).is_none()
        );

        let (client, auth, sig) = device.sign(&at, b"now", true);
        assert!(right(&at, b"now", &key, &client, &auth, &sig));
        assert!(!right(&at, b"then", &key, &client, &auth, &sig) && !right(&at, b"", &key, &client, &auth, &sig));
        assert!(!right(&site("evil.example"), b"now", &key, &client, &auth, &sig));
        let other = Site { origin: "https://rd.example:1".into(), ..site("rd.example") };
        assert!(!right(&other, b"now", &key, &client, &auth, &sig));
        // another's key, and a device that did not look who it is
        let (_, theirs) = {
            let d = TestDevice::new();
            let (c, a) = d.make(&at, b"one");
            made(&at, b"one", &c, &a).unwrap()
        };
        assert!(!right(&at, b"now", &theirs, &client, &auth, &sig));
        let (client, auth, sig) = device.sign(&at, b"now", false);
        assert!(!right(&at, b"now", &key, &client, &auth, &sig));
        // a new key's words are no sign-in's
        let (client, auth) = device.make(&at, b"now");
        assert!(!right(&at, b"now", &key, &client, &auth, &sig));
    }

    #[test]
    fn a_windows_pc_may_have_an_rsa_key() {
        // {1: 3, 3: -257, -1: n (256 bytes), -2: e}
        let mut cose = vec![0xa4, 1, 3, 3, 0x39, 1, 0, 0x20, 0x59, 1, 0];
        cose.extend([0xab; 256]);
        cose.extend([0x21, 0x43, 1, 0, 1]);
        let kept = key(&cose).unwrap();
        assert!(kept.starts_with("rs256:") && kept.ends_with(".AQAB"), "{kept}");
        // (one too short to be safe, and one cut off)
        assert!(
            key(&[0xa4, 1, 3, 3, 0x39, 1, 0, 0x20, 0x41, 9, 0x21, 0x41, 3]).is_none() && key(&cose[..90]).is_none()
        );
    }
}
