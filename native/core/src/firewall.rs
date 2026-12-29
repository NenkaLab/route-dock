//! Whether Windows Firewall lets other devices reach RouteDock's programs, and the rule that does. Windows makes
//! rules that block when its permission prompt is closed or refused, one per program file: a new engine version is a
//! new file, so it can happen again after an update. The rules are read without administrator rights; changing them
//! asks for them (UAC).

use crate::i18n::tr;
use crate::platform::FW_RULE;
use serde_json::Value;
use std::path::{Path, PathBuf};

/// the name of the rule that lets a program in
pub const ALLOW_RULE: &str = "RouteDock - Allow";

/// network kinds, as Windows counts them (NET_FW_PROFILE_TYPE2)
pub const DOMAIN: u8 = 1;
pub const PRIVATE: u8 = 2;
pub const PUBLIC: u8 = 4;

/// An active rule for incoming connections.
#[derive(Clone, Debug, PartialEq)]
pub struct Rule {
    /// it lets them in (false: it refuses them)
    pub allow: bool,
    pub name: String,
    /// "" = any
    pub program: String,
    pub tcp: bool,
    pub udp: bool,
    /// the network kinds it is for
    pub profiles: u8,
    /// its ports (from, to); empty = all
    ports: Vec<(u16, u16)>,
}

/// A rule as Windows keeps it ("v2.10|Action=Block|Active=TRUE|Dir=In|Protocol=6|Profile=Private|App=C:\x.exe|…"),
/// when it is about programs like these. One limited to some addresses, interfaces, users or services decides nothing.
pub fn parse(text: &str) -> Option<Rule> {
    let mut b = Rule {
        allow: false,
        name: String::new(),
        program: String::new(),
        tcp: true,
        udp: true,
        profiles: 0,
        ports: vec![],
    };
    let (mut block, mut active, mut incoming) = (false, false, false);
    for part in text.split('|') {
        let Some((k, v)) = part.split_once('=') else { continue };
        match k {
            "Action" => (block, b.allow) = (v.eq_ignore_ascii_case("block"), v.eq_ignore_ascii_case("allow")),
            "Active" => active = v.eq_ignore_ascii_case("true"),
            "Dir" => incoming = v.eq_ignore_ascii_case("in"),
            "Protocol" => (b.tcp, b.udp) = (v == "6", v == "17"),
            "Profile" => {
                b.profiles |= match v {
                    "Domain" => DOMAIN,
                    "Private" => PRIVATE,
                    "Public" => PUBLIC,
                    _ => 0,
                }
            }
            "App" => b.program = expand(v),
            "Name" => b.name = v.to_string(),
            "LPort" | "LPort2_10" => {
                let (from, to) = v.split_once('-').unwrap_or((v, v));
                b.ports.push((from.parse().ok()?, to.parse().ok()?));
            }
            k if LIMITS.iter().any(|x| k.starts_with(x)) => return None,
            _ => {}
        }
    }
    if b.profiles == 0 {
        b.profiles = DOMAIN | PRIVATE | PUBLIC;
    }
    let about = !b.program.is_empty() || b.allow;
    ((block || b.allow) && active && incoming && about && (b.tcp || b.udp)).then_some(b)
}

/// what narrows a rule to less than a program and its ports
const LIMITS: [&str; 13] =
    ["RA4", "RA6", "LA4", "LA6", "RPort", "IF", "Svc", "AppPkgId", "LUAuth", "LUOwn", "RUAuth", "RMauth", "Security"];

/// "%ProgramFiles%\x" -> the path (an unknown variable stays)
fn expand(path: &str) -> String {
    match path.strip_prefix('%').and_then(|p| p.split_once('%')) {
        Some((var, rest)) => std::env::var(var).map_or_else(|_| path.to_string(), |v| v + rest),
        None => path.to_string(),
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    pub rules: Vec<Rule>,
    /// the kinds of the networks this PC is on, where the firewall is on
    pub profiles: u8,
    /// of those, where what no rule speaks of is let in
    pub open: u8,
    /// of those, where no rule lets anything in ("Block all incoming connections")
    pub sealed: u8,
}

/// Whether other devices get to a program.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Access {
    /// no firewall is on where this PC is
    Off,
    Open,
    /// on some of the networks this PC is on
    Part,
    Shut,
    /// "Block external access" is on
    Purpose,
}

impl Access {
    /// (as the window is told)
    pub fn code(self) -> &'static str {
        match self {
            Access::Off => "off",
            Access::Open => "open",
            Access::Part => "part",
            Access::Shut => "shut",
            Access::Purpose => "purpose",
        }
    }
}

impl State {
    /// "Block external access" is on: other devices are kept out because the user said so
    fn on_purpose(&self) -> bool {
        self.rules.iter().any(|b| !b.allow && b.name == FW_RULE)
    }

    /// The kinds of the networks this PC is on from which `program` cannot be reached on `port` (0 = none).
    pub fn blocked(&self, program: &Path, transport: &str, port: u16) -> u8 {
        if self.on_purpose() {
            return 0;
        }
        self.ruled(false, program, transport, port)
    }

    /// The kinds of the networks this PC is on for which a rule allows (or refuses) this.
    fn ruled(&self, allow: bool, program: &Path, transport: &str, port: u16) -> u8 {
        let program = program.display().to_string();
        let of = |b: &&Rule| {
            b.allow == allow
                && (b.program.is_empty() || b.program.eq_ignore_ascii_case(&program))
                && (if transport == "udp" { b.udp } else { b.tcp })
                && (b.ports.is_empty() || b.ports.iter().any(|(from, to)| (*from..=*to).contains(&port)))
        };
        self.rules.iter().filter(of).fold(0, |all, b| all | b.profiles) & self.profiles
    }

    /// Whether other devices get to `program` at `port`, over each of `transports`.
    pub fn access(&self, program: &Path, transports: &[&str], port: u16) -> Access {
        if self.profiles == 0 {
            return Access::Off;
        }
        if self.on_purpose() {
            return Access::Purpose;
        }
        let of = |t: &&str| {
            let let_in = self.ruled(true, program, t, port) | self.open;
            let_in & !self.ruled(false, program, t, port) & !self.sealed
        };
        match transports.iter().fold(self.profiles, |all, t| all & of(t)) {
            0 => Access::Shut,
            p if p == self.profiles => Access::Open,
            _ => Access::Part,
        }
    }
}

/// What other devices cannot reach.
#[derive(Clone, Debug, PartialEq)]
pub struct Shut {
    /// the card's id ("" = one of the app's own servers)
    pub id: String,
    pub program: PathBuf,
    /// the kinds of the networks it is shut on; `part`: this PC is on others too, where it is not
    pub profiles: u8,
    pub part: bool,
}

impl Shut {
    /// the line on its block and in the settings
    pub fn text(&self) -> String {
        let text = tr("Windows Firewall blocks other devices");
        if !self.part {
            return text;
        }
        let kinds = [(DOMAIN, "domain networks"), (PRIVATE, "private networks"), (PUBLIC, "public networks")];
        let kinds: Vec<String> = kinds.iter().filter(|(k, _)| self.profiles & k != 0).map(|(_, t)| tr(t)).collect();
        format!("{text} ({})", kinds.join(", "))
    }
}

/// whether other devices may connect to a card (a WireGuard server has no address to listen on: it is open always)
pub fn open_to_others(ib: &Value) -> bool {
    match ib["type"].as_str().unwrap_or("") {
        "tun" => false,
        "wireguard" => true,
        _ => !crate::singbox::is_loopback_host(ib["host"].as_str().unwrap_or("")),
    }
}

/// what answers for a card: the official Hysteria2 core for an open Hysteria2 server, sing-box for the rest
fn program_of<'a>(ib: &Value, sing_box: Option<&'a Path>, hysteria: Option<&'a Path>) -> Option<&'a Path> {
    if ib["type"] == "hysteria2" { hysteria } else { sing_box }
}

fn port_of(ib: &Value) -> u16 {
    ib["port"].as_u64().and_then(|p| u16::try_from(p).ok()).unwrap_or(0)
}

/// Of the cards other devices may connect to: the card's id, its program, whether they get to it.
pub fn cards_access(
    st: &State,
    cards: &[Value],
    sing_box: Option<&Path>,
    hysteria: Option<&Path>,
) -> Vec<(String, PathBuf, Access)> {
    let of = |p: &Value| {
        let ib = &p["inbound"];
        let program = program_of(ib, sing_box, hysteria).filter(|_| open_to_others(ib))?;
        let access = st.access(program, &crate::checks::transports(ib), port_of(ib));
        Some((p["id"].as_str().unwrap_or("").to_string(), program.to_path_buf(), access))
    };
    cards.iter().filter_map(of).collect()
}

/// The cards other devices may connect to and a rule blocks.
pub fn shut_cards(st: &State, cards: &[Value], sing_box: Option<&Path>, hysteria: Option<&Path>) -> Vec<Shut> {
    let mut out = vec![];
    for p in cards {
        let ib = &p["inbound"];
        if !open_to_others(ib) {
            continue;
        }
        let Some(program) = program_of(ib, sing_box, hysteria) else { continue };
        let port = port_of(ib);
        let on = crate::checks::transports(ib).iter().fold(0, |all, t| all | st.blocked(program, t, port));
        out.extend(shut(st, p["id"].as_str().unwrap_or(""), program, on));
    }
    out
}

/// One of the app's own servers (the web app, the subscription) at `port` of `program`.
pub fn shut_server(st: &State, program: &Path, port: u16) -> Option<Shut> {
    shut(st, "", program, st.blocked(program, "tcp", port))
}

fn shut(st: &State, id: &str, program: &Path, profiles: u8) -> Option<Shut> {
    let part = profiles != st.profiles;
    (profiles != 0).then(|| Shut { id: id.into(), program: program.into(), profiles, part })
}

/// For the elevated cmd.exe: the rules that block `programs` go (for that program only), then each is let in on private
/// and public networks, as Windows' own prompt does.
pub fn allow_commands(st: &State, programs: &[PathBuf]) -> Result<String, String> {
    let mut cmds = vec![];
    for p in programs {
        let path = p.display().to_string();
        cmds.extend(delete_commands(st, false, &path)?);
        cmds.push(format!(
            "netsh advfirewall firewall add rule name=\"{ALLOW_RULE}\" dir=in action=allow program=\"{path}\" profile=private,public enable=yes"
        ));
    }
    Ok(cmds.join(" & "))
}

/// For the elevated cmd.exe: the rules that let `programs` in go (for those programs only).
pub fn forbid_commands(st: &State, programs: &[PathBuf]) -> Result<String, String> {
    let mut cmds = vec![];
    for p in programs {
        cmds.extend(delete_commands(st, true, &p.display().to_string())?);
    }
    Ok(cmds.join(" & "))
}

/// the deletion of the rules that allow (or refuse) the program at `path`, and of RouteDock's own
fn delete_commands(st: &State, allow: bool, path: &str) -> Result<Vec<String>, String> {
    let odd = |s: &str| s.chars().any(|c| "\"%^&|<>".contains(c));
    if odd(path) {
        return Err(tr(
            "The program path contains special characters (\" % ^ & | < >), so the rule cannot be created. Move it to another folder",
        ));
    }
    let mut names: Vec<&str> = vec![ALLOW_RULE];
    for b in st.rules.iter().filter(|b| b.allow == allow && b.program.eq_ignore_ascii_case(path)) {
        // (a name cmd.exe would read as something else is left; the check after it then says so)
        if !odd(&b.name) && !names.contains(&b.name.as_str()) {
            names.push(&b.name);
        }
    }
    let delete = |n| format!("netsh advfirewall firewall delete rule name=\"{n}\" dir=in program=\"{path}\" >nul 2>&1");
    Ok(names.into_iter().map(delete).collect())
}

/// Ask for administrator rights (UAC) and let `programs` in.
pub fn allow(programs: &[PathBuf]) -> Result<String, String> {
    crate::platform::run_elevated(&allow_commands(&read(), programs)?)?;
    let now = read();
    let left = |b: &Rule| !b.allow && programs.iter().any(|p| b.program.eq_ignore_ascii_case(&p.display().to_string()));
    if now.sealed != 0 || now.rules.iter().any(left) {
        return Err(tr("A rule still blocks it: remove it in Windows Defender Firewall"));
    }
    Ok(tr("Other devices can connect now"))
}

/// Ask for administrator rights (UAC) and no longer let `programs` in.
pub fn forbid(programs: &[PathBuf]) -> Result<String, String> {
    crate::platform::run_elevated(&forbid_commands(&read(), programs)?)?;
    let now = read();
    let left = |b: &Rule| b.allow && programs.iter().any(|p| b.program.eq_ignore_ascii_case(&p.display().to_string()));
    if now.open != 0 || now.rules.iter().any(left) {
        return Err(tr("Another rule still lets them in: remove it in Windows Defender Firewall"));
    }
    Ok(tr("The firewall no longer lets other devices in"))
}

/// The firewall now (nothing blocked where it cannot be read, and outside Windows). Takes a few milliseconds and runs
/// COM on the calling thread: call it from a thread of its own.
pub fn read() -> State {
    #[cfg(windows)]
    {
        let (profiles, open, sealed) = win::profiles();
        let rules = if profiles == 0 { vec![] } else { win::rules().iter().filter_map(|r| parse(r)).collect() };
        State { rules, profiles, open, sealed }
    }
    #[cfg(not(windows))]
    State::default()
}

#[cfg(windows)]
mod win {
    use windows_sys::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
    };
    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_LOCAL_MACHINE, KEY_READ, REG_SZ, RegCloseKey, RegEnumValueW, RegOpenKeyExW,
    };
    use windows_sys::core::GUID;

    const RULES: &str = r"SYSTEM\CurrentControlSet\Services\SharedAccess\Parameters\FirewallPolicy\FirewallRules";

    /// every rule's text
    pub fn rules() -> Vec<String> {
        let path: Vec<u16> = RULES.encode_utf16().chain([0]).collect();
        let mut key: HKEY = std::ptr::null_mut();
        if unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, path.as_ptr(), 0, KEY_READ, &mut key) } != 0 {
            return vec![];
        }
        let mut out = vec![];
        let (mut name, mut data) = (vec![0u16; 16_384], vec![0u16; 32_768]);
        for i in 0.. {
            let (mut n, mut len, mut ty) = (name.len() as u32, (data.len() * 2) as u32, 0u32);
            let rc = unsafe {
                RegEnumValueW(
                    key,
                    i,
                    name.as_mut_ptr(),
                    &mut n,
                    std::ptr::null(),
                    &mut ty,
                    data.as_mut_ptr().cast(),
                    &mut len,
                )
            };
            match rc {
                0 if ty == REG_SZ => {
                    let text = String::from_utf16_lossy(&data[..len as usize / 2]);
                    out.push(text.trim_end_matches('\0').to_string());
                }
                // (another type, or longer than any rule: ERROR_MORE_DATA)
                0 | 234 => {}
                _ => break,
            }
        }
        unsafe { RegCloseKey(key) };
        out
    }

    /// The kinds of the networks in use whose firewall is on, and of those the ones that let in what no rule speaks
    /// of, and the ones that let nothing in; from Windows' INetFwPolicy2 (called through its COM
    /// table: windows-sys has no COM wrappers).
    pub fn profiles() -> (u8, u8, u8) {
        type Raw = *mut *const usize;
        unsafe fn slot<F: Copy>(obj: Raw, n: usize) -> F {
            unsafe { std::mem::transmute_copy(&*(*obj).add(n)) }
        }
        const CLSID_POLICY: GUID = GUID::from_u128(0xe2b3c97f_6ae1_41ac_817a_f6f92166d7dd);
        const IID_POLICY: GUID = GUID::from_u128(0x98325047_c671_4174_8d81_defcd3f03186);
        unsafe {
            let init = CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32);
            let mut obj: Raw = std::ptr::null_mut();
            let (mut now, mut on, mut open, mut sealed) = (0i32, 0u8, 0u8, 0u8);
            if CoCreateInstance(
                &CLSID_POLICY,
                std::ptr::null_mut(),
                CLSCTX_INPROC_SERVER,
                &IID_POLICY,
                &mut obj as *mut Raw as _,
            ) >= 0
                && !obj.is_null()
            {
                // (after IUnknown's 3 and IDispatch's 4: CurrentProfileTypes (7); of a profile: FirewallEnabled (8),
                // BlockAllInboundTraffic (12), DefaultInboundAction (23), where 1 is "allow")
                if slot::<unsafe extern "system" fn(Raw, *mut i32) -> i32>(obj, 7)(obj, &mut now) >= 0 {
                    for kind in [super::DOMAIN, super::PRIVATE, super::PUBLIC] {
                        let mut enabled = 0i16;
                        let ask = slot::<unsafe extern "system" fn(Raw, i32, *mut i16) -> i32>(obj, 8);
                        if now & i32::from(kind) != 0 && ask(obj, i32::from(kind), &mut enabled) >= 0 && enabled != 0 {
                            on |= kind;
                            let ask = slot::<unsafe extern "system" fn(Raw, i32, *mut i16) -> i32>(obj, 12);
                            let mut all = 0i16;
                            if ask(obj, i32::from(kind), &mut all) >= 0 && all != 0 {
                                sealed |= kind;
                            }
                            let ask = slot::<unsafe extern "system" fn(Raw, i32, *mut i32) -> i32>(obj, 23);
                            let mut action = 0i32;
                            if ask(obj, i32::from(kind), &mut action) >= 0 && action == 1 {
                                open |= kind;
                            }
                        }
                    }
                }
                slot::<unsafe extern "system" fn(Raw) -> u32>(obj, 2)(obj);
            }
            if init >= 0 {
                CoUninitialize();
            }
            (on, open, sealed)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const APP: &str = r"C:\Users\u\engines\sing-box.exe";

    fn rule(more: &str) -> String {
        format!(
            r"v2.10|Action=Block|Active=TRUE|Dir=In|{more}|App=c:\users\u\engines\sing-box.exe|Name=sing-box.exe|Desc=x|"
        )
    }

    fn state(rules: &[String], profiles: u8) -> State {
        State { rules: rules.iter().filter_map(|r| parse(r)).collect(), profiles, ..State::default() }
    }

    #[test]
    fn a_refused_prompt_blocks_the_program() {
        let app = Path::new(APP);
        let st = state(&[rule("Protocol=17|Profile=Private|Profile=Public")], PUBLIC);
        assert_eq!((st.blocked(app, "udp", 1194), st.blocked(app, "tcp", 1194)), (PUBLIC, 0));
        assert_eq!(st.blocked(Path::new(r"C:\other\sing-box.exe"), "udp", 1194), 0);
        // no protocol, no profile: all of them
        assert_eq!(state(&[rule("X=1")], PRIVATE).blocked(app, "tcp", 1), PRIVATE);
        // for a network this PC is not on, or with the firewall off
        assert_eq!(state(&[rule("Protocol=6|Profile=Public")], PRIVATE).blocked(app, "tcp", 1), 0);
        assert_eq!(state(&[rule("Protocol=6")], 0).blocked(app, "tcp", 1), 0);
        // only some ports
        let st = state(&[rule("Protocol=6|LPort=80|LPort2_10=1000-2000")], PUBLIC);
        assert_eq!([80, 1500, 443].map(|p| st.blocked(app, "tcp", p)), [PUBLIC, PUBLIC, 0]);
    }

    #[test]
    fn other_rules_are_left_out() {
        for text in [
            rule("Protocol=6").replace("TRUE", "FALSE"),
            rule("Protocol=6").replace("Dir=In", "Dir=Out"),
            rule("Protocol=1"),
            rule("Protocol=6|RA4=203.0.113.0/24"),
            "v2.10|Action=Block|Active=TRUE|Dir=In|Protocol=6|LPort=445|Name=smb|".into(),
            String::new(),
        ] {
            assert_eq!(parse(&text), None, "{text}");
        }
        // our own "Block external access" is what the user wants
        let own = rule("Protocol=6").replace("Name=sing-box.exe", &format!("Name={FW_RULE}"));
        assert_eq!(state(&[own, rule("Protocol=6")], PUBLIC).blocked(Path::new(APP), "tcp", 1), 0);
    }

    #[test]
    fn only_cards_open_to_other_devices_are_shut() {
        let card = |id: &str, ib: Value| json!({"id": id, "name": id, "inbound": ib});
        let cards = [
            card("vpn", json!({"type": "openvpn", "host": "0.0.0.0", "port": 1194, "ovpn_network": "udp"})),
            card("vpn-tcp", json!({"type": "openvpn", "host": "0.0.0.0", "port": 1194, "ovpn_network": "tcp"})),
            card("own", json!({"type": "socks5", "host": "127.0.0.1", "port": 1080})),
            card("wg", json!({"type": "wireguard", "host": "127.0.0.1", "port": 51820})),
            card("tun", json!({"type": "tun"})),
            card("hy", json!({"type": "hysteria2", "host": "::", "port": 443})),
        ];
        let st = state(&[rule("Protocol=17|Profile=Public")], PUBLIC | PRIVATE);
        let shut = |hy: Option<&Path>| -> Vec<String> {
            shut_cards(&st, &cards, Some(Path::new(APP)), hy).into_iter().map(|s| s.id).collect()
        };
        assert_eq!(shut(Some(Path::new(r"C:\hysteria.exe"))), ["vpn", "wg"]);
        assert_eq!(shut(Some(Path::new(APP))), ["vpn", "wg", "hy"]);
        assert!(shut_cards(&st, &cards, None, None).is_empty());
        // (which networks, as this PC is on another kind too)
        let part = &shut_cards(&st, &cards, Some(Path::new(APP)), None)[0];
        assert!(part.part && part.text().contains('('), "{}", part.text());
    }

    #[test]
    fn allowing_takes_the_blocking_rules_away() {
        let st = state(&[rule("Protocol=6"), rule("Protocol=17")], PUBLIC);
        let cmds = allow_commands(&st, &[APP.into()]).unwrap();
        let cmds: Vec<&str> = cmds.split(" & ").collect();
        assert_eq!(cmds.len(), 3, "{cmds:?}");
        assert!(cmds[1].contains(&format!("delete rule name=\"sing-box.exe\" dir=in program=\"{APP}\"")), "{cmds:?}");
        assert!(cmds[2].contains("action=allow") && cmds[2].contains(APP), "{cmds:?}");
        assert!(allow_commands(&st, &[r"C:\a&b\x.exe".into()]).is_err());
        // a rule's name is not a way into the elevated command
        let bad = state(&[rule("Protocol=6").replace("Name=sing-box.exe", "Name=a\" & calc & \"")], PUBLIC);
        assert!(!allow_commands(&bad, &[APP.into()]).unwrap().contains("calc"));
    }

    #[test]
    fn a_program_is_let_in_by_a_rule_only() {
        let app = Path::new(APP);
        let allow = |more: &str| rule(more).replace("Block", "Allow");
        let of = |rules: &[String]| state(rules, PRIVATE | PUBLIC).access(app, &["tcp"], 443);
        assert_eq!(state(&[], 0).access(app, &["tcp"], 443), Access::Off);
        assert_eq!(of(&[]), Access::Shut);
        assert_eq!(of(&[allow("Protocol=6")]), Access::Open);
        assert_eq!(of(&[allow("Protocol=6|Profile=Private")]), Access::Part);
        assert_eq!(of(&[allow("Protocol=6|LPort=80")]), Access::Shut);
        assert_eq!(of(&[allow("Protocol=6|RA4=LocalSubnet")]), Access::Shut);
        // a rule that blocks counts for more
        assert_eq!(of(&[allow("Protocol=6"), rule("Protocol=6")]), Access::Shut);
        // for any program, at this port; but not a service's or a store app's
        let any = "v2.10|Action=Allow|Active=TRUE|Dir=In|Protocol=6|LPort=443|Name=https|";
        assert_eq!(of(&[any.into()]), Access::Open);
        assert_eq!(of(&[format!("{any}Svc=w3svc|")]), Access::Shut);
        // every transport has to get through
        let st = state(&[allow("Protocol=6")], PUBLIC);
        assert_eq!(st.access(app, &["tcp", "udp"], 443), Access::Shut);
        let open = State { open: PUBLIC, profiles: PUBLIC, ..State::default() };
        assert_eq!(open.access(app, &["udp"], 1), Access::Open);
        assert_eq!(State { sealed: PUBLIC, ..open }.access(app, &["udp"], 1), Access::Shut);
        let own = rule("Protocol=6").replace("Name=sing-box.exe", &format!("Name={FW_RULE}"));
        assert_eq!(of(&[own, allow("Protocol=6")]), Access::Purpose);
    }

    #[test]
    fn forbidding_takes_only_what_lets_this_program_in() {
        let other = rule("Protocol=6").replace("Block", "Allow").replace("sing-box.exe", "other.exe");
        let st = state(&[rule("Protocol=6").replace("Block", "Allow"), other], PUBLIC);
        let cmds = forbid_commands(&st, &[APP.into()]).unwrap();
        assert_eq!(cmds.matches("delete rule").count(), 2, "{cmds}");
        assert!(cmds.contains(ALLOW_RULE) && !cmds.contains("other.exe") && !cmds.contains("add rule"), "{cmds}");
    }

    /// the real firewall can be read without administrator rights
    #[cfg(windows)]
    #[test]
    fn the_rules_are_there() {
        assert!(win::rules().iter().any(|r| r.starts_with('v') && r.contains("|Action=")));
        read();
    }
}
