//! Certificates for other devices of the web app: RouteDock's own authority issues one for each device, as a `.p12`
//! file, and who comes without one gets a fixed page only.
//!
//! The handshake takes any certificate whose key the device has. Which one it is, is looked up in the list for each
//! request: one taken off the list stops at once, on connections that are open too, and the device is told why instead
//! of meeting a broken connection.

use crate::wipe::Wiped;
use aes::cipher::{BlockModeEncrypt, KeyIvInit, block_padding::Pkcs7};
use rustls::pki_types::{CertificateDer, UnixTime};
use rustls::server::danger::{ClientCertVerified, ClientCertVerifier};
use rustls::{DigitallySignedStruct, DistinguishedName, Error, SignatureScheme};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use yasna::Tag;
use yasna::models::ObjectIdentifier;
use zeroize::Zeroizing;

/// how long one lasts, and from when on its end is told
pub const DAYS: i64 = 365;
pub const SOON: i64 = 30 * 86400;

/// The authority: a name of its own, by which browsers find the certificates to offer, and its key.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Authority {
    name: String,
    key: Wiped,
}

/// One issued. (The device alone has its key.)
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Issued {
    pub id: String,
    pub name: String,
    pub sha256: String,
    pub made: i64,
    pub until: i64,
}

/// What goes to the device.
pub struct File {
    pub p12: Vec<u8>,
    pub password: Wiped,
}

fn params(name: &str, now: i64) -> Result<rcgen::CertificateParams, String> {
    let mut p = rcgen::CertificateParams::new(vec![]).map_err(|e| e.to_string())?;
    p.distinguished_name = rcgen::DistinguishedName::new();
    p.distinguished_name.push(rcgen::DnType::CommonName, name);
    let at = |t: i64| time::OffsetDateTime::from_unix_timestamp(t).map_err(|e| e.to_string());
    (p.not_before, p.not_after) = (at(now - 86400)?, at(now + DAYS * 86400)?);
    Ok(p)
}

impl Authority {
    /// The authority that is there, or a new one.
    fn ready(&mut self) -> Result<rcgen::KeyPair, String> {
        if let Ok(key) = rcgen::KeyPair::from_pem(&self.key) {
            return Ok(key);
        }
        let key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256).map_err(|e| e.to_string())?;
        self.name = format!("RouteDock devices {}", crate::util::random_hex(4));
        self.key = key.serialize_pem().into();
        Ok(key)
    }

    /// Its name as browsers are told it.
    pub fn subject(&self) -> Vec<u8> {
        yasna::construct_der(|w| {
            w.write_sequence(|w| {
                w.next().write_set(|w| {
                    w.next().write_sequence(|w| {
                        w.next().write_oid(&oid(&[2, 5, 4, 3]));
                        w.next().write_utf8_string(&self.name);
                    })
                })
            })
        })
    }

    /// A certificate for the device `name`.
    pub fn issue(&mut self, name: &str, now: i64) -> Result<(Issued, File), String> {
        let own = self.ready()?;
        let issuer = rcgen::Issuer::new(params(&self.name, now)?, own);
        let key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256).map_err(|e| e.to_string())?;
        let mut p = params(name, now)?;
        p.is_ca = rcgen::IsCa::ExplicitNoCa;
        p.key_usages = vec![rcgen::KeyUsagePurpose::DigitalSignature];
        p.extended_key_usages = vec![rcgen::ExtendedKeyUsagePurpose::ClientAuth];
        let cert = p.signed_by(&key, &issuer).map_err(|e| e.to_string())?;
        // (typed on a phone: no letters that look alike)
        let password = password()?;
        let p12 = p12(cert.der(), &Zeroizing::new(key.serialize_der()), name, &password)?;
        let sha256 = crate::util::sha256_hex(cert.der());
        let issued =
            Issued { id: crate::util::random_hex(6), name: name.into(), sha256, made: now, until: now + DAYS * 86400 };
        Ok((issued, File { p12, password }))
    }
}

fn random<const N: usize>() -> Result<[u8; N], String> {
    let mut out = [0; N];
    ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut out).map_err(|e| e.to_string())?;
    Ok(out)
}

/// 16 letters in fours: 80 bits
fn password() -> Result<Wiped, String> {
    const LETTERS: &[u8; 32] = b"abcdefghijkmnpqrstuvwxyz23456789";
    let mut out = Wiped::default();
    for (i, b) in Zeroizing::new(random::<16>()?).iter().enumerate() {
        out.push_str(if i > 0 && i % 4 == 0 { "-" } else { "" });
        out.push_str((LETTERS[usize::from(b % 32)] as char).encode_utf8(&mut [0; 4]));
    }
    Ok(out)
}

fn oid(parts: &[u64]) -> ObjectIdentifier {
    ObjectIdentifier::from_slice(parts)
}

const ROUNDS: u32 = 100_000;
const PKCS7: [u64; 6] = [1, 2, 840, 113549, 1, 7];
const PKCS12_BAGS: [u64; 9] = [1, 2, 840, 113549, 1, 12, 10, 1, 0];

fn pkcs7(kind: u64) -> ObjectIdentifier {
    oid(&[&PKCS7[..], &[kind]].concat())
}

fn bag(kind: u64) -> ObjectIdentifier {
    oid(&[&PKCS12_BAGS[..8], &[kind]].concat())
}

/// PBES2 with PBKDF2-HMAC-SHA256 and AES-256-CBC: its parameters, and `data` under the password.
fn sealed(data: &[u8], password: &str) -> Result<(Vec<u8>, Vec<u8>), String> {
    let (salt, iv) = (random::<16>()?, random::<16>()?);
    let mut key = Zeroizing::new([0; 32]);
    let rounds = std::num::NonZeroU32::new(ROUNDS).unwrap();
    ring::pbkdf2::derive(ring::pbkdf2::PBKDF2_HMAC_SHA256, rounds, &salt, password.as_bytes(), &mut key[..]);
    let out = cbc::Encryptor::<aes::Aes256>::new((&*key).into(), &iv.into()).encrypt_padded_vec::<Pkcs7>(data);
    let how = yasna::construct_der(|w| {
        w.write_sequence(|w| {
            w.next().write_oid(&oid(&[1, 2, 840, 113549, 1, 5, 13]));
            w.next().write_sequence(|w| {
                w.next().write_sequence(|w| {
                    w.next().write_oid(&oid(&[1, 2, 840, 113549, 1, 5, 12]));
                    w.next().write_sequence(|w| {
                        w.next().write_bytes(&salt);
                        w.next().write_u32(ROUNDS);
                        w.next().write_sequence(|w| {
                            w.next().write_oid(&oid(&[1, 2, 840, 113549, 2, 9]));
                            w.next().write_null();
                        });
                    });
                });
                w.next().write_sequence(|w| {
                    w.next().write_oid(&oid(&[2, 16, 840, 1, 101, 3, 4, 1, 42]));
                    w.next().write_bytes(&iv);
                });
            });
        })
    });
    Ok((how, out))
}

/// The key of the file's checksum (RFC 7292, appendix B, for SHA-256 and one block of output).
fn mac_key(password: &str, salt: &[u8], rounds: u32) -> [u8; 32] {
    const BLOCK: usize = 64;
    let whole = |n: usize| n.div_ceil(BLOCK) * BLOCK;
    let wide = || password.encode_utf16().chain([0]).flat_map(u16::to_be_bytes);
    let n = whole(wide().count());
    let mut first = Zeroizing::new(Vec::with_capacity(BLOCK + whole(salt.len()) + n));
    first.extend([3; BLOCK]);
    first.extend(salt.iter().cycle().take(whole(salt.len())));
    first.extend(wide().cycle().take(n));
    let digest = |b: &[u8]| ring::digest::digest(&ring::digest::SHA256, b);
    let last = (1..rounds).fold(digest(&first), |d, _| digest(d.as_ref()));
    last.as_ref().try_into().expect("32 bytes")
}

/// The certificate and its key in one file. RouteDock's authority is left out: a device that took it in could be
/// asked to trust it for everything.
fn p12(cert: &[u8], key: &[u8], name: &str, password: &str) -> Result<Vec<u8>, String> {
    let id = ring::digest::digest(&ring::digest::SHA256, cert);
    // (by the first they are known to belong together)
    let marks = |w: &mut yasna::DERWriterSet| {
        w.next().write_sequence(|w| {
            w.next().write_oid(&oid(&[1, 2, 840, 113549, 1, 9, 20]));
            w.next().write_set(|w| w.next().write_bmp_string(name));
        });
        w.next().write_sequence(|w| {
            w.next().write_oid(&oid(&[1, 2, 840, 113549, 1, 9, 21]));
            w.next().write_set(|w| w.next().write_bytes(id.as_ref()));
        });
    };
    let certs = yasna::construct_der(|w| {
        w.write_sequence(|w| {
            w.next().write_sequence(|w| {
                w.next().write_oid(&bag(3));
                w.next().write_tagged(Tag::context(0), |w| {
                    w.write_sequence(|w| {
                        w.next().write_oid(&oid(&[1, 2, 840, 113549, 1, 9, 22, 1]));
                        w.next().write_tagged(Tag::context(0), |w| w.write_bytes(cert));
                    })
                });
                w.next().write_set(marks);
            })
        })
    });
    let (cert_how, cert_sealed) = sealed(&certs, password)?;
    let (key_how, key_sealed) = sealed(key, password)?;
    let keys = yasna::construct_der(|w| {
        w.write_sequence(|w| {
            w.next().write_sequence(|w| {
                w.next().write_oid(&bag(2));
                w.next().write_tagged(Tag::context(0), |w| {
                    w.write_sequence(|w| {
                        w.next().write_der(&key_how);
                        w.next().write_bytes(&key_sealed);
                    })
                });
                w.next().write_set(marks);
            })
        })
    });
    let all = yasna::construct_der(|w| {
        w.write_sequence(|w| {
            w.next().write_sequence(|w| {
                w.next().write_oid(&pkcs7(6));
                w.next().write_tagged(Tag::context(0), |w| {
                    w.write_sequence(|w| {
                        w.next().write_u8(0);
                        w.next().write_sequence(|w| {
                            w.next().write_oid(&pkcs7(1));
                            w.next().write_der(&cert_how);
                            w.next().write_tagged_implicit(Tag::context(0), |w| w.write_bytes(&cert_sealed));
                        });
                    })
                });
            });
            w.next().write_sequence(|w| {
                w.next().write_oid(&pkcs7(1));
                w.next().write_tagged(Tag::context(0), |w| w.write_bytes(&keys));
            });
        })
    });
    let salt = random::<16>()?;
    let mac = ring::hmac::Key::new(ring::hmac::HMAC_SHA256, &mac_key(password, &salt, ROUNDS));
    let mac = ring::hmac::sign(&mac, &all);
    Ok(yasna::construct_der(|w| {
        w.write_sequence(|w| {
            w.next().write_u8(3);
            w.next().write_sequence(|w| {
                w.next().write_oid(&pkcs7(1));
                w.next().write_tagged(Tag::context(0), |w| w.write_bytes(&all));
            });
            w.next().write_sequence(|w| {
                w.next().write_sequence(|w| {
                    w.next().write_sequence(|w| {
                        w.next().write_oid(&oid(&[2, 16, 840, 1, 101, 3, 4, 2, 1]));
                        w.next().write_null();
                    });
                    w.next().write_bytes(mac.as_ref());
                });
                w.next().write_bytes(&salt);
                w.next().write_u32(ROUNDS);
            });
        })
    }))
}

/// What the server takes: whose certificates to ask for, and each one's SHA-256 with its end.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Known {
    pub subject: Vec<u8>,
    pub list: HashMap<String, i64>,
}

/// Asks for a certificate, and goes on without one.
#[derive(Debug)]
pub struct Asks {
    hints: Vec<DistinguishedName>,
    algorithms: rustls::crypto::WebPkiSupportedAlgorithms,
}

impl Asks {
    pub fn new(subject: &[u8]) -> Asks {
        let algorithms = rustls::crypto::ring::default_provider().signature_verification_algorithms;
        Asks { hints: vec![DistinguishedName::from(subject.to_vec())], algorithms }
    }
}

type Signed = rustls::client::danger::HandshakeSignatureValid;

impl ClientCertVerifier for Asks {
    fn client_auth_mandatory(&self) -> bool {
        false
    }

    fn root_hint_subjects(&self) -> &[DistinguishedName] {
        &self.hints
    }

    // (whether it is one of ours is for `Known`: see above)
    fn verify_client_cert(
        &self,
        _: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: UnixTime,
    ) -> Result<ClientCertVerified, Error> {
        Ok(ClientCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<Signed, Error> {
        rustls::crypto::verify_tls12_signature(message, cert, dss, &self.algorithms)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<Signed, Error> {
        rustls::crypto::verify_tls13_signature(message, cert, dss, &self.algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algorithms.supported_schemes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_is_issued_and_names_its_authority() {
        let mut a = Authority::default();
        let now = crate::lock::now();
        let (one, file) = a.issue("Mina's phone", now).unwrap();
        let first = a.clone();
        let (two, other) = a.issue("Tablet", now).unwrap();
        assert!(a == first && one.sha256 != two.sha256 && file.password != other.password);
        assert!(file.password.len() == 19 && one.until - now == DAYS * 86400);
        let shown = format!("{a:?}");
        assert!(shown.contains(&a.name) && !shown.contains("PRIVATE KEY"));
        // the name the server asks for is the one in the certificates
        let key = rcgen::KeyPair::from_pem(&a.key).unwrap();
        let cert = params(&a.name, now).unwrap().self_signed(&key).unwrap();
        let (_, read) = x509_parser::parse_x509_certificate(cert.der()).unwrap();
        assert_eq!(read.issuer().as_raw(), a.subject());
    }

    /// (as other programs read it, where there is one to ask)
    #[test]
    fn the_file_opens_with_its_password_alone() {
        let (one, file) = Authority::default().issue("휴대폰", crate::lock::now()).unwrap();
        let path = std::env::temp_dir().join(format!("routedock-{}.p12", crate::util::random_hex(6)));
        std::fs::write(&path, &file.p12).unwrap();
        let open = |password: &str| {
            std::process::Command::new("openssl")
                .args(["pkcs12", "-nodes", "-passin", &format!("pass:{password}"), "-in"])
                .arg(&path)
                .output()
        };
        let (right, wrong) = (open(&file.password), open("another"));
        let _ = std::fs::remove_file(&path);
        let (Ok(right), Ok(wrong)) = (right, wrong) else { return };
        assert!(!wrong.status.success());
        let text = String::from_utf8_lossy(&right.stdout).into_owned();
        assert!(right.status.success(), "{}", String::from_utf8_lossy(&right.stderr));
        let pem = &text[text.find("-----BEGIN CERTIFICATE").unwrap()..];
        assert_eq!(crate::dashcert::info_pem(pem).unwrap().sha256, one.sha256);
        assert!(text.contains("PRIVATE KEY"));
    }
}
