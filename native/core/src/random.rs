//! The system's secure random source (in a browser its own: web-core).

pub fn fill(to: &mut [u8]) {
    use ring::rand::{SecureRandom, SystemRandom};
    SystemRandom::new().fill(to).expect("the system has a secure random source");
}
