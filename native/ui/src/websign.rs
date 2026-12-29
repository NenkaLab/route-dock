//! Signing in from a browser: a password typed in the app stays in this page. What goes to the core in its place only
//! shows that it is known (core/src/pake.rs).

use routedock_core::{
    pake::{self, Choosing, Entering},
    wipe::Message,
};
use serde_json::{Value, json};

#[derive(Default)]
pub struct Sign {
    entering: Option<Entering>,
    /// a new password, and the command that takes what comes of it (it waits while the old one is confirmed)
    choosing: Option<(Choosing, Value)>,
}

impl Sign {
    /// A command of the app's as it is sent. (None: it cannot be)
    pub fn out(&mut self, mut v: Value) -> Option<Value> {
        let cmd = v["cmd"].as_str().unwrap_or("").to_string();
        if v["text"].is_null() || !matches!(cmd.as_str(), "lock_unlock" | "web_renew" | "web_join" | "web_me_password")
        {
            return Some(v);
        }
        let password = Message::from(v["text"].take());
        let (user, password) = (v["user"].as_str().unwrap_or(""), password.as_str().unwrap_or(""));
        if cmd == "lock_unlock" {
            let (state, start) = pake::enter(user, password)?;
            self.entering = Some(state);
            return Some(json!({"cmd": "web_enter", "user": user, "start": start}));
        }
        let (state, start) = pake::choose(user, password)?;
        let as_is = matches!(cmd.as_str(), "web_join" | "web_me_password");
        let asked = json!({"cmd": if as_is { cmd } else { "web_choose".into() }, "user": user, "start": start});
        v["cmd"] = json!(if asked["cmd"] == "web_join" { "web_joined" } else { "web_chosen" });
        v.as_object_mut()?.retain(|k, _| k != "text");
        self.choosing = Some((state, v));
        Some(asked)
    }

    /// Whether `ev` is for this alone, and takes a moment to answer.
    pub fn mine(ev: &str) -> bool {
        matches!(ev, "web_answer" | "web_offer")
    }

    /// What to answer to such a one.
    pub fn heard(&mut self, v: &Value) -> Option<Value> {
        let answer = v["answer"].as_str().unwrap_or("");
        if v["ev"] == "web_offer" {
            let (state, mut then) = self.choosing.take()?;
            then["record"] = json!(state.finish(answer)?);
            return Some(then);
        }
        // (a wrong password shows here: the core says so to the user)
        let proof = self.entering.take()?.prove(answer).unwrap_or_default();
        Some(json!({"cmd": "web_prove", "proof": proof}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_password_never_leaves() {
        let password = routedock_core::util::random_hex(8);
        let server = pake::Server::new();
        let mut sent = vec![];
        let mut sign = Sign::default();
        let mut ask = |sign: &mut Sign, v: Value| {
            let out = sign.out(v).unwrap();
            sent.push(out.to_string());
            out
        };
        // a sign-up
        let v = json!({"cmd": "web_join", "user": " Mina", "name": "M", "note": "hi", "text": password});
        let out = ask(&mut sign, v);
        assert_eq!(out["cmd"], "web_join");
        let answer = server.offer("mina", out["start"].as_str().unwrap()).unwrap();
        let joined = sign.heard(&json!({"ev": "web_offer", "answer": answer})).unwrap();
        assert_eq!(
            (&joined["cmd"], &joined["note"], &joined["text"]),
            (&json!("web_joined"), &json!("hi"), &Value::Null)
        );
        let kept = joined["record"].as_str().unwrap();
        // then in, with the right one and a wrong one
        for (typed, right) in [(password.as_str(), true), ("not that one", false)] {
            let out = ask(&mut sign, json!({"cmd": "lock_unlock", "kind": "password", "user": "mina", "text": typed}));
            let (asked, answer) = server.ask("mina", Some(kept), out["start"].as_str().unwrap()).unwrap();
            let proof = sign.heard(&json!({"answer": answer})).unwrap();
            assert_eq!(asked.right("mina", proof["proof"].as_str().unwrap()), right);
        }
        assert!(sent.iter().all(|s| !s.contains(&password)));
        // others go as they are; an answer nobody waits for is none
        let other = json!({"cmd": "rename", "text": "x"});
        assert_eq!(sign.out(other.clone()), Some(other));
        assert_eq!(sign.heard(&json!({"answer": ""})), None);
    }
}
