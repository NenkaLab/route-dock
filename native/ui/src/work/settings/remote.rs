//! Settings > Remote access: the web app (its address, HTTPS, accounts, devices) and the subscription other devices
//! read, as rows. What the core keeps of a token is only that there is one.

use routedock_core::{dnsservices::SERVICES, i18n::tr, log::local_minute};
use serde_json::{Value, json};

use super::{Do, Kind, Row, Section, Settings};

/// "web_ui_tls": where the certificate comes from
const SELF_SIGNED: u64 = 1;
const FILES: u64 = 2;
const LETS_ENCRYPT: u64 = 3;

/// "web_ui_acme_challenge"
const DNS_API: u64 = 1;
const BY_HAND: u64 = 2;

/// An address with a secret in it, and what makes a new one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Address {
    WebApp,
    Subscription,
}

impl Address {
    /// What is asked before a new one is made, and what is sent on "yes".
    pub fn renew(self) -> (String, Value) {
        match self {
            Address::WebApp => (
                tr("Make a new web app address? The old one stops working at once and every browser signs in again."),
                json!({"cmd": "web_app_rotate"}),
            ),
            Address::Subscription => (
                tr(
                    "Make a new subscription address? The old one stops working at once; other devices need the new one.",
                ),
                json!({"cmd": "sub_serve_rotate"}),
            ),
        }
    }

    pub fn title(self) -> String {
        match self {
            Address::WebApp => tr("Web app"),
            Address::Subscription => tr("Subscription for other devices"),
        }
    }
}

pub(super) fn row(key: &'static str, label: &str, desc: &str, kind: Kind) -> Row {
    let desc = if desc.is_empty() { String::new() } else { tr(desc) };
    Row { key, label: tr(label), desc, kind, enabled: true, waiting: false }
}

/// What a firewall state (`routedock_core::firewall::Access`) means for other devices.
fn access_text(state: &str) -> String {
    match state {
        "open" => tr("Other devices can connect"),
        "part" => tr("Other devices are blocked on some networks"),
        "shut" => tr("Other devices are blocked"),
        "purpose" => tr("Other devices are blocked, as \"Block external access\" is on"),
        _ => tr("The firewall is off, so it blocks nothing"),
    }
}

const PORT: Kind = Kind::Number { min: 1, max: 65535 };

impl Settings {
    /// the certificate file to read: the one chosen, or ("") the one in use
    pub fn cert_to_read(&self) -> &str {
        let files = self.value("web_ui_tls") == &json!(FILES);
        self.value("web_ui_cert_file").as_str().filter(|_| files).unwrap_or("")
    }

    /// Whether Windows Firewall lets other devices in to `at` ("web", "sub", "app", "cards"), with a button that
    /// changes it for all of `of` ("app", "cards"). None: nothing there is open to them.
    pub(super) fn firewall_row(&self, key: &'static str, label: &str, at: &str, of: &'static str) -> Option<Row> {
        let told = &self.core["firewall_access"];
        let state = told[at].as_str()?;
        let mut r = row(key, label, "", Kind::Do(Do::Firewall { of, on: state != "open" }));
        r.waiting = told["busy"] == json!(true);
        r.enabled = !r.waiting && !matches!(state, "off" | "purpose");
        r.desc = access_text(state);
        let names = told["names"].as_str().filter(|n| at == "cards" && !n.is_empty());
        if let Some(names) = names {
            r.desc += &format!(": {names}");
        }
        if r.enabled {
            // (a rule is for a program, not for one of its ports)
            let all = if of == "app" {
                "The button applies to the web app and the subscription together"
            } else {
                "The button applies to every card"
            };
            r.desc += &format!("\n{}", tr(all));
        }
        Some(r)
    }

    /// The web app's port on the router. None: other devices do not come to it straight.
    fn router_row(&self) -> Option<Row> {
        let told = self.core["values"]["web_app_router"].as_object()?;
        let on = told["on"] == json!(true);
        let port = told["port"].as_u64().and_then(|p| u16::try_from(p).ok())?;
        let mut r = row("web_app_router", "Router port", "", Kind::Do(Do::RouterPort { port, on: !on }));
        r.waiting = told.get("busy") == Some(&json!(true));
        let text = |k: &str| told.get(k).and_then(Value::as_str);
        r.desc = match (on, text("error"), text("ip")) {
            (false, ..) => tr("Opens the port over UPnP, so that the web app is reached from the internet"),
            (_, Some(e), _) => e.to_string(),
            (_, _, Some(_)) => tr("Open to the internet. It closes when RouteDock quits"),
            _ => tr("Asking the router…"),
        };
        Some(r)
    }

    /// The browsers signed in.
    pub fn browsers(&self) -> &[Value] {
        self.core["values"]["web_app_browsers"].as_array().map_or(&[], Vec::as_slice)
    }

    /// Those that become registered devices if the user wants: not one let in for a while.
    pub fn browsers_to_keep(&self) -> usize {
        self.browsers().iter().filter(|b| b["temp"] != json!(true)).count()
    }

    /// The web app: on and off at once, its port with the other settings.
    fn web_app(&self) -> Vec<Row> {
        let told = |k: &str| self.core["values"][k].as_str().unwrap_or("").to_string();
        let on = told("web_app") == "on";
        let mut switch =
            row("web_app", "Web app", "RouteDock's window in a browser. You sign in with a web account", Kind::Now(on));
        switch.enabled = on || self.core["values"]["web_app_can"] == json!(true);
        let note = told("web_app_note");
        if !note.is_empty() {
            switch.desc += &format!("\n{note}");
        }
        let mut out = vec![switch];
        if told("web_app") == "stopped" {
            out.push(row(
                "web_app_off",
                "The web app is stopped",
                "Its page only says so. Turn it off to take the page away too",
                Kind::Do(Do::WebAppOff),
            ));
        }
        let mut remote = row("web_app_remote", "Other devices", "Phones and other PCs, over HTTPS only", Kind::Switch);
        let shut = told("web_app_shut");
        if on && !shut.is_empty() && self.value("web_app_remote") == &json!(true) {
            remote.desc += &format!("\n{shut}");
        }
        out.push(remote);
        if self.value("web_app_remote") == &json!(true) {
            out.push(row(
                "web_app_cards_only",
                "Only devices connected to a card",
                "A device must first connect to a proxy or VPN card that is running here, then open the address below. Any other is refused",
                Kind::Switch,
            ));
        }
        out.extend(self.firewall_row("web_app_firewall", "Windows Firewall", "web", "app"));
        out.extend(self.router_row());
        // (the one for other devices first: with both there, this PC's was taken for the only one)
        let near = match self.core["values"]["web_app_remote"] == json!(true) {
            true => "Web app address on this PC",
            false => "Web app address",
        };
        let all = [
            ("web_app_url_out", "Web app address from the internet"),
            ("web_app_url_far", "Web app address for other devices"),
            ("web_app_url", near),
        ];
        for (key, label) in all {
            let url = told(key);
            if !url.is_empty() {
                out.push(Row { desc: url, ..row(key, label, "", Kind::Address(Address::WebApp)) });
            }
        }
        out.push(row("web_app_port_own", "Change the port", "Off: 8892", Kind::Switch));
        if self.value("web_app_port_own") == &json!(true) {
            out.push(row("web_app_port", "Web app port", "", PORT));
        }
        let browsers = self.browsers();
        for b in browsers {
            let text = |k: &str| b[k].as_str().unwrap_or("").to_string();
            let name = Some(text("name")).filter(|n| !n.is_empty()).unwrap_or_else(|| tr("Browser"));
            let from = if b["here"] == json!(true) { tr("This PC") } else { text("from") };
            out.push(Row {
                label: name,
                desc: [text("user"), from, local_minute(b["since"].as_i64().unwrap_or(0))].join(" · "),
                ..row("web_app_browser", "", "", Kind::Browser(text("id")))
            });
        }
        if browsers.len() > 1 {
            out.push(row("web_app_sign_out", "Sign out every browser", "", Kind::Do(Do::WebAppSignOut)));
        }
        out
    }

    pub(super) fn remote(&self) -> Vec<Section> {
        // (nothing to choose from before the core told it)
        if !self.core["values"]["sub_serve"].is_boolean() {
            return Vec::new();
        }
        let on = |k: &str| self.value(k) == &json!(true);
        let told = |k: &str| self.core["values"][k].as_str().unwrap_or("").to_string();
        let section = |title: &str, rows| Section { title: tr(title), rows };
        let address = |key, label: &str, which| {
            let url = told(key);
            (!url.is_empty()).then(|| Row { desc: url, ..row(key, label, "", Kind::Address(which)) })
        };

        let mut out = Vec::new();
        out.push(section("Web app", self.web_app()));
        out.push(section("Web accounts", self.account_rows()));
        out.push(section("Registered devices", self.device_rows()));
        if on("web_app_remote") {
            out.push(section("HTTPS", self.https()));
        }
        let mut sub = vec![row(
            "sub_serve",
            "Subscription for other devices",
            "Phones and other PCs on the network add one address as a subscription and get the running server cards they can reach (share links, or a Clash file with /clash at the end)",
            Kind::Switch,
        )];
        if on("sub_serve") {
            sub.extend(address(
                "sub_serve_url",
                "Subscription address (keep it private: it gives the passwords)",
                Address::Subscription,
            ));
            sub.push(row("sub_serve_port", "Port", "", PORT));
            sub.extend(self.firewall_row("sub_serve_firewall", "Windows Firewall", "sub", "app"));
        }
        out.push(section("Subscription for other devices", sub));
        out
    }

    fn https(&self) -> Vec<Row> {
        let on = |k: &str| self.value(k) == &json!(true);
        let told = |k: &str| self.core["values"][k].as_str().unwrap_or("").to_string();
        let mut rows = vec![row(
            "web_ui_tls",
            "HTTPS",
            "Encrypts the web app. Self-signed works at once but browsers warn until you trust it; Let's Encrypt needs a domain that points at this PC. HTTP/3 is used with a certificate browsers trust",
            Kind::Choice(["Off", "Self-signed", "Certificate files", "Let's Encrypt"].map(tr).to_vec()),
        )];
        let tls = self.value("web_ui_tls").as_u64().unwrap_or(0);
        match tls {
            SELF_SIGNED => rows.extend([
                row(
                    "web_ui_cert_names",
                    "Names in the certificate",
                    "The addresses and names you open the web app with, separated by commas (empty: localhost, this PC's address and its name)",
                    Kind::Text,
                ),
                row("web_ui_cert_days", "Valid for (days)", "", Kind::Number { min: 1, max: 3650 }),
            ]),
            FILES => rows.extend([
                row("web_ui_cert_file", "Certificate file (PEM, with its chain)", "", Kind::File),
                row("web_ui_key_file", "Private key file (PEM)", "", Kind::File),
            ]),
            LETS_ENCRYPT => {
                rows.extend([
                    row(
                        "web_ui_acme_domain",
                        "Domain",
                        "The name that points at this PC (several: separated by commas; *.example.com needs the DNS check)",
                        Kind::Text,
                    ),
                    row("web_ui_acme_email", "E-mail for expiry notices (optional)", "", Kind::Text),
                    row(
                        "web_ui_acme_challenge",
                        "How Let's Encrypt checks the domain",
                        "HTTP: Let's Encrypt connects to port 80 of this PC (forward port 80 on the router). DNS: a TXT record in the domain's zone, no port to open. By hand, you add new ones for every renewal",
                        Kind::Choice(["HTTP (port 80)", "DNS (API)", "DNS (by hand)"].map(tr).to_vec()),
                    ),
                ]);
                if self.value("web_ui_acme_challenge") == &json!(DNS_API) {
                    let names = SERVICES.iter().map(|s| s.name.to_string()).collect();
                    rows.push(row(
                        "web_ui_acme_dns",
                        "DNS service",
                        "The service that has the domain's DNS",
                        Kind::Choice(names),
                    ));
                    let at = self.value("web_ui_acme_dns").as_u64().unwrap_or(0) as usize;
                    let service = SERVICES.get(at).unwrap_or(&SERVICES[0]);
                    let kept = &self.core["values"]["web_ui_acme_kept"];
                    for (key, label) in service.keys() {
                        let mut key = row(key, label, "", Kind::Secret);
                        // (said once, under the last)
                        if key.key == service.secret.0 {
                            key.desc = format!(
                                "{} · {}",
                                tr(service.about),
                                tr("It is kept encrypted for this user account")
                            );
                        }
                        if kept.as_array().is_some_and(|k| k.contains(&json!(key.key))) {
                            let saved = tr("Saved (type to replace)");
                            key.desc = if key.desc.is_empty() { saved } else { format!("{saved} · {}", key.desc) };
                        }
                        rows.push(key);
                    }
                }
                let mut get = row("web_ui_acme_get", "Get certificate now", "", Kind::Do(Do::GetCert));
                // (it asks for what the core has, not for what is typed here)
                get.enabled = !self.changed() && on("web_ui_acme_tos");
                get.desc = if self.changed() { tr("Apply the settings first") } else { told("web_ui_acme_status") };
                let by_hand = self.value("web_ui_acme_challenge") == &json!(BY_HAND);
                let records = self.core["values"]["web_ui_acme_records"].as_array().map_or(&[][..], Vec::as_slice);
                if !records.is_empty() {
                    // (for the certificate already asked for, whatever is typed here since)
                    get = row("web_ui_acme_get", "Add the DNS records", "", Kind::Do(Do::CheckCert));
                    get.desc = told("web_ui_acme_status");
                }
                rows.extend([
                    row(
                        "web_ui_acme_tos",
                        "I agree to Let's Encrypt's terms",
                        "The Let's Encrypt Subscriber Agreement: letsencrypt.org/repository",
                        Kind::Switch,
                    ),
                    get,
                ]);
                for (i, r) in records.iter().enumerate() {
                    let text = |k: &str| r[k].as_str().unwrap_or("").to_string();
                    if i == 0 || records[i - 1]["name"] != r["name"] {
                        rows.push(Row { desc: text("name"), ..row("web_ui_acme_txt_name", "TXT name", "", Kind::Copy(i)) });
                    }
                    rows.push(Row { desc: text("value"), ..row("web_ui_acme_txt_value", "TXT value", "", Kind::Copy(i)) });
                }
                if !records.is_empty() {
                    rows.push(row("web_ui_acme_cancel", "Stop getting the certificate", "", Kind::Do(Do::CancelCert)));
                }
                rows.extend([
                    row(
                        "web_ui_acme_staging",
                        "Test service",
                        "Let's Encrypt's staging service: for trying the setup; browsers do not trust its certificates",
                        Kind::Switch,
                    ),
                ]);
                if by_hand {
                    rows.push(row(
                        "web_ui_acme_renew_days",
                        "Renewal reminder (days)",
                        "Reminds you once a day when the certificate runs out within this many days",
                        Kind::Number { min: 1, max: 60 },
                    ));
                } else {
                    rows.push(row("web_ui_acme_auto_renew", "Renew automatically", "", Kind::Switch));
                }
                if !by_hand && on("web_ui_acme_auto_renew") {
                    let mut days = row(
                        "web_ui_acme_renew_days",
                        "Days",
                        "Renews when the certificate runs out within this many days",
                        Kind::Number { min: 1, max: 60 },
                    );
                    // ("Days" says too little by itself)
                    days.label = format!("{} ({})", tr("Renew automatically"), days.label);
                    rows.push(days);
                }
            }
            _ => {}
        }
        if tls != 0 {
            let mut cert = row("web_ui_cert", "Certificate in use", "", Kind::Do(Do::ReadCert));
            cert.desc = Some(self.cert_read.clone()).filter(|t| !t.is_empty()).unwrap_or_else(|| told("web_ui_cert"));
            rows.push(cert);
        }
        rows
    }

    /// "web_cert" (what "Read certificate" found), "web_acme" (what Let's Encrypt is doing).
    pub fn remote_event(&mut self, v: &Value) {
        match v["ev"].as_str().unwrap_or("") {
            "web_cert" => self.cert_read = v["text"].as_str().unwrap_or("").into(),
            "web_acme" if self.loaded() => self.core["values"]["web_ui_acme_status"] = v["text"].clone(),
            _ => {}
        }
    }

    /// Whether `key` is typed in only, and never sent back by the core.
    pub fn is_secret(key: &str) -> bool {
        SERVICES.iter().flat_map(|s| s.keys()).any(|(k, _)| k == key)
    }

    /// The save was sent: once the core has it, what was typed as a secret goes.
    pub fn saving(&mut self, yes: bool) {
        self.saving = yes;
    }
}

#[cfg(test)]
mod tests {
    use super::{super::Tab, *};

    fn core() -> Value {
        json!({"values": {"web_app_remote": true, "web_ui_tls": 0, "web_ui_acme_tos": true, "web_ui_acme_challenge": 0,
            "sub_serve": false}})
    }

    fn from_core() -> Settings {
        let mut s = Settings::default();
        s.read(&core());
        s
    }

    fn has(s: &Settings, key: &str) -> bool {
        s.row(Tab::Remote, key).is_some()
    }

    #[test]
    fn what_is_off_has_no_rows_under_it() {
        let mut s = from_core();
        assert!(has(&s, "web_ui_tls") && has(&s, "web_app_cards_only"));
        assert!(!has(&s, "web_ui_cert") && !has(&s, "sub_serve_port"));
        s.set("web_app_remote", json!(false));
        assert!(!has(&s, "web_ui_tls") && !has(&s, "web_app_cards_only") && has(&s, "sub_serve"));
        assert!(Settings::default().sections(Tab::Remote).is_empty());
    }

    #[test]
    fn the_web_app_says_why_others_are_not_let_in() {
        let mut s = from_core();
        assert!(!has(&s, "web_app_url_far"));
        let mut told = core();
        for (k, v) in [("web_app", "on"), ("web_app_shut", "no certificate"), ("web_app_url_far", "https://a/")] {
            told["values"][k] = json!(v);
        }
        s.read(&told);
        s.revert();
        assert!(s.row(Tab::Remote, "web_app_remote").unwrap().desc.contains("no certificate"));
        assert_eq!(s.row(Tab::Remote, "web_app_url_far").unwrap().desc, "https://a/");
        assert!(has(&s, "web_app_cards_only"));
        // this PC's own address comes after it, and says that it is
        told["values"]["web_app_url"] = json!("http://127.0.0.1/");
        told["firewall_access"] = json!({"web": "shut"});
        told["values"]["web_app_router"] = json!({"on": true, "busy": false, "port": 8892, "error": "no router"});
        s.read(&told);
        let rows = s.web_app();
        let at = |k: &str| rows.iter().position(|r| r.key == k).unwrap();
        assert!(at("web_app_url_far") < at("web_app_url"));
        assert_ne!(rows[at("web_app_url")].label, tr("Web app address"));
        assert_eq!(rows[at("web_app_firewall")].kind, Kind::Do(Do::Firewall { of: "app", on: true }));
        let router = &rows[at("web_app_router")];
        assert_eq!(
            (router.desc.as_str(), &router.kind),
            ("no router", &Kind::Do(Do::RouterPort { port: 8892, on: false }))
        );
        s.set("web_app_remote", json!(false));
        assert!(!has(&s, "web_app_cards_only"));
    }

    #[test]
    fn every_browser_signed_in_has_a_row() {
        let mut told = core();
        let b = |id: &str, name: &str, here: bool| json!({"id": id, "user": "mina", "name": name, "from": "10.0.0.7", "here": here, "since": 1_700_000_000});
        told["values"]["web_app_browsers"] = json!([b("a", "Chrome · Android", false)]);
        let mut s = from_core();
        s.read(&told);
        let row = s.row(Tab::Remote, "web_app_browser").unwrap();
        assert!(row.label == "Chrome · Android" && row.desc.starts_with("mina · 10.0.0.7 · "), "{}", row.desc);
        assert!(row.kind == Kind::Browser("a".into()) && !has(&s, "web_app_sign_out"));
        told["values"]["web_app_browsers"].as_array_mut().unwrap().push(b("b", "", true));
        s.read(&told);
        let rows: Vec<_> = s.sections(Tab::Remote).into_iter().flat_map(|x| x.rows).collect();
        let last = rows.iter().rfind(|r| r.key == "web_app_browser").unwrap();
        // (another test may change the language meanwhile)
        assert!(!last.label.is_empty() && !last.desc.contains("10.0.0.7"));
        assert!(has(&s, "web_app_sign_out"));
    }

    #[test]
    fn a_token_is_kept_until_the_core_has_it() {
        let mut told = core();
        (told["values"]["web_ui_tls"], told["values"]["web_ui_acme_challenge"]) = (json!(LETS_ENCRYPT), json!(1));
        let mut s = from_core();
        s.read(&told);
        let r = s.row(Tab::Remote, "web_ui_acme_cf_token").unwrap();
        assert!(s.typed(&r, "") && !s.changed());
        assert!(s.typed(&r, "a token") && s.changed());
        // (news that is not of this save, then a save that was refused)
        s.read(&told);
        assert!(s.changed());
        s.saving(true);
        s.saving(false);
        s.read(&told);
        assert_eq!(s.save()["values"]["web_ui_acme_cf_token"], "a token");
        s.saving(true);
        s.read(&told);
        assert!(!s.changed() && s.save()["values"]["web_ui_acme_cf_token"].is_null());
        assert_eq!(s.text("web_ui_acme_cf_token").as_deref(), Some(""), "its box is emptied");
    }

    #[test]
    fn each_dns_service_has_its_own_key() {
        let mut told = core();
        (told["values"]["web_ui_tls"], told["values"]["web_ui_acme_challenge"]) = (json!(LETS_ENCRYPT), json!(DNS_API));
        told["values"]["web_ui_acme_kept"] = json!(["web_ui_acme_cf_token"]);
        let mut s = from_core();
        s.read(&told);
        let saved = tr("Saved (type to replace)");
        for (i, service) in SERVICES.iter().enumerate() {
            s.set("web_ui_acme_dns", json!(i));
            let rows = s.https();
            let secrets: Vec<_> = rows.iter().filter(|r| r.kind == Kind::Secret).collect();
            assert!(secrets.iter().map(|r| r.key).eq(service.keys().map(|(k, _)| k)), "{}", service.name);
            assert!(secrets.iter().all(|r| Settings::is_secret(r.key)));
            assert_eq!(secrets.iter().any(|r| r.desc.starts_with(&saved)), i == 0, "{}", service.name);
        }
    }

    #[test]
    fn a_certificate_is_asked_for_with_what_is_saved() {
        let mut s = from_core();
        s.set("web_ui_tls", json!(LETS_ENCRYPT));
        assert!(!s.row(Tab::Remote, "web_ui_acme_get").unwrap().enabled);
        s.core["values"]["web_ui_tls"] = json!(LETS_ENCRYPT);
        s.revert();
        s.remote_event(&json!({"ev": "web_acme", "text": "starting"}));
        let get = s.row(Tab::Remote, "web_ui_acme_get").unwrap();
        assert!(get.enabled && get.desc == "starting");
        assert!(!has(&s, "web_ui_acme_cf_token"));
        s.set("web_ui_acme_challenge", json!(1));
        assert!(has(&s, "web_ui_acme_cf_token"));
    }

    #[test]
    fn records_to_add_by_hand_are_shown_until_they_are_found() {
        let mut told = core();
        (told["values"]["web_ui_tls"], told["values"]["web_ui_acme_challenge"]) = (json!(LETS_ENCRYPT), json!(BY_HAND));
        let mut s = from_core();
        s.read(&told);
        let kind = |s: &Settings| s.row(Tab::Remote, "web_ui_acme_get").unwrap().kind;
        assert!(!has(&s, "web_ui_acme_cf_token") && !has(&s, "web_ui_acme_auto_renew"));
        assert!(has(&s, "web_ui_acme_renew_days") && !has(&s, "web_ui_acme_txt_name"));
        assert_eq!(kind(&s), Kind::Do(Do::GetCert));
        let name = "_acme-challenge.a.example";
        told["values"]["web_ui_acme_records"] = json!([{"name": name, "value": "v1"}, {"name": name, "value": "v2"}]);
        s.read(&told);
        assert_eq!(kind(&s), Kind::Do(Do::CheckCert));
        assert!(has(&s, "web_ui_acme_cancel"));
        let rows = s.https();
        let of = |k: &str| rows.iter().filter(|r| r.key == k).map(|r| r.desc.as_str()).collect::<Vec<_>>();
        assert_eq!((of("web_ui_acme_txt_name"), of("web_ui_acme_txt_value")), (vec![name], vec!["v1", "v2"]));
    }

    #[test]
    fn only_a_chosen_file_is_read() {
        let mut s = from_core();
        s.set("web_ui_cert_file", json!("C:/a.pem"));
        assert_eq!(s.cert_to_read(), "");
        s.set("web_ui_tls", json!(FILES));
        assert_eq!(s.cert_to_read(), "C:/a.pem");
        s.remote_event(&json!({"ev": "web_cert", "text": "a.com"}));
        assert_eq!(s.row(Tab::Remote, "web_ui_cert").unwrap().desc, "a.com");
        // (the settings came again: it may be another one)
        s.read(&core());
        assert!(s.cert_read.is_empty());
    }
}
