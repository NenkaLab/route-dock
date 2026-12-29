# RouteDock

[English](../README.md) · [한국어](README.ko.md) · [日本語](README.ja.md) · [简体中文](README.zh-CN.md) · [繁體中文](README.zh-TW.md) · [Deutsch](README.de.md) · **Français** · [Español](README.es.md)

Faites tourner proxys, serveurs VPN et tunnels côte à côte, et décidez sur un canevas quel trafic passe par où.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="images/canvas-dark.png">
    <img src="images/canvas-light.png" width="98%" alt="Canevas">
  </picture>
</p>
<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="images/home-dark.png">
    <img src="images/home-light.png" width="49%" alt="Accueil">
  </picture>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="images/routine-dark.png">
    <img src="images/routine-light.png" width="49%" alt="Routine">
  </picture>
</p>

## Fonctions

- **Canevas**: reliez l'entrée et la sortie du trafic, et activez chaque chemin séparément.
- **Protocoles**: SOCKS, HTTP, Shadowsocks, Hysteria2, VLESS, VMess, Trojan, TUIC, AnyTLS, WireGuard, serveur OpenVPN, SSH, TUN et abonnements.
- **Routage**: répartissez le trafic par site, pays, programme, appareil ou liste de règles, avec kill switch, groupes de basculement et chaînes.
- **Automatisation**: des routines qui réagissent au réseau, à l'heure ou à une adresse, plus des planifications, des raccourcis et une ligne de commande.
- **Autres appareils**: liens de partage, codes QR, une adresse d'abonnement et une application web avec un compte par personne.
- **Ligne directe**: faites passer les blocs choisis à côté d'un VPN ou d'un TUN qui prend tout le PC.
- **Suivi**: connexions en direct, consommation, journaux, tests de connexion et de débit.
- **Verrouillage**: chiffre les paramètres et s'ouvre par mot de passe, Windows Hello, clé de sécurité, etc.

## Installation

À télécharger dans les [Releases](https://github.com/NenkaLab/route-dock/releases/latest).

| Système | Fichier |
|---|---|
| Windows 10 / 11 | `setup.exe`, ou `.zip` sans installation |
| macOS (Apple Silicon) | `.dmg` |
| Linux (x64) | `.AppImage` ou `.tar.gz` |

L'application macOS n'est pas notariée par Apple. Si le premier lancement est bloqué, choisissez **Ouvrir quand même** dans Réglages Système → Confidentialité et sécurité.

## Guide

Le [wiki](https://github.com/NenkaLab/route-dock/wiki) (en anglais) explique chaque fonction. Le guide en français est dans l'application, sous Paramètres → À propos → **Mode d'emploi**.

## Limites

- macOS, Linux et TUN n'ont pas été testés sur de vraies machines.
- Sous Linux, le proxy système ne marche qu'avec GNOME et KDE, et les raccourcis qu'avec X11.
- Les règles de pare-feu, l'opacité de la fenêtre, les raccourcis sur le bureau et les clés de sécurité sont réservés à Windows.

## Développement

[Compiler](Build.md) · [Contribuer](../CONTRIBUTING.md) · [Signaler un problème de sécurité](../SECURITY.md) · [Accessibilité](../ACCESSIBILITY.md)

## Licence

[GPL-3.0](../LICENSE). Les licences des composants inclus, dont [sing-box](https://github.com/SagerNet/sing-box), sont dans [`licenses/`](../licenses/).

Copyright (C) 2026 NenkaLab
