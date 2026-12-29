//! Whether Windows Firewall lets other devices in (`routedock_core::firewall`): looked at while something is open to
//! them, said on the card, in the log and in the settings, and changed when the user wants it.

use super::*;
use routedock_core::firewall::{self, Access, Shut};

/// how often the rules are read: Windows adds one when its prompt is answered, which it does not tell
const LOOK_EVERY: Duration = Duration::from_secs(5);

/// The app's own servers among what is open to other devices (the rest are cards, by their ids).
const WEB: &str = "web";
const SUB: &str = "sub";

fn is_app(id: &str) -> bool {
    matches!(id, WEB | SUB)
}

#[derive(Clone, Default, PartialEq)]
struct Found {
    /// what a rule shuts other devices out of
    shut: Vec<Shut>,
    /// all that is open to other devices, its program, and whether they get to it
    access: Vec<(String, PathBuf, Access)>,
}

#[derive(Default)]
pub(super) struct Firewall {
    found: Found,
    looking: bool,
    /// the rules are being changed (the UAC prompt is up)
    changing: bool,
    next: Option<Instant>,
}

impl Controller {
    pub(super) fn firewall_tick(&mut self) {
        let now = Instant::now();
        if !cfg!(windows) || self.fw.looking || self.fw.next.is_some_and(|t| now < t) {
            return;
        }
        self.fw.next = Some(now + LOOK_EVERY);
        self.fw.looking = true;
        let (cards, glob, tx) = (self.proxies.clone(), self.glob.clone(), self.tx.clone());
        std::thread::spawn(move || {
            let found = look(&cards, &glob);
            let _ = tx.send(Msg::Work(Box::new(move |c: &mut Controller| {
                c.fw.looking = false;
                c.firewall_found(found);
            })));
        });
    }

    fn firewall_found(&mut self, found: Found) {
        if found == self.fw.found {
            return;
        }
        let old = std::mem::replace(&mut self.fw.found, found).shut;
        for s in self.fw.found.shut.clone().iter().filter(|s| !old.iter().any(|o| o.id == s.id)) {
            let msg = tr("{text}. Allow them in Settings > System and startup").replace("{text}", &s.text());
            match self.proxy(&s.id).cloned() {
                Some(p) => self.card_log(&p, Level::Warn, &msg),
                None if s.id.is_empty() => {
                    self.app_log(Level::Warn, &format!("{}: {msg}", tr("Web app and subscription")))
                }
                // (deleted meanwhile)
                None => {}
            }
        }
        self.send_canvas();
        self.send_settings();
    }

    /// A card's block: the line that says a rule shuts it, and what its menu does about the firewall.
    pub(super) fn firewall_on_block(&self, id: &str, node: &mut Value) {
        if let Some(s) = self.fw.found.shut.iter().find(|s| s.id == id && !id.is_empty())
            && let Some(lines) = node["lines"].as_array_mut()
        {
            lines.push(json!([s.text(), 1]));
        }
        let Some((_, _, access)) = self.fw.found.access.iter().find(|(i, ..)| i == id) else { return };
        let (action, title) = match access {
            Access::Shut | Access::Part => ("firewall.allow", tr("Allow in Windows Firewall")),
            Access::Open => ("firewall.forbid", tr("Stop allowing in Windows Firewall (every card)")),
            Access::Off | Access::Purpose => return,
        };
        if let Some(head) = node["menu"]["head"].as_array_mut() {
            head.push(json!({"action": action, "title": title}));
        }
    }

    /// For the settings: the state of each of the app's servers, and of the cards together with the names of those
    /// other devices do not get to. What is not open to them is left out.
    pub(super) fn firewall_json(&self) -> Value {
        let all = &self.fw.found.access;
        let worst = |app: bool| all.iter().filter(|(id, ..)| is_app(id) == app).map(|(.., a)| *a).max();
        let of = |id: &str| all.iter().find(|(i, ..)| i == id).map(|(.., a)| a.code());
        let shut = all.iter().filter(|(id, _, a)| !is_app(id) && matches!(a, Access::Shut | Access::Part));
        let names: Vec<String> = shut.filter_map(|(id, ..)| self.proxy(id).map(name_of)).collect();
        json!({"web": of(WEB), "sub": of(SUB), "app": worst(true).map(Access::code),
            "cards": worst(false).map(Access::code), "names": names.join(", "), "busy": self.fw.changing})
    }

    /// Lets the programs in, or no longer: of "app", of all "cards", or of one card. In the background: Windows asks
    /// for administrator rights.
    pub(super) fn firewall_allow(&mut self, of: &str, on: bool) {
        let mut programs: Vec<PathBuf> = vec![];
        for (id, program, access) in &self.fw.found.access {
            let meant = match of {
                "app" => is_app(id),
                "cards" => !is_app(id),
                card => id == card,
            };
            let wanted = match access {
                Access::Shut => on,
                Access::Open => !on,
                Access::Part => true,
                Access::Off | Access::Purpose => false,
            };
            if meant && wanted && !programs.contains(program) {
                programs.push(program.clone());
            }
        }
        if programs.is_empty() || std::mem::replace(&mut self.fw.changing, true) {
            return;
        }
        self.send_settings();
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let r = if on { firewall::allow(&programs) } else { firewall::forbid(&programs) };
            let _ = tx.send(Msg::Work(Box::new(move |c: &mut Controller| {
                c.fw.changing = false;
                c.fw.next = None;
                match r {
                    Ok(msg) => {
                        c.app_log(Level::Setting, &tr("Firewall: {msg}").replace("{msg}", &msg));
                        c.broadcast(&json!({"ev": "info", "message": msg}));
                    }
                    Err(e) => {
                        let msg = format!("{}: {e}", tr("Firewall change failed"));
                        c.broadcast(&json!({"ev": "error", "message": msg}));
                    }
                }
                c.send_settings();
            })));
        });
    }
}

fn look(cards: &[Value], glob: &Map<String, Value>) -> Found {
    use routedock_core::singbox;
    let sub =
        glob["sub_serve"] == json!(true) && !singbox::is_loopback_host(glob["sub_serve_host"].as_str().unwrap_or(""));
    // (the app's own servers: they answer from this program)
    let mut servers: Vec<(&str, u16)> = vec![];
    if let Some(port) = glob["sub_serve_port"].as_u64().filter(|_| sub).and_then(|p| u16::try_from(p).ok()) {
        servers.push((SUB, port));
    }
    // (what comes through a card starts on this PC: no firewall is in its way)
    let direct = glob["web_app_remote"] == json!(true) && glob["web_app_cards_only"] != json!(true);
    if glob["web_app"] != "off" && direct && glob["web_ui_tls"] != "off" {
        servers.push((WEB, super::webapp::port_in(glob)));
    }
    if servers.is_empty() && !cards.iter().any(|p| firewall::open_to_others(&p["inbound"])) {
        return Found::default();
    }
    let st = firewall::read();
    let (sing_box, hysteria) = (singbox::find_binary(glob), singbox::find_hysteria(glob));
    let mut shut = firewall::shut_cards(&st, cards, sing_box.as_deref(), hysteria.as_deref());
    let mut access = firewall::cards_access(&st, cards, sing_box.as_deref(), hysteria.as_deref());
    if let Ok(exe) = std::env::current_exe() {
        shut.extend(servers.iter().find_map(|(_, port)| firewall::shut_server(&st, &exe, *port)));
        access.extend(servers.iter().map(|(id, port)| (id.to_string(), exe.clone(), st.access(&exe, &["tcp"], *port))));
    }
    Found { shut, access }
}
