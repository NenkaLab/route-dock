"""Builds the window for a browser into target/web, each file packed with brotli and with gzip: python web/build.py [--fast] [--serve [port]]

--fast skips the slow size optimisation. --serve then shows it on http://127.0.0.1:<port> (8970). The first build
installs what it needs: Rust's wasm32-unknown-unknown and, into target/tools, wasm-bindgen. Needs fonttools (fonts.py) and brotli.
"""

import concurrent.futures
import gzip
import hashlib
import http.server
import json
import pathlib
import shutil
import subprocess
import sys
import tomllib

import brotli

import fonts

UI = pathlib.Path(__file__).resolve().parent.parent
OUT = UI / "target" / "web"
LOCALES = UI / "target" / "web-locales"
TARGET = "wasm32-unknown-unknown"
TYPES = {".html": "text/html; charset=utf-8", ".js": "text/javascript", ".wasm": "application/wasm", ".ttf": "font/ttf", ".json": "application/json", ".webmanifest": "application/manifest+json", ".png": "image/png"}


def hashed(name, data):
    stem, dot, ext = name.rpartition(".")
    return f"{stem}.{hashlib.sha256(data).hexdigest()[:8]}{dot}{ext}"


def tools():
    """The path of wasm-bindgen, in the version of Cargo.lock: it takes a wasm of its own version only."""
    subprocess.run(["rustup", "target", "add", TARGET], cwd=UI, check=True)
    packages = tomllib.loads((UI / "Cargo.lock").read_text("utf-8"))["package"]
    version = next(p["version"] for p in packages if p["name"] == "wasm-bindgen")
    root = UI / "target" / "tools"
    bindgen = shutil.which("wasm-bindgen", path=root / "bin")
    has = bindgen and subprocess.run([bindgen, "--version"], capture_output=True, text=True).stdout.split()[-1:]
    if has != [version]:
        install = ["cargo", "install", "wasm-bindgen-cli", "--version", version, "--locked", "--root", str(root)]
        subprocess.run(install, cwd=UI, check=True)
    return shutil.which("wasm-bindgen", path=root / "bin")


def locales():
    """The translations in LOCALES, named by content, and files.txt with the name of each language's. (minified)"""
    shutil.rmtree(LOCALES, ignore_errors=True)
    (LOCALES / "lang").mkdir(parents=True)
    names = {"en": ""}
    for f in sorted((UI.parents[1] / "locales").glob("*.json")):
        data = json.dumps(json.loads(f.read_text("utf-8")), ensure_ascii=False, separators=(",", ":")).encode()
        names[f.stem] = "lang/" + hashed(f.name, data)
        (LOCALES / names[f.stem]).write_bytes(data)
    (LOCALES / "files.txt").write_text("".join(f"{c}\t{n}\n" for c, n in names.items()), "utf-8", newline="\n")
    return names


def installable():
    """The icons and the manifest a browser installs the page with. Returns the page's names for them."""
    named = {}
    for f in sorted((UI / "web" / "icons").glob("*.png")):
        named[f.stem] = hashed(f.name, f.read_bytes())
        shutil.copyfile(f, OUT / named[f.stem])
    icon = lambda name, size, purpose: {"src": named[name], "sizes": f"{size}x{size}", "type": "image/png", "purpose": purpose}
    # (no id: it would be the site's, and after a new address the browser would take the page for the old one, installed)
    manifest = {
        "name": "RouteDock",
        "short_name": "RouteDock",
        "start_url": "./",
        "scope": "./",
        "display": "standalone",
        "background_color": "#0c0e12",
        "theme_color": "#0c0e12",
        "icons": [icon("icon-192", 192, "any"), icon("icon-512", 512, "any"), icon("maskable-512", 512, "maskable")],
    }
    data = json.dumps(manifest, separators=(",", ":")).encode()
    name = hashed("routedock.webmanifest", data)
    (OUT / name).write_bytes(data)
    return {"%MANIFEST%": name, "%APPLE%": named["apple-180"]}


def build(profile):
    bindgen = tools()
    fonts.make()
    names = locales()
    subprocess.run(["cargo", "build", "--target", TARGET, "--profile", profile, "--bin", "routedock-ui"], cwd=UI, check=True)
    shutil.rmtree(OUT, ignore_errors=True)
    wasm = UI / "target" / TARGET / profile / "routedock-ui.wasm"
    subprocess.run([bindgen, str(wasm), "--target", "web", "--no-typescript", "--remove-name-section", "--out-dir", str(OUT)], check=True)
    files = {"languages": names, "size": (OUT / "routedock-ui_bg.wasm").stat().st_size}
    for kind, name in (("wasm", "routedock-ui_bg.wasm"), ("js", "routedock-ui.js")):
        files[kind] = hashed(name, (OUT / name).read_bytes())
        (OUT / name).rename(OUT / files[kind])
    page = (UI / "web" / "index.html").read_text("utf-8").replace('"%FILES%"', json.dumps(files))
    for mark, name in installable().items():
        page = page.replace(mark, name)
    page = page.replace("%ICON%", (UI.parents[1] / "icon.svg").read_text("utf-8").replace("<svg", '<svg aria-hidden="true"', 1))
    (OUT / "index.html").write_text(page, "utf-8", newline="\n")
    shutil.copytree(fonts.OUT / "pieces", OUT / "fonts")
    shutil.copytree(LOCALES / "lang", OUT / "lang")
    # (a picture is packed already)
    files = [f for f in OUT.rglob("*") if f.is_file() and f.suffix != ".png"]
    with concurrent.futures.ProcessPoolExecutor(4) as pool:
        for line in pool.map(pack, files):
            if line:
                print(line)


def pack(f):
    data = f.read_bytes()
    # (no time in it: an update leaves a file that is the same)
    forms = {".gz": gzip.compress(data, 9, mtime=0), ".br": brotli.compress(data, quality=11, lgwin=24)}
    for end, packed in forms.items():
        f.with_name(f.name + end).write_bytes(packed)
    f.unlink()
    sizes = ", ".join(f"{end[1:]} {len(p) / 1e6:.2f} MB" for end, p in forms.items())
    return f"{f.name}: {len(data) / 1e6:.2f} MB, {sizes}" if f.parent == OUT else ""


class Handler(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def do_GET(self):
        name = self.path.split("?")[0].lstrip("/") or "index.html"
        # (only what is there, by name: no request leads to another path)
        there = {f.relative_to(OUT).as_posix(): f for f in OUT.rglob("*") if f.is_file()}
        found = there.get(name + ".gz") or there.get(name)
        packed = found and found.suffix == ".gz"
        body = found.read_bytes() if found else b""
        self.send_response(200 if found else 404)
        if found:
            self.send_header("Content-Type", TYPES[pathlib.Path(name).suffix])
            if packed:
                self.send_header("Content-Encoding", "gzip")
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Cache-Control", "max-age=31536000, immutable" if found and name != "index.html" else "no-store")
        self.end_headers()
        self.wfile.write(body)


if __name__ == "__main__":
    args = sys.argv[1:]
    if "--serve-only" not in args:
        build("release" if "--fast" in args else "web")
    if "--serve" in args or "--serve-only" in args:
        port = next((int(a) for a in args if a.isdigit()), 8970)
        print(f"http://127.0.0.1:{port}", flush=True)
        http.server.ThreadingHTTPServer(("127.0.0.1", port), Handler).serve_forever()
