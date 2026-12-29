# RouteDock

[English](../README.md) · [한국어](README.ko.md) · **日本語** · [简体中文](README.zh-CN.md) · [繁體中文](README.zh-TW.md) · [Deutsch](README.de.md) · [Français](README.fr.md) · [Español](README.es.md)

プロキシ、VPN サーバー、トンネルを並べて動かし、どの通信をどこへ送るかをキャンバスで決めるアプリです。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="images/canvas-dark.png">
    <img src="images/canvas-light.png" width="98%" alt="キャンバス">
  </picture>
</p>
<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="images/home-dark.png">
    <img src="images/home-light.png" width="49%" alt="ホーム">
  </picture>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="images/routine-dark.png">
    <img src="images/routine-light.png" width="49%" alt="ルーチン">
  </picture>
</p>

## 機能

- **キャンバス**：通信の入口と出口を線でつなぎ、経路ごとにオン／オフします。
- **プロトコル**：SOCKS、HTTP、Shadowsocks、Hysteria2、VLESS、VMess、Trojan、TUIC、AnyTLS、WireGuard、OpenVPN サーバー、SSH、TUN、購読に対応します。
- **経路の振り分け**：サイト、国、プログラム、端末、ルールリストで分けます。キルスイッチ、自動切り替えのグループ、チェーンも使えます。
- **自動化**：ネットワーク、時刻、アドレスの応答で動くルーチンと、スケジュール、ショートカットキー、コマンドラインがあります。
- **ほかの端末**：共有リンク、QR コード、購読アドレスで配り、人ごとにアカウントを分けた Web アプリで接続します。
- **回線直結**：PC 全体を押さえている VPN や TUN を通さず、選んだブロックだけを直接出します。
- **状態を見る**：リアルタイムの接続、使用量、ログ、接続テスト、速度テストがあります。
- **アプリのロック**：設定を暗号化し、パスワード、Windows Hello、セキュリティキーなどで開きます。

## インストール

[リリース](https://github.com/NenkaLab/route-dock/releases/latest)からダウンロードします。

| システム | ファイル |
|---|---|
| Windows 10 / 11 | `setup.exe`、インストールせずに使うなら `.zip` |
| macOS (Apple Silicon) | `.dmg` |
| Linux (x64) | `.AppImage` または `.tar.gz` |

macOS 版は Apple の公証を受けていません。最初の起動が止められたら、システム設定 → プライバシーとセキュリティで**このまま開く**を選びます。

## 使い方

機能ごとの説明は [Wiki](https://github.com/NenkaLab/route-dock/wiki/RouteDock-%E6%97%A5%E6%9C%AC%E8%AA%9E) にあります。アプリの設定 → バージョン情報 → **使い方**でも同じ内容を読めます。

## 制限事項

- macOS、Linux、TUN は実機で試していません。
- Linux では、システムプロキシは GNOME と KDE、ショートカットキーは X11 でのみ動きます。
- ファイアウォールのルール、ウィンドウの透明度、デスクトップのショートカット、セキュリティキーは Windows のみです。

## 開発

[ビルド](Build.md) · [貢献](../CONTRIBUTING.md) · [セキュリティ問題の報告](../SECURITY.md) · [アクセシビリティ](../ACCESSIBILITY.md)

## ライセンス

[GPL-3.0](../LICENSE)。[sing-box](https://github.com/SagerNet/sing-box) などの同梱コンポーネントのライセンスは [`licenses/`](../licenses/) にあります。

Copyright (C) 2026 NenkaLab
