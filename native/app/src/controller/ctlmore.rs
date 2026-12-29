//! `routedock-ctl`'s words for tests, routines, profiles and a card's own settings.

use super::*;

fn on_off(w: &str) -> Option<bool> {
    match w {
        "on" => Some(true),
        "off" => Some(false),
        _ => None,
    }
}

impl Controller {
    /// None: not one of them
    pub(super) fn ctl_more(&mut self, a: &[&str]) -> Option<(bool, String)> {
        let card_id = |c: &Controller, x: &str| {
            c.proxies
                .iter()
                .find(|p| p["id"].as_str() == Some(x) || p["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(x)))
                .map(|p| (p["id"].as_str().unwrap_or("").to_string(), p["name"].as_str().unwrap_or("").to_string()))
        };
        let exit_id = |c: &Controller, x: &str| {
            routedock_core::probe::latency_targets(&c.graph)
                .into_iter()
                .find(|id| id == x || c.graph_node_name(id).eq_ignore_ascii_case(x))
        };
        let not_running = |name: &str| (false, tr("'{name}' is not running").replace("{name}", name));
        Some(match a {
            ["test", x] => {
                let Some((id, name)) = card_id(self, x) else {
                    return Some((false, tr("No card '{name}'").replace("{name}", x)));
                };
                if self.manager.state(&id) != State::Running {
                    return Some(not_running(&name));
                }
                if self.conn_running {
                    return Some((false, tr("A connection test is already running")));
                }
                if let Err(why) = self.conn_test(&id) {
                    return Some((false, why));
                }
                (true, tr("Testing the connection of '{name}'").replace("{name}", &name))
            }
            ["speed", x] => {
                if self.speed_busy.is_some() {
                    return Some((false, tr("A speed test is already running")));
                }
                if let Some((id, name)) = card_id(self, x) {
                    if self.manager.state(&id) != State::Running {
                        return Some(not_running(&name));
                    }
                    if let Some(Err(why)) = self.proxy(&id).map(|p| routedock_core::probe::bridge_for(p, 1)) {
                        return Some((false, why));
                    }
                    self.test_speed(0, format!("card:{id}"));
                    (true, tr("Measuring the speed of '{name}'").replace("{name}", &name))
                } else if let Some(id) = exit_id(self, x) {
                    self.test_speed(0, format!("exit:{id}"));
                    (true, tr("Measuring the speed of '{name}'").replace("{name}", &self.graph_node_name(&id)))
                } else {
                    (false, tr("No card or exit '{name}'").replace("{name}", x))
                }
            }
            ["exit-ip", x] => match exit_id(self, x) {
                Some(id) => {
                    let name = self.graph_node_name(&id);
                    self.check_exit(0, id);
                    (true, tr("Checking the exit IP of '{name}'").replace("{name}", &name))
                }
                None => (false, tr("No exit '{name}'").replace("{name}", x)),
            },
            ["close-connections"] => {
                let ids: Vec<String> = self.proxies.iter().filter_map(|p| p["id"].as_str().map(String::from)).collect();
                for id in &ids {
                    self.manager.close_connections(id, &[]);
                }
                (true, tr("All connections closed"))
            }
            // (some of a card's, by id with commas between: only those that are open: no ids
            // at all would close every one)
            ["close-connections", card, ids] => {
                let open = self.manager.connections(card);
                let ids: Vec<String> =
                    ids.split(',').filter(|i| open.iter().any(|c| c["id"] == *i)).map(String::from).collect();
                if !ids.is_empty() {
                    self.manager.close_connections(card, &ids);
                }
                (true, tr("Connections closed: {n}").replace("{n}", &ids.len().to_string()))
            }
            ["routine", x, "run"] => match self.routine_run(x) {
                Ok(m) => (true, m),
                Err(m) => (false, m),
            },
            ["routine", x, w] => {
                let Some(on) = on_off(w) else { return Some((false, crate::ctl::usage())) };
                let mut list = routedock_core::routines::load(&self.glob);
                let Some(r) = list.iter_mut().find(|r| r.id == *x || r.name.eq_ignore_ascii_case(x)) else {
                    return Some((false, tr("No routine '{name}'").replace("{name}", x)));
                };
                r.on = on;
                let name = r.name.clone();
                self.glob.insert("routines".into(), serde_json::to_value(&list).unwrap_or_default());
                self.glob_saved();
                self.routines_look();
                self.send_settings();
                (true, tr(if on { "Routine '{name}' on" } else { "Routine '{name}' off" }).replace("{name}", &name))
            }
            ["set", key, w] => {
                let Some(on) = on_off(w) else { return Some((false, crate::ctl::usage())) };
                let field = match *key {
                    "watch-exits" => "watch_exits",
                    "sub-serve" => "sub_serve",
                    _ => {
                        return Some((
                            false,
                            tr("No setting '{name}' (watch-exits, sub-serve)").replace("{name}", key),
                        ));
                    }
                };
                let was = self.glob[field] == json!(true);
                self.glob.insert(field.into(), json!(on));
                if field == "sub_serve" && on && self.glob["sub_serve_secret"].as_str().unwrap_or("").is_empty() {
                    self.glob.insert("sub_serve_secret".into(), json!(routedock_core::util::random_hex(12)));
                }
                self.glob_saved();
                if field == "watch_exits" && on && !was {
                    self.health.clear();
                    self.next_watch = Instant::now();
                }
                self.apply_subserve();
                self.send_settings();
                let text = match (field, on) {
                    ("watch_exits", true) => tr("Exit watch on"),
                    ("watch_exits", false) => tr("Exit watch off"),
                    (_, true) => tr("Subscription for other devices on"),
                    (_, false) => tr("Subscription for other devices off"),
                };
                (true, text)
            }
            ["profile-save", name @ ..] if !name.is_empty() => {
                let name = name.join(" ");
                match self.profile_command("profile_save", &name) {
                    Ok(()) => (true, tr("Saved profile '{name}'").replace("{name}", &name)),
                    Err(e) => (false, e),
                }
            }
            ["card", x, field, value] => {
                let Some((id, name)) = card_id(self, x) else {
                    return Some((false, tr("No card '{name}'").replace("{name}", x)));
                };
                match *field {
                    "name" => match edit::rename(&mut self.graph, &id, value) {
                        Some(new) => {
                            self.graph_changed();
                            (true, tr("Renamed '{name}' to '{new}'").replace("{name}", &name).replace("{new}", &new))
                        }
                        None => (false, tr("That name cannot be used")),
                    },
                    "port" => {
                        let Some(port) = value.parse::<u16>().ok().filter(|p| *p > 0) else {
                            return Some((false, tr("A port is a number from 1 to 65535")));
                        };
                        if let Some(other) = self.card_on_port(port).filter(|o| *o != name) {
                            return Some((
                                false,
                                tr("Port {port} is used by '{name}'")
                                    .replace("{port}", value)
                                    .replace("{name}", &other),
                            ));
                        }
                        let sub = self.glob["sub_serve"] == json!(true)
                            && self.glob["sub_serve_port"].as_u64() == Some(u64::from(port));
                        if sub || self.web_app_holds(port) {
                            return Some((false, tr("Port {port} is RouteDock's own").replace("{port}", value)));
                        }
                        let Some(n) = self
                            .graph
                            .get_mut("inbounds")
                            .and_then(Value::as_array_mut)
                            .and_then(|l| l.iter_mut().find(|n| n["id"] == json!(id)))
                            .filter(|n| n["inbound"]["type"] != "tun")
                        else {
                            return Some((false, tr("'{name}' has no port").replace("{name}", &name)));
                        };
                        n["inbound"]["port"] = json!(port);
                        self.graph_changed();
                        (
                            true,
                            tr("'{name}' now listens on port {port}")
                                .replace("{name}", &name)
                                .replace("{port}", &port.to_string()),
                        )
                    }
                    "autostart" => {
                        let Some(on) = on_off(value) else { return Some((false, crate::ctl::usage())) };
                        self.platform_command(&json!({"cmd": "set_flag", "id": id, "key": "autostart", "on": on}));
                        (
                            true,
                            tr(if on {
                                "'{name}' starts with RouteDock"
                            } else {
                                "'{name}' no longer starts with RouteDock"
                            })
                            .replace("{name}", &name),
                        )
                    }
                    _ => (false, crate::ctl::usage()),
                }
            }
            _ => return None,
        })
    }
}
