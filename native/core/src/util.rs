//! Small helpers more than one module needs.

use ring::rand::{SecureRandom, SystemRandom};

/// lower-case hex of bytes
pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

pub fn sha256_hex(b: &[u8]) -> String {
    use sha2::Digest;
    hex(&sha2::Sha256::digest(b))
}

/// this PC's name ("": it cannot be told)
pub fn pc_name() -> String {
    let named = |k: &str| std::env::var(k).ok().filter(|n| !n.is_empty());
    if let Some(n) = named("COMPUTERNAME").or_else(|| named("HOSTNAME")) {
        return n;
    }
    #[cfg(unix)]
    {
        let mut buf = [0u8; 256];
        // SAFETY: the length is one less than the buffer's, so the name always ends in a zero
        if unsafe { libc::gethostname(buf.as_mut_ptr().cast(), buf.len() - 1) } == 0 {
            let name = buf.split(|b| *b == 0).next().unwrap_or_default();
            return String::from_utf8_lossy(name).into_owned();
        }
    }
    String::new()
}

/// bytes from the system's secure random source
pub fn random_bytes(n: usize) -> Vec<u8> {
    let mut buf = vec![0u8; n];
    // (it does not fail on any system the app runs on; going on with zeros would hand out guessable tokens)
    SystemRandom::new().fill(&mut buf).expect("the system's secure random source");
    buf
}

/// `bytes` random bytes as hex (tokens, passwords the app makes for itself)
pub fn random_hex(bytes: usize) -> String {
    hex(&random_bytes(bytes))
}

/// The secret part of an address: 11 letters and digits (65 bits, as long as a YouTube video's). No "-" or "_":
/// apps leave them out of a link at its end.
pub fn random_id() -> String {
    const OF: &[u8; 62] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
    let mut out = String::new();
    while out.len() < 11 {
        // (past 248 the first letters would come more often)
        let picked = random_bytes(16).into_iter().filter(|b| *b < 248).map(|b| char::from(OF[usize::from(b % 62)]));
        out.extend(picked.take(11 - out.len()));
    }
    out
}

/// a TCP port on 127.0.0.1 that is free now
pub fn free_port() -> std::io::Result<u16> {
    Ok(std::net::TcpListener::bind("127.0.0.1:0")?.local_addr()?.port())
}

/// A port free on `ip` for both TCP and UDP (HTTP/3 next to HTTPS; a card's TCP and UDP). Windows keeps ranges
/// of 100 ports for TCP or UDP alone (Hyper-V, WinNAT) and hands ports out nearly in order, so the ports it picks
/// can fall in such a range many times in a row: after its first pick, random ports are tried, each for both.
pub fn free_port_tcp_udp(ip: std::net::IpAddr) -> std::io::Result<u16> {
    let mut last = std::io::Error::other("no free port");
    for i in 0..200 {
        let port = if i == 0 {
            std::net::UdpSocket::bind((ip, 0))?.local_addr()?.port()
        } else {
            let r = random_bytes(2);
            20000 + (u16::from_le_bytes([r[0], r[1]]) % 40000)
        };
        match (std::net::TcpListener::bind((ip, port)), std::net::UdpSocket::bind((ip, port))) {
            (Ok(_), Ok(_)) => return Ok(port),
            (Err(e), _) | (_, Err(e)) => last = e,
        }
    }
    Err(last)
}

/// a length of time as the user reads it: "45 s", "12 min", "3 h 5 min", "2 d 4 h"
pub fn duration_text(s: u64) -> String {
    use crate::i18n::tr;
    if s < 60 {
        tr("{n} s").replace("{n}", &s.to_string())
    } else if s < 3600 {
        tr("{n} min").replace("{n}", &(s / 60).to_string())
    } else if s < 86400 {
        // (whole hours and days without the zero: "3 h", not "3 h 0 min")
        if s % 3600 < 60 {
            return tr("{n} h").replace("{n}", &(s / 3600).to_string());
        }
        tr("{n} h {m} min").replace("{n}", &(s / 3600).to_string()).replace("{m}", &(s % 3600 / 60).to_string())
    } else if s % 86400 < 3600 {
        tr("{n} d").replace("{n}", &(s / 86400).to_string())
    } else {
        tr("{n} d {m} h").replace("{n}", &(s / 86400).to_string()).replace("{m}", &(s % 86400 / 3600).to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_short_and_keeps_its_letters() {
        let (a, b) = (random_id(), random_id());
        assert!(a.len() == 11 && a.bytes().all(|c| c.is_ascii_alphanumeric()) && a != b, "{a} {b}");
    }

    #[test]
    fn durations_read_short() {
        assert_eq!(duration_text(45), "45 s");
        assert_eq!(duration_text(12 * 60), "12 min");
        assert_eq!(duration_text(3600), "1 h");
        assert_eq!(duration_text(3 * 3600 + 5 * 60), "3 h 5 min");
        assert_eq!(duration_text(86400 + 3600), "1 d 1 h");
        assert_eq!(duration_text(14 * 86400), "14 d");
    }

    #[test]
    fn a_port_for_tcp_and_udp() {
        let ip: std::net::IpAddr = [127, 0, 0, 1].into();
        // (many times: the ports Windows keeps for one of the two come in runs)
        for _ in 0..300 {
            let p = free_port_tcp_udp(ip).unwrap();
            let _t = std::net::TcpListener::bind((ip, p)).unwrap();
            let _u = std::net::UdpSocket::bind((ip, p)).unwrap();
        }
    }

    #[test]
    fn helpers() {
        assert_eq!(hex(&[0, 0xab, 0x10]), "00ab10");
        assert_eq!(random_hex(8).len(), 16);
        assert_ne!(random_bytes(16), random_bytes(16));
        assert!(free_port().unwrap() > 0);
    }
}
