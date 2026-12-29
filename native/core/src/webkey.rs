//! A browser's own key: it cannot be taken out of the browser, so what a browser was given (its sign-in, its approval)
//! is of no use anywhere else. It signs what RouteDock says anew for each connection.

/// What is signed: for this connection (`nonce`) at this address alone, so that a page elsewhere cannot pass it on.
pub fn words(nonce: &str, origin: &str) -> String {
    format!("routedock browser key 1\n{nonce}\n{origin}")
}

/// Whether `key` (a P-256 point, base64) made `signature` (r and s, base64) over `words`: the key's name if so.
pub fn check(key: &str, signature: &str, words: &str) -> Option<String> {
    use ring::signature::{ECDSA_P256_SHA256_FIXED, UnparsedPublicKey};
    let point = crate::lock::unb64(key)?;
    let signature = crate::lock::unb64(signature)?;
    UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, &point).verify(words.as_bytes(), &signature).ok()?;
    Some(crate::util::sha256_hex(&point))
}

/// Tests: a browser's key made here.
#[derive(Clone)]
pub struct TestKey(std::sync::Arc<ring::signature::EcdsaKeyPair>);

impl TestKey {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        use ring::signature::{ECDSA_P256_SHA256_FIXED_SIGNING as KIND, EcdsaKeyPair};
        let random = ring::rand::SystemRandom::new();
        let made = EcdsaKeyPair::generate_pkcs8(&KIND, &random).expect("a key");
        Self(EcdsaKeyPair::from_pkcs8(&KIND, made.as_ref(), &random).expect("a key").into())
    }

    pub fn public(&self) -> String {
        use ring::signature::KeyPair;
        crate::lock::b64(self.0.public_key().as_ref())
    }

    pub fn sign(&self, words: &str) -> String {
        let made = self.0.sign(&ring::rand::SystemRandom::new(), words.as_bytes()).expect("a signature");
        crate::lock::b64(made.as_ref())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_signature_is_for_one_connection_at_one_address() {
        let (key, other) = (TestKey::new(), TestKey::new());
        let said = words("n1", "https://a.example");
        let signature = key.sign(&said);
        let name = check(&key.public(), &signature, &said);
        assert_eq!(name, check(&key.public(), &key.sign(&words("n2", "x")), &words("n2", "x")));
        assert!(name.is_some());
        assert_eq!(check(&other.public(), &signature, &said), None);
        for (nonce, origin) in [("n2", "https://a.example"), ("n1", "https://b.example")] {
            assert_eq!(check(&key.public(), &signature, &words(nonce, origin)), None);
        }
        assert_eq!(check("", "", &said), None);
    }
}
