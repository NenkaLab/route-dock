# RouteDock

[English](../README.md) · **한국어** · [日本語](README.ja.md) · [简体中文](README.zh-CN.md) · [繁體中文](README.zh-TW.md) · [Deutsch](README.de.md) · [Français](README.fr.md) · [Español](README.es.md)

프록시, VPN 서버, 터널을 나란히 실행하고, 어떤 트래픽을 어디로 보낼지 캔버스에서 정하는 앱입니다.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="images/canvas-dark.png">
    <img src="images/canvas-light.png" width="98%" alt="캔버스">
  </picture>
</p>
<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="images/home-dark.png">
    <img src="images/home-light.png" width="49%" alt="홈">
  </picture>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="images/routine-dark.png">
    <img src="images/routine-light.png" width="49%" alt="루틴">
  </picture>
</p>

## 기능

- **캔버스**: 트래픽이 들어오는 곳과 나가는 곳을 선으로 잇고, 경로마다 켜고 끕니다.
- **프로토콜**: SOCKS, HTTP, Shadowsocks, Hysteria2, VLESS, VMess, Trojan, TUIC, AnyTLS, WireGuard, OpenVPN 서버, SSH, TUN, 구독을 지원합니다.
- **길 나누기**: 사이트, 국가, 프로그램, 기기, 규칙 목록으로 나눕니다. 킬 스위치, 자동 전환 그룹, 체인도 됩니다.
- **자동화**: 네트워크, 시각, 주소 응답에 따라 움직이는 루틴과 스케줄, 단축키, 명령줄이 있습니다.
- **다른 기기**: 공유 링크, QR 코드, 구독 주소로 나누고, 사람마다 계정을 주는 웹 앱으로 접속합니다.
- **회선 직결**: PC 전체를 잡고 있는 VPN이나 TUN을 건너 고른 블록만 바로 내보냅니다.
- **상태 보기**: 실시간 연결, 사용량, 로그, 연결 테스트, 속도 테스트를 봅니다.
- **앱 잠금**: 설정을 암호화하고 비밀번호, Windows Hello, 보안 키 등으로 엽니다.

## 설치

[릴리스](https://github.com/NenkaLab/route-dock/releases/latest)에서 내려받습니다.

| 시스템 | 파일 |
|---|---|
| Windows 10 / 11 | `setup.exe`, 설치 없이 쓰려면 `.zip` |
| macOS (Apple Silicon) | `.dmg` |
| Linux (x64) | `.AppImage` 또는 `.tar.gz` |

macOS 앱은 Apple 공증을 받지 않았습니다. 처음 실행이 막히면 시스템 설정 → 개인정보 보호 및 보안에서 **그래도 열기**를 누르세요.

## 사용 안내

기능별 설명은 [위키](https://github.com/NenkaLab/route-dock/wiki/RouteDock-%ED%95%9C%EA%B5%AD%EC%96%B4)에 있습니다. 앱의 설정 → 정보 → **사용 방법**에서도 같은 내용을 봅니다.

## 제한 사항

- macOS, Linux, TUN은 실제 기기에서 시험하지 않았습니다.
- Linux의 시스템 프록시는 GNOME과 KDE에서만, 단축키는 X11에서만 동작합니다.
- 방화벽 규칙, 창 투명도, 바탕화면 바로가기, 보안 키는 Windows에서만 됩니다.

## 개발

[빌드](Build.md) · [기여](../CONTRIBUTING.md) · [보안 문제 신고](../SECURITY.md) · [접근성](../ACCESSIBILITY.md) · [기능 정리](../FUNCTIONS.md) · [릴리스 전 확인](../TESTING.md)

## 라이선스

[GPL-3.0](../LICENSE). [sing-box](https://github.com/SagerNet/sing-box)를 비롯한 구성 요소의 라이선스는 [`licenses/`](../licenses/)에 있습니다.

Copyright (C) 2026 NenkaLab
