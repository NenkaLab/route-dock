# RouteDock

[English](../README.md) · [한국어](README.ko.md) · [日本語](README.ja.md) · [简体中文](README.zh-CN.md) · [繁體中文](README.zh-TW.md) · [Deutsch](README.de.md) · [Français](README.fr.md) · **Español**

Ejecuta proxies, servidores VPN y túneles en paralelo y decide en un lienzo qué tráfico va por dónde.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="images/canvas-dark.png">
    <img src="images/canvas-light.png" width="98%" alt="Lienzo">
  </picture>
</p>
<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="images/home-dark.png">
    <img src="images/home-light.png" width="49%" alt="Inicio">
  </picture>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="images/routine-dark.png">
    <img src="images/routine-light.png" width="49%" alt="Rutina">
  </picture>
</p>

## Funciones

- **Lienzo**: une la entrada y la salida del tráfico y activa cada camino por separado.
- **Protocolos**: SOCKS, HTTP, Shadowsocks, Hysteria2, VLESS, VMess, Trojan, TUIC, AnyTLS, WireGuard, servidor OpenVPN, SSH, TUN y suscripciones.
- **Enrutamiento**: reparte el tráfico por sitio, país, programa, dispositivo o lista de reglas, con kill switch, grupos de conmutación y cadenas.
- **Automatización**: rutinas que reaccionan a la red, la hora o una dirección, además de programación, atajos y línea de comandos.
- **Otros dispositivos**: enlaces compartidos, códigos QR, una dirección de suscripción y una aplicación web con una cuenta por persona.
- **Línea directa**: saca los bloques elegidos al margen de una VPN o un TUN que controla todo el PC.
- **Supervisión**: conexiones en directo, consumo, registros y pruebas de conexión y velocidad.
- **Bloqueo**: cifra la configuración y se abre con contraseña, Windows Hello, llave de seguridad y más.

## Instalación

Descárgalo desde [Releases](https://github.com/NenkaLab/route-dock/releases/latest).

| Sistema | Archivo |
|---|---|
| Windows 10 / 11 | `setup.exe`, o `.zip` sin instalar |
| macOS (Apple Silicon) | `.dmg` |
| Linux (x64) | `.AppImage` o `.tar.gz` |

La aplicación de macOS no está notarizada por Apple. Si se bloquea el primer inicio, elige **Abrir igualmente** en Ajustes del Sistema → Privacidad y seguridad.

## Guía

La [wiki](https://github.com/NenkaLab/route-dock/wiki) (en inglés) explica cada función. La guía en español está en la aplicación, en Configuración → Acerca de → **Cómo se usa**.

## Limitaciones

- macOS, Linux y TUN no se han probado en equipos reales.
- En Linux, el proxy del sistema solo funciona en GNOME y KDE, y los atajos solo en X11.
- Las reglas de firewall, la opacidad de la ventana, los accesos directos y las llaves de seguridad son solo para Windows.

## Desarrollo

[Compilar](Build.md) · [Contribuir](../CONTRIBUTING.md) · [Informar de un problema de seguridad](../SECURITY.md) · [Accesibilidad](../ACCESSIBILITY.md)

## Licencia

[GPL-3.0](../LICENSE). Las licencias de los componentes incluidos, como [sing-box](https://github.com/SagerNet/sing-box), están en [`licenses/`](../licenses/).

Copyright (C) 2026 NenkaLab
