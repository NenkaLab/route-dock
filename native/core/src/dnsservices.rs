//! The DNS services whose API puts Let's Encrypt's records there (acme/dns.rs). (The browser's window has the list too.)

/// A service whose API puts the DNS records there (acme/dns.rs), and the settings its key is kept in, each sealed.
#[derive(Debug)]
pub struct Service {
    pub code: &'static str,
    pub name: &'static str,
    /// what goes with the secret: (setting, label)
    pub id: Option<(&'static str, &'static str)>,
    pub secret: (&'static str, &'static str),
    /// which key it takes
    pub about: &'static str,
}

/// (kept by `code`; the first is the default)
pub const SERVICES: [Service; 8] = [
    Service {
        code: "cloudflare",
        name: "Cloudflare",
        id: None,
        secret: ("web_ui_acme_cf_token", "API token"),
        about: "A token that may edit the zone's DNS (Zone.DNS: Edit)",
    },
    Service {
        code: "route53",
        name: "Amazon Route 53",
        id: Some(("web_ui_acme_route53_id", "Access key ID")),
        secret: ("web_ui_acme_route53_secret", "Secret access key"),
        about: "A key that may do route53:ListHostedZonesByName, ListResourceRecordSets and ChangeResourceRecordSets",
    },
    Service {
        code: "desec",
        name: "deSEC",
        id: None,
        secret: ("web_ui_acme_desec_token", "API token"),
        about: "A token made in the deSEC account",
    },
    Service {
        code: "digitalocean",
        name: "DigitalOcean",
        id: None,
        secret: ("web_ui_acme_digitalocean_token", "API token"),
        about: "A token that may read and change domains",
    },
    Service {
        code: "duckdns",
        name: "DuckDNS",
        id: None,
        secret: ("web_ui_acme_duckdns_token", "API token"),
        about: "The token shown on duckdns.org once signed in",
    },
    Service {
        code: "gandi",
        name: "Gandi",
        id: None,
        secret: ("web_ui_acme_gandi_token", "API token"),
        about: "A personal access token that may manage the domain's DNS",
    },
    Service {
        code: "hetzner",
        name: "Hetzner",
        id: None,
        secret: ("web_ui_acme_hetzner_token", "API token"),
        about: "A Hetzner Cloud token with read and write access, for the project that has the zone",
    },
    Service {
        code: "porkbun",
        name: "Porkbun",
        id: Some(("web_ui_acme_porkbun_key", "API key")),
        secret: ("web_ui_acme_porkbun_secret", "Secret API key"),
        about: "API access must be on for the domain at Porkbun",
    },
];

pub fn service(code: &str) -> Option<&'static Service> {
    SERVICES.iter().find(|s| s.code == code)
}

impl Service {
    /// (setting, label) of all it takes
    pub fn keys(&self) -> impl Iterator<Item = (&'static str, &'static str)> {
        self.id.into_iter().chain([self.secret])
    }
}
