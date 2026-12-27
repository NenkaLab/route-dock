"""Cuts the app's fonts for the browser into target/web-fonts: python web/fonts.py (build.py runs it). Needs fonttools.

base-*.ttf, the letters of the app's own texts, go into the wasm. The rest is in pieces the page fetches when a text
needs one; pieces.txt says which letters are where.

Every weight is a font of its own: GPUI draws a variable font in its default weight only in a browser.
"""

import concurrent.futures
import hashlib
import io
import pathlib
import shutil

ROOT = pathlib.Path(__file__).resolve().parents[3]
OUT = ROOT / "native" / "ui" / "target" / "web-fonts"
PRETENDARD = ROOT / "fonts" / "PretendardVariable.ttf"
MONO = ROOT / "fonts" / "JetBrainsMono.ttf"
# (a bold letter outside the base is drawn from the 500 piece)
BASE_WEIGHTS = (400, 500, 700)
PIECE_WEIGHTS = (400, 500)
PIECE_LETTERS = 1200


def texts():
    return sorted([*(ROOT / "locales").glob("*.json"), *(ROOT / "locales" / "help").glob("*.md")])


def base_letters():
    letters = set(range(0x20, 0x7F)) | set(range(0xA0, 0x180)) | set(range(0x2010, 0x2027)) | set(range(0x3131, 0x3164))
    for f in texts():
        letters |= set(map(ord, f.read_text("utf-8")))
    return letters


def common_hangul():
    """The 2350 syllables of KS X 1001, which nearly all Korean text keeps to."""
    return {ord(bytes((a, b)).decode("euc-kr")) for a in range(0xB0, 0xC9) for b in range(0xA1, 0xFF)}


def subset(data, letters):
    from fontTools import subset as s

    options = s.Options()
    options.layout_features += ["tnum"]
    options.hinting = False
    options.notdef_outline = True
    font = s.load_font(io.BytesIO(data), options)
    cut = s.Subsetter(options)
    cut.populate(unicodes=letters)
    cut.subset(font)
    out = io.BytesIO()
    font.save(out)
    return out.getvalue()


def cut_weight(path, weight, wanted):
    """{name: font} of `path` at one weight, for the {name: letters} wanted."""
    from fontTools.ttLib import TTFont
    from fontTools.varLib import instancer

    font = instancer.instantiateVariableFont(TTFont(path), {"wght": weight})
    whole = io.BytesIO()
    font.save(whole)
    return {name: subset(whole.getvalue(), letters) for name, letters in wanted.items()}


def make():
    from fontTools.ttLib import TTFont

    stamp = hashlib.sha256()
    for f in (pathlib.Path(__file__), PRETENDARD, MONO, *texts()):
        stamp.update(f.read_bytes())
    if (OUT / "stamp").is_file() and (OUT / "stamp").read_text() == stamp.hexdigest():
        return
    shutil.rmtree(OUT, ignore_errors=True)
    (OUT / "pieces").mkdir(parents=True)

    has = set(TTFont(PRETENDARD).getBestCmap())
    base = base_letters() & has
    common = (common_hangul() & has) - base
    rest = sorted(has - base - common)
    pieces = [rest[i : i + PIECE_LETTERS] for i in range(0, len(rest), PIECE_LETTERS)]
    named = {"common": common, **{str(i): p for i, p in enumerate(pieces)}}

    with concurrent.futures.ProcessPoolExecutor(4) as pool:
        jobs = {
            w: pool.submit(cut_weight, PRETENDARD, w, {"base": base, **(named if w in PIECE_WEIGHTS else {})})
            for w in BASE_WEIGHTS
        }
        mono = pool.submit(cut_weight, MONO, 400, {"base": base_letters()})
        (OUT / "base-mono.ttf").write_bytes(mono.result()["base"])
        done = {w: j.result() for w, j in jobs.items()}

    files = {}
    for w, fonts in done.items():
        for name, data in fonts.items():
            if name == "base":
                (OUT / f"base-{w}.ttf").write_bytes(data)
            else:
                file = f"pretendard-{name}-{w}.{hashlib.sha256(data).hexdigest()[:8]}.ttf"
                (OUT / "pieces" / file).write_bytes(data)
                files.setdefault(name, []).append(file)
    # Line 1: the base's letters. Line 2: the common ones, then a line for each other piece, by its last letter
    # (what is up to there and in neither of the first two): <letters or last letter, hex> TAB <files>
    lines = ["".join(map(chr, sorted(x for x in base if x > 0x20))), "".join(map(chr, sorted(common))) + "\t" + " ".join(files["common"])]
    lines += [f"{p[-1]:x}\t{' '.join(files[str(i)])}" for i, p in enumerate(pieces)]
    (OUT / "pieces.txt").write_text("\n".join(lines) + "\n", "utf-8", newline="\n")
    (OUT / "stamp").write_text(stamp.hexdigest())


if __name__ == "__main__":
    make()
