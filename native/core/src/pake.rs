//! Signing in without sending the password: OPAQUE (RFC 9807). The browser and RouteDock show each other that they know
//! it, and what is kept here is no password: with it alone nobody signs in, and guessing takes `STRETCH` each time.
//!
//! The browser's side is built from this file too (web-core).

use base64::{Engine, engine::general_purpose::STANDARD as B64};
use opaque_ke::argon2::{Algorithm, Argon2, Params, Version};
use opaque_ke::generic_array::{ArrayLength, GenericArray};
use opaque_ke::{
    CipherSuite, ClientLogin, ClientLoginFinishParameters, ClientRegistration, ClientRegistrationFinishParameters,
    CredentialFinalization, CredentialRequest, CredentialResponse, Identifiers, RegistrationRequest,
    RegistrationResponse, RegistrationUpload, Ristretto255, ServerLogin, ServerLoginParameters, ServerRegistration,
    ServerSetup, TripleDh, errors::InternalError, ksf::Ksf, rand::CryptoRng, rand::RngCore,
};
use zeroize::Zeroizing;

/// Argon2id: KiB, passes, lanes. (A browser has one thread, and an old phone little memory.)
const STRETCH: (u32, u32, u32) = (32 * 1024, 3, 1);
const CONTEXT: &[u8] = b"routedock web app 1";
const SERVER: &[u8] = b"RouteDock";
/// as the browser counts them: what is kept here does not tell how long it is
pub const MIN: usize = 8;
pub const MAX: usize = 256;

#[derive(Default)]
pub struct Stretch;

impl Ksf for Stretch {
    fn hash<L: ArrayLength<u8>>(&self, input: GenericArray<u8, L>) -> Result<GenericArray<u8, L>, InternalError> {
        let (m, t, p) = STRETCH;
        let params = Params::new(m, t, p, None).map_err(|_| InternalError::KsfError)?;
        let mut out = GenericArray::default();
        // (the input is a secret of the password's own already: the oblivious function has its salt)
        Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
            .hash_password_into(&input, &[0; 16], &mut out)
            .map_err(|_| InternalError::KsfError)?;
        Ok(out)
    }
}

struct Suite;

impl CipherSuite for Suite {
    type OprfCs = Ristretto255;
    type KeyExchange = TripleDh<Ristretto255, sha2::Sha512>;
    type Ksf = Stretch;
}

struct Random;

impl RngCore for Random {
    fn next_u32(&mut self) -> u32 {
        let mut b = [0; 4];
        self.fill_bytes(&mut b);
        u32::from_le_bytes(b)
    }

    fn next_u64(&mut self) -> u64 {
        let mut b = [0; 8];
        self.fill_bytes(&mut b);
        u64::from_le_bytes(b)
    }

    fn fill_bytes(&mut self, to: &mut [u8]) {
        crate::random::fill(to);
    }

    fn try_fill_bytes(&mut self, to: &mut [u8]) -> Result<(), opaque_ke::rand::Error> {
        self.fill_bytes(to);
        Ok(())
    }
}

impl CryptoRng for Random {}

fn read(text: &str) -> Option<Vec<u8>> {
    B64.decode(text).ok()
}

fn ids(user: &str) -> Identifiers<'_> {
    Identifiers { client: Some(user.as_bytes()), server: Some(SERVER) }
}

/// A name to sign in with as it is kept: small letters, digits and a few marks. (Both sides bind the password to it.)
pub fn clean_user(text: &str) -> Option<String> {
    let user = text.trim().to_ascii_lowercase();
    let fits = |c: char| c.is_ascii_alphanumeric() || "._-@".contains(c);
    ((3..=32).contains(&user.len()) && user.chars().all(fits)).then_some(user)
}

/// Whose password it is, and the password, while a browser waits for the answer.
struct Typed {
    user: String,
    password: Zeroizing<String>,
}

impl Typed {
    fn new(user: &str, password: &str) -> Self {
        Self { user: clean_user(user).unwrap_or_default(), password: password.to_string().into() }
    }
}

/// What a browser keeps between the two messages of a sign-in.
pub struct Entering(ClientLogin<Suite>, Typed);

pub fn enter(user: &str, password: &str) -> Option<(Entering, String)> {
    let r = ClientLogin::<Suite>::start(&mut Random, password.as_bytes()).ok()?;
    Some((Entering(r.state, Typed::new(user, password)), B64.encode(r.message.serialize())))
}

impl Entering {
    /// The proof to send (None: the password is wrong, or the other side does not know the account's).
    pub fn prove(self, answer: &str) -> Option<String> {
        let Self(state, t) = self;
        let answer = CredentialResponse::deserialize(&read(answer)?).ok()?;
        let with = ClientLoginFinishParameters::new(Some(CONTEXT), ids(&t.user), None);
        let r = state.finish(&mut Random, t.password.as_bytes(), answer, with).ok()?;
        Some(B64.encode(r.message.serialize()))
    }
}

/// The same while a password is chosen.
pub struct Choosing(ClientRegistration<Suite>, Typed);

pub fn choose(user: &str, password: &str) -> Option<(Choosing, String)> {
    let r = ClientRegistration::<Suite>::start(&mut Random, password.as_bytes()).ok()?;
    Some((Choosing(r.state, Typed::new(user, password)), B64.encode(r.message.serialize())))
}

impl Choosing {
    /// What the account is kept with.
    pub fn finish(self, answer: &str) -> Option<String> {
        let Self(state, t) = self;
        let answer = RegistrationResponse::deserialize(&read(answer)?).ok()?;
        let with = ClientRegistrationFinishParameters::new(ids(&t.user), None);
        let r = state.finish(&mut Random, t.password.as_bytes(), answer, with).ok()?;
        Some(B64.encode(r.message.serialize()))
    }
}

/// RouteDock's own keys, for all accounts: without them every password must be chosen again.
pub struct Server(ServerSetup<Suite>);

/// A sign-in that waits for its proof.
pub struct Asked(ServerLogin<Suite>);

impl Server {
    pub fn new() -> Self {
        Self(ServerSetup::new(&mut Random))
    }

    pub fn read(text: &str) -> Option<Self> {
        ServerSetup::deserialize(&read(text)?).ok().map(Self)
    }

    pub fn text(&self) -> String {
        B64.encode(self.0.serialize())
    }

    /// The answer to `choose`.
    pub fn offer(&self, user: &str, start: &str) -> Option<String> {
        let start = RegistrationRequest::deserialize(&read(start)?).ok()?;
        let r = ServerRegistration::<Suite>::start(&self.0, start, user.as_bytes()).ok()?;
        Some(B64.encode(r.message.serialize()))
    }

    /// The answer to `enter`. Without an account (`kept` None) one that looks the same, and no proof fits.
    pub fn ask(&self, user: &str, kept: Option<&str>, start: &str) -> Option<(Asked, String)> {
        let start = CredentialRequest::deserialize(&read(start)?).ok()?;
        let kept = match kept {
            Some(k) => Some(ServerRegistration::finish(RegistrationUpload::<Suite>::deserialize(&read(k)?).ok()?)),
            None => None,
        };
        let with = ServerLoginParameters { context: Some(CONTEXT), identifiers: ids(user) };
        let r = ServerLogin::start(&mut Random, &self.0, kept, start, user.as_bytes(), with).ok()?;
        Some((Asked(r.state), B64.encode(r.message.serialize())))
    }

    /// What `password` is kept as: chosen on this PC, both sides at once.
    pub fn keep(&self, user: &str, password: &str) -> Option<String> {
        let (state, start) = choose(user, password)?;
        state.finish(&self.offer(user, &start)?)
    }
}

impl Default for Server {
    fn default() -> Self {
        Self::new()
    }
}

impl Asked {
    pub fn right(self, user: &str, proof: &str) -> bool {
        let Some(proof) = read(proof).and_then(|p| CredentialFinalization::deserialize(&p).ok()) else { return false };
        let with = ServerLoginParameters { context: Some(CONTEXT), identifiers: ids(user) };
        self.0.finish(proof, with).is_ok()
    }
}

/// Whether `text` can be what `Choosing` makes.
pub fn keepable(text: &str) -> bool {
    read(text).is_some_and(|b| RegistrationUpload::<Suite>::deserialize(&b).is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn enters(server: &Server, user: &str, kept: Option<&str>, password: &str) -> bool {
        let (state, start) = enter(user, password).unwrap();
        let (asked, answer) = server.ask(user, kept, &start).unwrap();
        state.prove(&answer).is_some_and(|p| asked.right(user, &p))
    }

    #[test]
    fn a_name_to_sign_in_with() {
        assert_eq!(clean_user(" Mina.K ").as_deref(), Some("mina.k"));
        for bad in ["", "ab", "a b c", "미나미나", "a/b/c", &"x".repeat(33)] {
            assert_eq!(clean_user(bad), None, "{bad}");
        }
    }

    #[test]
    fn only_the_right_password_of_the_right_account() {
        let password = crate::util::random_hex(8);
        let server = Server::read(&Server::new().text()).unwrap();
        let kept = server.keep("mina", &password).unwrap();
        assert!(keepable(&kept) && !kept.contains(&password) && !keepable("AAAA") && !keepable("?"));
        assert!(enters(&server, "mina", Some(&kept), &password));
        assert!(!enters(&server, "mina", Some(&kept), &crate::util::random_hex(8)));
        assert!(!enters(&server, "jun", Some(&kept), &password));
        assert!(!enters(&server, "mina", None, &password));
        assert!(!enters(&Server::new(), "mina", Some(&kept), &password));
    }

    #[test]
    fn a_proof_is_good_for_its_own_question_alone() {
        let password = crate::util::random_hex(8);
        let server = Server::new();
        let kept = server.keep("mina", &password).unwrap();
        let (state, start) = enter("mina", &password).unwrap();
        let (asked, answer) = server.ask("mina", Some(&kept), &start).unwrap();
        let (again, _) = server.ask("mina", Some(&kept), &start).unwrap();
        let proof = state.prove(&answer).unwrap();
        assert!(!again.right("mina", &proof) && asked.right("mina", &proof));
    }

    #[test]
    fn one_who_is_not_there_is_answered_alike() {
        let server = Server::new();
        let kept = server.keep("mina", &crate::util::random_hex(8)).unwrap();
        let (_, start) = enter("mina", &crate::util::random_hex(8)).unwrap();
        let size = |k: Option<&str>| server.ask("mina", k, &start).unwrap().1.len();
        assert_eq!(size(Some(&kept)), size(None));
    }
}
