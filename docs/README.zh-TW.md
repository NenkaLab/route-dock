# RouteDock

[English](../README.md) · [한국어](README.ko.md) · [日本語](README.ja.md) · [简体中文](README.zh-CN.md) · **繁體中文** · [Deutsch](README.de.md) · [Français](README.fr.md) · [Español](README.es.md)

並排執行代理、VPN 伺服器和通道，並在畫布上決定哪些流量走哪裡。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="images/canvas-dark.png">
    <img src="images/canvas-light.png" width="98%" alt="畫布">
  </picture>
</p>
<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="images/home-dark.png">
    <img src="images/home-light.png" width="49%" alt="首頁">
  </picture>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="images/routine-dark.png">
    <img src="images/routine-light.png" width="49%" alt="例行程序">
  </picture>
</p>

## 功能

- **畫布**：用線連接流量的入口和出口，每條路徑各自開關。
- **通訊協定**：支援 SOCKS、HTTP、Shadowsocks、Hysteria2、VLESS、VMess、Trojan、TUIC、AnyTLS、WireGuard、OpenVPN 伺服器、SSH、TUN 和訂閱。
- **流量分流**：按網站、國家、程式、裝置或規則清單分流，還有斷網開關、容錯移轉群組和鏈式出站。
- **自動化**：例行程序可依網路、時間或位址回應觸發，另有排程、快速鍵和命令列。
- **其他裝置**：用分享連結、QR 碼或一個訂閱位址共享，也可透過每人一個帳戶的網頁應用程式存取。
- **線路直連**：讓選定的區塊繞過占用整台電腦網路的 VPN 或 TUN。
- **檢視狀態**：即時連線、用量、記錄、連線測試和測速。
- **應用程式鎖定**：加密設定，可用密碼、Windows Hello、安全金鑰等方式開啟。

## 安裝

從 [Releases](https://github.com/NenkaLab/route-dock/releases/latest) 下載。

| 系統 | 檔案 |
|---|---|
| Windows 10 / 11 | `setup.exe`，免安裝請用 `.zip` |
| macOS (Apple Silicon) | `.dmg` |
| Linux (x64) | `.AppImage` 或 `.tar.gz` |

macOS 版沒有經過 Apple 公證。首次啟動被阻擋時，請在系統設定 → 隱私權與安全性選擇**強制打開**。

## 使用指南

各項功能的說明在 [Wiki](https://github.com/NenkaLab/route-dock/wiki/RouteDock-%E7%B9%81%E9%AB%94%E4%B8%AD%E6%96%87)。應用程式的設定 → 關於 → **使用方式**裡也有同樣的內容。

## 限制

- macOS、Linux 和 TUN 尚未在真實裝置上測試。
- 在 Linux 上，系統代理僅支援 GNOME 和 KDE，快速鍵僅支援 X11。
- 防火牆規則、視窗透明度、桌面捷徑和安全金鑰僅支援 Windows。

## 開發

[建置](Build.md) · [貢獻](../CONTRIBUTING.md) · [回報安全性問題](../SECURITY.md) · [無障礙](../ACCESSIBILITY.md)

## 授權

[GPL-3.0](../LICENSE)。[sing-box](https://github.com/SagerNet/sing-box) 等內建元件的授權見 [`licenses/`](../licenses/)。

Copyright (C) 2026 NenkaLab
