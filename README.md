# RouteDock

**English** · [한국어](docs/README.ko.md) · [日本語](docs/README.ja.md) · [简体中文](docs/README.zh-CN.md) · [繁體中文](docs/README.zh-TW.md) · [Deutsch](docs/README.de.md) · [Français](docs/README.fr.md) · [Español](docs/README.es.md)

Run proxies, VPN servers and tunnels side by side, and decide on a canvas which traffic goes where.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/canvas-dark.png">
    <img src="docs/images/canvas-light.png" width="98%" alt="Canvas">
  </picture>
</p>
<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/home-dark.png">
    <img src="docs/images/home-light.png" width="49%" alt="Home">
  </picture>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/routine-dark.png">
    <img src="docs/images/routine-light.png" width="49%" alt="Routine">
  </picture>
</p>

## Features

- **Canvas**: link where traffic enters to where it leaves, and turn each path on or off.
- **Protocols**: SOCKS, HTTP, Shadowsocks, Hysteria2, VLESS, VMess, Trojan, TUIC, AnyTLS, WireGuard, OpenVPN server, SSH, TUN and subscriptions.
- **Routing**: split traffic by site, country, program, device or rule list, with kill switches, failover groups and chains.
- **Automation**: routines that react to the network, time or an address, plus schedules, hotkeys and a command line.
- **Other devices**: share links, QR codes, one subscription address, and a web app with an account for each person.
- **Direct line**: send chosen blocks past a VPN or TUN that holds the whole PC.
- **Monitoring**: live connections, usage, logs, and connection and speed tests.
- **App lock**: encrypts the settings and opens with a password, Windows Hello, a security key and more.

## Install

Download it from [Releases](https://github.com/NenkaLab/route-dock/releases/latest).

| System | File |
|---|---|
| Windows 10 / 11 | `setup.exe`, or `.zip` to run without installing |
| macOS (Apple Silicon) | `.dmg` |
| Linux (x64) | `.AppImage` or `.tar.gz` |

The macOS app is not notarized. If the first start is blocked, choose **Open Anyway** under System Settings → Privacy & Security.

## Guide

The [wiki](https://github.com/NenkaLab/route-dock/wiki) explains each feature. The same guide is in the app under Settings → About → **How to use**.

## Limitations

- macOS, Linux and TUN have not been tested on real machines.
- On Linux, the system proxy works on GNOME and KDE, and hotkeys on X11 only.
- Firewall rules, window opacity, desktop shortcuts and security keys are Windows only.

## Development

[Build](docs/Build.md) · [Contribute](CONTRIBUTING.md) · [Report a security problem](SECURITY.md) · [Accessibility](ACCESSIBILITY.md)

## License

[GPL-3.0](LICENSE). Bundled components, including [sing-box](https://github.com/SagerNet/sing-box), are listed in [`licenses/`](licenses/).

Copyright (C) 2026 NenkaLab
