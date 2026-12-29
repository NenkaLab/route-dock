# Building RouteDock

RouteDock is written in Rust. `native/` holds the tray and the core, and `native/ui`, a workspace of its own, holds the window.

## Run from source

You need Rust and Python 3. rustup installs the version in `native/rust-toolchain.toml` by itself.

```powershell
python tools\fetch_singbox.py
cd native
cargo build -p routedock --bin routedock
cargo build --manifest-path ui\Cargo.toml
.\target\debug\routedock.exe
```

`fetch_singbox.py` downloads sing-box and Hysteria into `bin\` and checks their SHA-256. Set `ROUTEDOCK_HOME` to a folder of its own to leave your settings alone.

On Linux the window also needs these packages (Debian, Ubuntu) and a Vulkan driver:

```
pkg-config libfontconfig1-dev libfreetype-dev libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libxcb1-dev libx11-xcb-dev
```

macOS needs Xcode with the Metal compiler.

## Tests

Run these in `native/`, then again in `native/ui` without `--workspace`.

```powershell
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

The checks done by hand before a release are in [TESTING.md](../TESTING.md) (Korean).

## Packages

```powershell
pip install fonttools brotli
python tools\build_rust.py
```

The packages go into `dist/release-rust/`, each with a `.sha256`. The version comes from `native/Cargo.toml`.

| System | Packages | Needs |
|---|---|---|
| Windows | `-setup.exe`, `.zip` | Inno Setup 6 (`winget install JRSoftware.InnoSetup`) |
| macOS | `.dmg`, `.zip` | |
| Linux | `.AppImage`, `.tar.gz` | |

| Option | Effect |
|---|---|
| `--no-installer` | Skips the installer, disk image and AppImage |
| `--web-built` | Uses the web app already in `native/ui/target/web` |

`native/ui/web/build.py` builds the web app on its own. A debug build serves the folder named by `ROUTEDOCK_WEB`.

## Direct line images

The release workflow builds the images and takes QEMU as it was built once. RouteDock downloads them when needed. Building them yourself takes Docker.

```powershell
python tools\build_bypass_image.py --arch x64 --test
python tools\build_bypass_image.py --arch arm64
python tools\build_qemu.py
```

| File in `dist/bypass/` | Used by |
|---|---|
| `routedock-bypass-x64.zip` | Windows, Hyper-V |
| `routedock-bypass-qemu-x64.zip` | Windows, QEMU |
| `routedock-bypass-arm64.zip` | macOS |
| `routedock-qemu-x64.zip` | QEMU itself |
| `routedock-qemu-source.zip` | QEMU's source |

QEMU is under the GPL v2, so a release must carry its source with the program. Before moving to a new QEMU, check its tarball against the signature on download.qemu.org.

`python tools\build_qemu.py --prebuilt` fetches the published QEMU instead of building it. After changing QEMU's version or `native/qemu`:

1. Run the **QEMU** workflow on your branch. It publishes the new files as a prerelease.
2. Put the tag and hashes from its summary in `PREBUILT` in `tools/build_qemu.py`. CI fails until they match.

A development build uses the images in `dist/bypass`, or the file named by `ROUTEDOCK_BYPASS_IMAGE`.

To test end to end on Windows (creates and removes a VM):

```powershell
$env:ROUTEDOCK_BYPASS_ADAPTER = "Ethernet"; cargo run -p routedock-core --example bypass_e2e
```

Set `ROUTEDOCK_BYPASS_ENGINE` to `qemu` to test QEMU, or to `auto` to test the switch from Hyper-V. For Linux, see the top of `tools/docker_linux_bypass_check.sh`.

## Cleaning up

`native/target` and `native/ui/target` grow by tens of GB. Stop cargo and rust-analyzer first.

```powershell
python tools\clean_target.py --dry-run
python tools\clean_target.py
```

This deletes incremental caches and this project's builds older than a day. `--days N` keeps more.

## Releases

Set the version in `native/Cargo.toml`, commit, and push a tag that matches it:

```powershell
$v = python tools/build_rust.py --current
git tag -s "v$v" -m "RouteDock $v"
git push origin "v$v"
```

`.github/workflows/release.yml` tests, builds and publishes the release with `SHA256SUMS.txt`. The release goes out even if the Linux or macOS build fails. **Run workflow** builds without releasing.
