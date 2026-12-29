# Security Policy

Security fixes go into the [latest release](https://github.com/NenkaLab/route-dock/releases/latest) only.

## Reporting a vulnerability

Do not open a public issue. [Report it privately on GitHub](https://github.com/NenkaLab/route-dock/security/advisories/new) with:

- the RouteDock version and operating system
- what an attacker can do, and from where (this PC, the local network, the internet)
- steps to reproduce it
- related settings or logs, **without server addresses, passwords and keys**

RouteDock is maintained by one person, so replies are best effort. You will hear whether the problem was reproduced and when a fix is out. Please wait for the fix before making the problem public. The advisory credits you unless you ask otherwise.

## Scope

In scope: the app, `routedock-ctl`, the web app, the subscription and PAC addresses, the installers and the saved settings.

Report problems in [sing-box](https://github.com/SagerNet/sing-box/security), [Hysteria](https://github.com/apernet/hysteria/security) or other dependencies to their projects, unless RouteDock's use of them is the cause.

These work as designed:

- SOCKS4 has no password.
- A card that listens on `0.0.0.0` can be reached by other devices.
- The Direct line shows your real IP address.
