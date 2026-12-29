//! Ports the router sends to this PC (`routedock_core::portmap`): the web app's and those of cards the user wants
//! reached from the internet. They are open while what is behind them is, and are closed when the app quits.

use super::*;
use routedock_core::netwatch::NetState;
use routedock_core::portmap::{self, Port};
use std::net::Ipv4Addr;

/// The web app among what is wanted (the rest are cards, by their ids).
const WEB: &str = "web";
const AGAIN: Duration = Duration::from_secs(60);

type Said = HashMap<String, Result<Ipv4Addr, String>>;

#[derive(Default)]
pub(super) struct Ports {
    /// what the router was last asked for
    asked: Vec<(String, Vec<Port>)>,
    /// how that went: the address on the internet, or why not
    said: Said,
    /// what it did open and has not closed since: tried again until it does
    open: Vec<Port>,
    /// of those, what the log said it cannot close
    told: Vec<Port>,
    working: bool,
    /// when to ask again: it forgets them after a while, or it did not do it
    next: Option<Instant>,
}

impl Controller {
    fn port_wanted(&self, id: &str) -> bool {
        self.glob["port_maps"].as_array().is_some_and(|a| a.iter().any(|x| x == id))
    }

    fn port_want(&mut self, id: &str, on: bool) {
        let mut all: Vec<Value> = self.glob["port_maps"].as_array().cloned().unwrap_or_default();
        all.retain(|x| x != id);
        if on {
            all.push(json!(id));
        }
        self.glob.insert("port_maps".into(), json!(all));
        self.glob_saved();
        self.ports.next = Some(Instant::now());
        self.ports_tick();
        self.send_settings();
        self.send_canvas();
    }

    /// The web app's ports, when other devices may come to it straight.
    fn web_ports(&self) -> Option<Vec<Port>> {
        let s = self.webapp_server().filter(|s| s.open_to_others() && !s.cards_only())?;
        let mut all = vec![("tcp", s.port)];
        all.extend(s.h3_on().then_some(("udp", s.port)));
        Some(all)
    }

    fn card_ports(&self, id: &str) -> Option<Vec<Port>> {
        let ib = &self.proxy(id)?["inbound"];
        let port = ib["port"].as_u64().and_then(|p| u16::try_from(p).ok())?;
        let may = routedock_core::firewall::open_to_others(ib) && portmap::unsafe_card(ib).is_none();
        (may && self.manager.state(id) == State::Running)
            .then(|| routedock_core::checks::transports(ib).into_iter().map(|t| (t, port)).collect())
    }

    pub(super) fn ports_tick(&mut self) {
        let wanted: Vec<String> = self.glob["port_maps"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|x| x.as_str().map(String::from))
            .collect();
        let ports = |id: &String| if id == WEB { self.web_ports() } else { self.card_ports(id) };
        let want: Vec<(String, Vec<Port>)> = wanted.iter().filter_map(|id| Some((id.clone(), ports(id)?))).collect();
        let idle = want.is_empty() && self.ports.open.is_empty();
        let due = !idle && self.ports.next.is_some_and(|t| t <= Instant::now());
        if self.ports.working || want == self.ports.asked && !due {
            return;
        }
        self.ports.asked.clone_from(&want);
        self.ports.working = true;
        let (tx, net, open) = (self.tx.clone(), self.net_last.clone(), self.ports.open.clone());
        std::thread::spawn(move || {
            let (said, open) = ask(net, open, &want);
            let _ = tx.send(Msg::Work(Box::new(move |c: &mut Controller| c.ports_said(said, open))));
        });
    }

    fn ports_said(&mut self, said: Said, open: Vec<Port>) {
        self.ports.working = false;
        let asked = &self.ports.asked;
        let left: Vec<Port> = open.iter().filter(|p| !asked.iter().any(|(_, all)| all.contains(p))).copied().collect();
        let wait = if !left.is_empty() || said.values().any(Result::is_err) { AGAIN } else { portmap::LEASE / 2 };
        self.ports.next = Some(Instant::now() + wait);
        if !left.is_empty() && self.ports.told != left {
            let ports: Vec<String> = left.iter().map(|(_, p)| p.to_string()).collect();
            let msg = tr("Router: port {port} may still be open; trying again").replace("{port}", &ports.join(", "));
            self.app_log(Level::Warn, &msg);
        }
        self.ports.told.clone_from(&left);
        self.ports.open = open;
        let old = std::mem::replace(&mut self.ports.said, said);
        let changed: Vec<_> = self
            .ports
            .said
            .iter()
            .filter(|(id, r)| old.get(*id) != Some(r))
            .map(|(a, b)| (a.clone(), b.clone()))
            .collect();
        for (id, r) in changed {
            let (level, msg) = match &r {
                Ok(ip) => {
                    let ports = self.ports.asked.iter().find(|(i, _)| *i == id).map_or(0, |(_, p)| p[0].1);
                    let at = format!("{ip}:{ports}");
                    (Level::Setting, tr("Router: open to the internet at {address}").replace("{address}", &at))
                }
                Err(e) => (Level::Warn, format!("{}: {e}", tr("Router port"))),
            };
            match self.proxy(&id).cloned() {
                Some(p) => self.card_log(&p, level, &msg),
                None => self.web_note(level, &format!("{}: {msg}", tr("Web app"))),
            }
        }
        let gone = old.iter().filter(|(id, r)| r.is_ok() && !self.ports.said.contains_key(*id));
        let closed: Vec<&String> = gone.map(|(id, _)| id).filter(|_| left.is_empty()).collect();
        for id in closed {
            let name = self.proxy(id).map_or_else(|| tr("Web app"), name_of);
            self.app_log(Level::Setting, &format!("{name}: {}", tr("Router: the port is closed")));
        }
        self.send_settings();
        self.send_canvas();
    }

    /// The network changed: the router is asked anew.
    pub(super) fn ports_again(&mut self) {
        self.ports.next = Some(Instant::now());
    }

    /// The app quits: what it opened closes, if the router answers in time.
    pub(super) fn ports_quit(&mut self) {
        let mut open = std::mem::take(&mut self.ports.open);
        if self.ports.working {
            open.extend(std::mem::take(&mut self.ports.asked).into_iter().flat_map(|(_, p)| p));
        }
        if open.is_empty() {
            return;
        }
        let ((tx, rx), net) = (channel(), self.net_last.clone());
        std::thread::spawn(move || {
            ask(net, open, &[]);
            let _ = tx.send(());
        });
        let _ = rx.recv_timeout(Duration::from_secs(4));
    }

    /// For the settings: the web app's port (null: other devices do not come to it straight).
    pub(super) fn port_json(&self) -> Value {
        if self.web_ports().is_none() {
            return Value::Null;
        }
        let on = self.port_wanted(WEB);
        let said = self.ports.said.get(WEB).filter(|_| on);
        json!({"on": on, "busy": self.ports.working && on, "port": self.web_app_port(),
            "ip": said.and_then(|r| r.as_ref().ok()).map(|ip| ip.to_string()),
            "error": said.and_then(|r| r.as_ref().err())})
    }

    /// A card's block: where it is open to the internet, or why it is not, and its menu's way to change that.
    pub(super) fn port_on_block(&self, id: &str, node: &mut Value) {
        let open = self.proxy(id).is_some_and(|p| routedock_core::firewall::open_to_others(&p["inbound"]));
        let on = self.port_wanted(id);
        if !open && !on {
            return;
        }
        if on && let Some(lines) = node["lines"].as_array_mut() {
            match self.ports.said.get(id) {
                Some(Ok(ip)) => {
                    lines.push(json!([tr("Open to the internet at {ip}").replace("{ip}", &ip.to_string()), 0]))
                }
                Some(Err(e)) => lines.push(json!([format!("{}: {e}", tr("Router port")), 1])),
                None => {}
            }
        }
        if let Some(head) = node["menu"]["head"].as_array_mut() {
            let (action, title) = match on {
                true => ("router.close", tr("Close the port on the router")),
                false => ("router.open", tr("Open the port on the router")),
            };
            head.push(json!({"action": action, "title": title}));
        }
    }

    /// `id`: a card, or none for the web app.
    pub(super) fn port_map(&mut self, n: u64, id: Option<&str>, on: bool) {
        let why = id.filter(|_| on).and_then(|id| portmap::unsafe_card(&self.proxy(id)?["inbound"]));
        match why {
            Some(e) => self.send_to(n, &json!({"ev": "error", "message": e})),
            None => self.port_want(id.unwrap_or(WEB), on),
        }
    }
}

/// Has the router open `want` and close the rest of what is `open`: how that went, and what is open now.
fn ask(net: Option<NetState>, mut open: Vec<Port>, want: &[(String, Vec<Port>)]) -> (Said, Vec<Port>) {
    if want.is_empty() && open.is_empty() {
        return Default::default();
    }
    let find = |own| portmap::find(own, net.and_then(|n| n.gateway_of(own)));
    let router = match portmap::own().ok_or_else(|| tr("This PC is not on a network")).and_then(find) {
        Ok(r) => r,
        Err(e) => return (want.iter().map(|(id, _)| (id.clone(), Err(e.clone()))).collect(), open),
    };
    open.retain(|p| want.iter().any(|(_, all)| all.contains(p)) || router.close(*p).is_err());
    if want.is_empty() {
        return (HashMap::new(), open);
    }
    let at = router.address();
    let mut said = HashMap::new();
    for (id, ports) in want {
        let r = at.clone().and_then(|ip| {
            for p in ports {
                router.open(*p)?;
                if !open.contains(p) {
                    open.push(*p);
                }
            }
            Ok(ip)
        });
        said.insert(id.clone(), r);
    }
    (said, open)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_router_that_refuses_leaves_only_what_it_did_open() {
        let shut = routedock_core::util::free_port().unwrap();
        portmap::set_test_router(&format!("http://127.0.0.1:{shut}/d.xml"));
        let want = [(WEB.to_string(), vec![("tcp", 8892)])];
        let (said, open) = ask(None, vec![], &want);
        assert!(said[WEB].is_err() && open.is_empty());
        assert_eq!(ask(None, vec![("tcp", 8892)], &[]).1, [("tcp", 8892)]);
    }
}
