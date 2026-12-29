# RouteDock

[English](../README.md) · [한국어](README.ko.md) · [日本語](README.ja.md) · **简体中文** · [繁體中文](README.zh-TW.md) · [Deutsch](README.de.md) · [Français](README.fr.md) · [Español](README.es.md)

并排运行代理、VPN 服务器和隧道，并在画布上决定哪些流量走哪里。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="images/canvas-dark.png">
    <img src="images/canvas-light.png" width="98%" alt="画布">
  </picture>
</p>
<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="images/home-dark.png">
    <img src="images/home-light.png" width="49%" alt="主页">
  </picture>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="images/routine-dark.png">
    <img src="images/routine-light.png" width="49%" alt="例程">
  </picture>
</p>

## 功能

- **画布**：用线连接流量的入口和出口，每条路径单独开关。
- **协议**：支持 SOCKS、HTTP、Shadowsocks、Hysteria2、VLESS、VMess、Trojan、TUIC、AnyTLS、WireGuard、OpenVPN 服务器、SSH、TUN 和订阅。
- **分流**：按网站、国家、程序、设备或规则列表分流，还有断网开关、故障转移分组和链式出站。
- **自动化**：例程可根据网络、时间或地址响应触发，另有计划、快捷键和命令行。
- **其他设备**：用分享链接、二维码或一个订阅地址共享，也可通过每人一个账户的网页应用访问。
- **线路直连**：让选定的方块绕过占用整台电脑网络的 VPN 或 TUN。
- **查看状态**：实时连接、用量、日志、连接测试和测速。
- **应用锁定**：加密设置，可用密码、Windows Hello、安全密钥等方式打开。

## 安装

从 [Releases](https://github.com/NenkaLab/route-dock/releases/latest) 下载。

| 系统 | 文件 |
|---|---|
| Windows 10 / 11 | `setup.exe`，免安装请用 `.zip` |
| macOS (Apple Silicon) | `.dmg` |
| Linux (x64) | `.AppImage` 或 `.tar.gz` |

macOS 版没有经过 Apple 公证。首次启动被阻止时，请在系统设置 → 隐私与安全性中选择**仍要打开**。

## 使用指南

各项功能的说明在 [Wiki](https://github.com/NenkaLab/route-dock/wiki/RouteDock-%E7%AE%80%E4%BD%93%E4%B8%AD%E6%96%87) 中。应用的设置 → 关于 → **使用方法**里也有同样的内容。

## 限制

- macOS、Linux 和 TUN 尚未在真实设备上测试。
- 在 Linux 上，系统代理仅支持 GNOME 和 KDE，快捷键仅支持 X11。
- 防火墙规则、窗口透明度、桌面快捷方式和安全密钥仅支持 Windows。

## 开发

[构建](Build.md) · [贡献](../CONTRIBUTING.md) · [报告安全问题](../SECURITY.md) · [无障碍](../ACCESSIBILITY.md)

## 许可证

[GPL-3.0](../LICENSE)。[sing-box](https://github.com/SagerNet/sing-box) 等内置组件的许可证见 [`licenses/`](../licenses/)。

Copyright (C) 2026 NenkaLab
