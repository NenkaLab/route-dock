#[path = "../../core/src/pake.rs"]
pub mod pake;

/// the browser's secure random source
pub mod random {
    pub fn fill(to: &mut [u8]) {
        getrandom::fill(to).expect("a browser has a secure random source");
    }
}

#[path = "../../core/src/wipe.rs"]
pub mod wipe;

#[path = "../../core/src/i18n.rs"]
pub mod i18n;

#[path = "../../core/src/colors.rs"]
pub mod colors;

#[path = "../../core/src/theme.rs"]
pub mod theme;

#[path = "../../core/src/dnsservices.rs"]
pub mod dnsservices;

#[path = "../../core/src/zones.rs"]
pub mod zones;

/// what `colors` asks of the board: there is none here
pub mod graph {
    use serde_json::{Map, Value};

    pub type Obj = Map<String, Value>;

    pub fn router_targets(_: &Value) -> Vec<(String, Vec<String>)> {
        vec![]
    }

    pub fn find<'a>(_: &'a Obj, _: &str) -> Option<(&'static str, &'a Value)> {
        None
    }

    pub fn valid_color(v: Option<&Value>) -> String {
        v.and_then(Value::as_str)
            .and_then(crate::colors::parse_color)
            .map(crate::colors::store_color)
            .unwrap_or_default()
    }

    pub fn clean_relay_ui(_: &mut Obj) {}
}

pub mod config {
    pub const TEXT_SIZES: [i64; 4] = [100, 115, 130, 150];
}

pub mod log {
    pub const WEB: &str = "web";
    pub const WEB_KEEP: usize = 500;

    /// the PC tells the time itself wherever it matters
    pub fn local_minute(_: i64) -> String {
        String::new()
    }

    pub fn now_text() -> String {
        String::new()
    }

    /// "1.5 KB"
    pub fn fmt_size(mut n: f64) -> String {
        for unit in ["B", "KB", "MB", "GB"] {
            if n < 1024.0 {
                return if unit == "B" { format!("{n:.0} {unit}") } else { format!("{n:.1} {unit}") };
            }
            n /= 1024.0;
        }
        format!("{n:.2} TB")
    }
}

pub mod profiles {
    pub fn clean_name(name: &str) -> Option<String> {
        let n: String = name.trim().chars().filter(|c| !c.is_control()).take(60).collect();
        (!n.is_empty()).then_some(n)
    }
}

pub mod bypass {
    pub fn valid_name(name: &str) -> bool {
        !name.is_empty() && name.chars().count() <= 24
    }
}

pub mod singbox {
    pub mod latest {
        pub const SETTING_LABEL: &str = "";
        pub const SETTING_HELP: &str = "";
    }
}

pub mod update {
    pub const RELEASES_URL: &str = "https://github.com/NenkaLab/route-dock/releases";
}

pub mod cli {
    pub type Row = (&'static str, &'static str);

    pub struct Part {
        pub title: &'static str,
        pub rows: &'static [Row],
    }

    pub struct Program {
        pub file: &'static str,
        pub about: &'static str,
        pub parts: &'static [Part],
        pub examples: &'static [&'static str],
    }

    impl Program {
        pub fn commands(&self, _: &std::path::Path) -> Vec<String> {
            vec![]
        }
    }

    /// no command line in a browser
    pub fn programs() -> Vec<&'static Program> {
        vec![]
    }
}

// (not inside `canvas`: Linux would look for it through a folder src/canvas, which is not there)
#[path = "../../core/src/canvas_view.rs"]
mod canvas_view;

pub mod canvas {
    pub use crate::canvas_view::{Link, Node, View, Way};
}

#[path = "../../core/src/routines.rs"]
pub mod routines;

/// What follows belongs to the PC: the core sends a browser nothing that leads there (app/src/controller/webapp.rs).
pub mod netwatch {
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum LinkKind {
        Wired,
        Wifi,
    }

    #[derive(Clone, Debug)]
    pub struct Link {
        pub kind: LinkKind,
        pub alias: String,
        pub ssid: String,
        pub name: String,
        pub ip: String,
        pub gateway: String,
    }

    #[derive(Clone, Debug, Default)]
    pub struct NetState {
        pub links: Vec<Link>,
    }

    impl NetState {
        pub fn offline(&self) -> bool {
            self.links.is_empty()
        }
    }
}

pub mod reach {
    #[derive(Clone, Debug, PartialEq, Eq, Hash)]
    pub struct Ask {
        pub target: String,
        pub via: String,
    }

    pub fn parse(_: &str) -> Result<(), String> {
        Ok(())
    }
}

pub mod schedule {
    pub fn minute_of(_: &str) -> Option<u32> {
        None
    }
}

pub mod ruletest {
    pub fn in_cidr(_: std::net::IpAddr, _: &str) -> bool {
        false
    }

    pub fn parse_cidr(_: &str) -> Option<()> {
        None
    }
}

pub mod probe {
    pub const TEST_METHODS: [&str; 5] = ["auto", "HEAD", "GET", "OPTIONS", "all"];
}

pub mod speedtest {
    pub const MIN_BYTES: i64 = 1024;
    pub const MAX_BYTES: i64 = 1024 * 1024 * 1024;
    pub const TEST_PINGS: [i64; 4] = [0, 3, 5, 10];
}

#[path = "../../core/src/wizard_look.rs"]
mod wizard_look;

pub mod wizard {
    pub use crate::wizard_look::TYPED;

    /// (the PC reads the link when the card is made, and says there what is wrong with it)
    pub fn look(exit: &serde_json::Value) -> Option<Result<String, String>> {
        crate::wizard_look::look(exit, |_| Ok(String::new()))
    }
}

pub mod setfile {
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Content {
        Settings,
        Profile,
        Snippet,
        Prefab,
    }

    impl Content {
        pub const ALL: [Content; 4] = [Content::Settings, Content::Profile, Content::Snippet, Content::Prefab];

        pub fn ext(self) -> &'static str {
            ""
        }

        pub fn key(self) -> &'static str {
            ""
        }

        pub fn of_key(_: &str) -> Option<Content> {
            None
        }

        pub fn file_name(self, name: &str) -> String {
            name.into()
        }
    }
}

pub mod lock {
    pub const MIN_PASSWORD: usize = 8;
    pub const PAUSE_MAX_SECS: i64 = 30 * 86400;
    pub const SETTINGS_MINUTES: u32 = 5;

    pub fn now() -> i64 {
        0
    }
}

pub mod util {
    pub fn duration_text(_: u64) -> String {
        String::new()
    }

    pub fn random_hex(_: usize) -> String {
        String::new()
    }
}

pub mod manager {
    pub fn is_admin() -> bool {
        false
    }
}

pub mod netinfo {
    pub fn running_programs_with_paths() -> Vec<(String, Vec<String>)> {
        vec![]
    }
}

pub mod progicon {
    use std::path::Path;

    pub fn exe_icon(_: &str, _: u32) -> Option<(u32, u32, Vec<u8>)> {
        None
    }

    pub fn program_of(_: &Path) -> Option<std::path::PathBuf> {
        None
    }
}

pub mod paths {
    pub fn app_dir() -> std::path::PathBuf {
        Default::default()
    }
}

/// why a way that asks for itself did not work
pub struct Refusal;

impl Refusal {
    pub fn code(&self) -> &'static str {
        "key_unavailable"
    }
}

pub mod hello {
    use super::{Refusal, seckey::Zeroizing};

    pub fn name() -> &'static str {
        "Windows Hello"
    }

    pub fn available() -> bool {
        false
    }

    pub fn sign_text() -> Result<Zeroizing<String>, Refusal> {
        Err(Refusal)
    }
}

pub mod seckey {
    pub use zeroize::Zeroizing;

    pub mod fido {
        use super::{super::Refusal, Zeroizing};

        type Text = Result<Zeroizing<String>, Refusal>;

        pub fn available() -> bool {
            false
        }

        pub fn creds_of<'a>(_: impl IntoIterator<Item = &'a str>) -> Vec<Vec<u8>> {
            vec![]
        }

        pub fn add_text(_: isize, _: &[Vec<u8>]) -> Text {
            Err(Refusal)
        }

        pub fn passkey_add_text(_: isize, _: &[Vec<u8>]) -> Text {
            Err(Refusal)
        }

        pub fn unlock_text(_: isize, _: &[Vec<u8>]) -> Text {
            Err(Refusal)
        }

        pub fn passkey_unlock_text(_: isize, _: &[Vec<u8>], _: &[u8]) -> Text {
            Err(Refusal)
        }
    }

    pub mod yubikey {
        use super::{super::Refusal, Zeroizing};

        pub fn available() -> bool {
            false
        }

        pub fn respond_text() -> Result<Zeroizing<String>, Refusal> {
            Err(Refusal)
        }
    }
}

pub mod tang {
    use super::{Refusal, seckey::Zeroizing};

    pub struct Advert {
        pub signers: Vec<String>,
    }

    impl Advert {
        pub fn thumbprint(&self) -> String {
            String::new()
        }
    }

    pub fn clean_url(_: &str) -> Option<String> {
        None
    }

    pub fn advertise(_: &str) -> Result<Advert, Refusal> {
        Err(Refusal)
    }

    pub fn provision(_: &str, _: &str) -> Result<((), Zeroizing<Vec<u8>>), Refusal> {
        Err(Refusal)
    }

    pub fn text(_: &(), _: &[u8]) -> Zeroizing<String> {
        Default::default()
    }
}
