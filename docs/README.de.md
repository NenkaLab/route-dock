# RouteDock

[English](../README.md) · [한국어](README.ko.md) · [日本語](README.ja.md) · [简体中文](README.zh-CN.md) · [繁體中文](README.zh-TW.md) · **Deutsch** · [Français](README.fr.md) · [Español](README.es.md)

Proxys, VPN-Server und Tunnel nebeneinander betreiben und auf einer Fläche festlegen, welcher Verkehr wohin geht.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="images/canvas-dark.png">
    <img src="images/canvas-light.png" width="98%" alt="Fläche">
  </picture>
</p>
<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="images/home-dark.png">
    <img src="images/home-light.png" width="49%" alt="Start">
  </picture>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="images/routine-dark.png">
    <img src="images/routine-light.png" width="49%" alt="Routine">
  </picture>
</p>

## Funktionen

- **Fläche**: Eingang und Ausgang des Verkehrs mit Linien verbinden und jeden Weg einzeln schalten.
- **Protokolle**: SOCKS, HTTP, Shadowsocks, Hysteria2, VLESS, VMess, Trojan, TUIC, AnyTLS, WireGuard, OpenVPN-Server, SSH, TUN und Abonnements.
- **Routing**: Verkehr nach Website, Land, Programm, Gerät oder Regelliste aufteilen, mit Kill-Switch, Failover-Gruppen und Ketten.
- **Automatisierung**: Routinen, die auf Netzwerk, Uhrzeit oder eine Adresse reagieren, dazu Zeitpläne, Tastenkürzel und eine Befehlszeile.
- **Andere Geräte**: Freigabelinks, QR-Codes, eine Abonnement-Adresse und eine Web-App mit einem Konto für jede Person.
- **Direktleitung**: Ausgewählte Blöcke an einem VPN oder TUN vorbeileiten, das den ganzen PC übernimmt.
- **Überwachung**: Aktuelle Verbindungen, Verbrauch, Protokolle, Verbindungs- und Geschwindigkeitstest.
- **App-Sperre**: Verschlüsselt die Einstellungen und öffnet sich mit Passwort, Windows Hello, Sicherheitsschlüssel und mehr.

## Installation

Download unter [Releases](https://github.com/NenkaLab/route-dock/releases/latest).

| System | Datei |
|---|---|
| Windows 10 / 11 | `setup.exe` oder `.zip` ohne Installation |
| macOS (Apple Silicon) | `.dmg` |
| Linux (x64) | `.AppImage` oder `.tar.gz` |

Die macOS-App ist nicht von Apple notarisiert. Wird der erste Start blockiert, wählen Sie unter Systemeinstellungen → Datenschutz & Sicherheit **Dennoch öffnen**.

## Anleitung

Das [Wiki](https://github.com/NenkaLab/route-dock/wiki) (Englisch) erklärt die Funktionen. Auf Deutsch steht die Anleitung in der App unter Einstellungen → Über → **Anleitung**.

## Einschränkungen

- macOS, Linux und TUN wurden nicht auf echten Geräten getestet.
- Unter Linux funktioniert der Systemproxy nur mit GNOME und KDE, Tastenkürzel nur unter X11.
- Firewall-Regeln, Fenstertransparenz, Desktopverknüpfungen und Sicherheitsschlüssel gibt es nur unter Windows.

## Entwicklung

[Bauen](Build.md) · [Mitwirken](../CONTRIBUTING.md) · [Sicherheitsproblem melden](../SECURITY.md) · [Barrierefreiheit](../ACCESSIBILITY.md)

## Lizenz

[GPL-3.0](../LICENSE). Die Lizenzen der enthaltenen Komponenten wie [sing-box](https://github.com/SagerNet/sing-box) stehen in [`licenses/`](../licenses/).

Copyright (C) 2026 NenkaLab
