"""Builds the window for a browser into target/web, gzipped: python web/build.py [--fast] [--serve [port]]

--fast skips the slow size optimisation. --serve then shows it on http://127.0.0.1:<port> (8970). The first build
installs what it needs: Rust's wasm32-unknown-unknown and, into target/tools, wasm-bindgen. Needs fonttools (fonts.py).
"""

import gzip
import hashlib
import http.server
import json
import pathlib
import shutil
import subprocess
import sys
import tomllib

import fonts

UI = pathlib.Path(__file__).resolve().parent.parent
OUT = UI / "target" / "web"
LOCALES = UI / "target" / "web-locales"
TARGET = "wasm32-unknown-unknown"
TYPES = {".html": "text/html; charset=utf-8", ".js": "text/javascript", ".wasm": "application/wasm", ".ttf": "font/ttf", ".json": "application/json"}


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


def build(profile):
    bindgen = tools()
    fonts.make()
    names = locales()
    subprocess.run(["cargo", "build", "--target", TARGET, "--profile", profile, "--bin", "routedock-ui"], cwd=UI, check=True)
    shutil.rmtree(OUT, ignore_errors=True)
    wasm = UI / "target" / TARGET / profile / "routedock-ui.wasm"
    subprocess.run([bindgen, str(wasm), "--target", "web", "--no-typescript", "--out-dir", str(OUT)], check=True)
    files = {"languages": names, "size": (OUT / "routedock-ui_bg.wasm").stat().st_size}
    for kind, name in (("wasm", "routedock-ui_bg.wasm"), ("js", "routedock-ui.js")):
        files[kind] = hashed(name, (OUT / name).read_bytes())
        (OUT / name).rename(OUT / files[kind])
    page = (UI / "web" / "index.html").read_text("utf-8").replace("%FILES%", json.dumps(files))
    page = page.replace("%ICON%", (UI.parents[1] / "icon.svg").read_text("utf-8").replace("<svg", '<svg aria-hidden="true"', 1))
    (OUT / "index.html").write_text(page, "utf-8", newline="\n")
    shutil.copytree(fonts.OUT / "pieces", OUT / "fonts")
    shutil.copytree(LOCALES / "lang", OUT / "lang")
    for f in [f for f in OUT.rglob("*") if f.is_file()]:
        data = f.read_bytes()
        # (no time in it: an update leaves a file that is the same)
        packed = gzip.compress(data, 9, mtime=0)
        f.with_name(f.name + ".gz").write_bytes(packed)
        f.unlink()
        if f.parent == OUT:
            print(f"{f.name}: {len(data) / 1e6:.2f} MB, gzip {len(packed) / 1e6:.2f} MB")


class Handler(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def do_GET(self):
        name = self.path.split("?")[0].lstrip("/") or "index.html"
        # (only what is there, by name: no request leads to another path)
        found = next((f for f in OUT.rglob("*.gz") if f.relative_to(OUT).as_posix() == name + ".gz"), None)
        body = found.read_bytes() if found else b""
        self.send_response(200 if found else 404)
        if found:
            self.send_header("Content-Type", TYPES[found.with_suffix("").suffix])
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
