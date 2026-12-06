#!/usr/bin/env python3
"""Independent check of the cleaner, using tools we did not write.

For every file in tests/fixtures:
  1. cleans it with the `valija` CLI (`valija limpiar`);
  2. searches the cleaned bytes (and every file inside zips) for the identifying
     strings planted by make-fixtures.py, in UTF-8, Latin-1 and UTF-16;
  3. asks exiftool for any identifying tag;
  4. checks the cleaned file still opens (ffmpeg / LibreOffice / python libs / PDF rasteriser)
     and that image pixels are identical to the original.

Usage: python3 scripts/verify.py [path/to/valija]
Exit code 0 only if every check passes.
"""
import io
import json
import os
import shutil
import subprocess
import sys
import tempfile
import zipfile

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), ".."))
FIX = os.path.join(ROOT, "tests", "fixtures")
CLI = sys.argv[1] if len(sys.argv) > 1 else os.path.join(ROOT, "target", "debug", "valija")

SECRETS = [
    "María", "Pérez", "mperez", "ACME", "SN-4815162342", "Cuenca", "Diario El Ejemplo",
    "Jefe de Redaccion", "HP-Redaccion", "2026:11:28", "2026-11-28", "Informe confidencial",
    "Entrevista con la fuente", "Recorder Pro", "CameraApp", "Captura del chat", "seed 1234",
    "Grabado en la oficina", "Presupuesto", "Borrador 3", "Carta a la fiscal", "Sent from my phone",
    "ScreenGrabber", "Writer 7.1", "00A1B2C3", "00D4E5F6", "-079.0045", "-02.8973",
]
BAD_TAG_WORDS = [
    "GPS", "Make", "Model", "Serial", "Artist", "Author", "Creator", "LastModifiedBy", "Company",
    "Manager", "DateTimeOriginal", "OwnerName", "Comment", "City", "Software", "Location",
]
IGNORED_TAGS = {"ExifTool:", "System:", "File:", "Composite:"}


def encodings(s):
    yield s.encode("utf-8")
    try:
        yield s.encode("latin-1")
    except UnicodeEncodeError:
        pass
    yield s.encode("utf-16-be")
    yield s.encode("utf-16-le")


def blobs(path):
    data = open(path, "rb").read()
    yield path, data
    if data[:4] == b"PK\x03\x04":
        with zipfile.ZipFile(io.BytesIO(data)) as z:
            for n in z.namelist():
                yield f"{path}!{n}", z.read(n)
                yield f"{path}!{n} (name)", n.encode()


def leaks(path):
    found = []
    for where, data in blobs(path):
        for s in SECRETS:
            if any(e in data for e in encodings(s)):
                found.append(f"{s!r} in {os.path.basename(where)}")
    return found


def exif_leaks(path):
    out = subprocess.run(["exiftool", "-j", "-a", "-G1", "-ee", path], capture_output=True, text=True)
    tags = json.loads(out.stdout or "[{}]")[0]
    bad = []
    for k, v in tags.items():
        if any(k.startswith(p) for p in IGNORED_TAGS) or k == "SourceFile":
            continue
        name = k.split(":")[-1]
        if any(w.lower() in name.lower() for w in BAD_TAG_WORDS):
            if name in ("ZipCompression",) or (name == "CreateDate" and str(v).startswith("0000")):
                continue
            bad.append(f"{k}={v}")
        if k.endswith("CreateDate") or k.endswith("ModifyDate"):
            if not (str(v).startswith("0000") or str(v).startswith("1980:01:01") or str(v).startswith("1904")):
                bad.append(f"{k}={v}")
    return bad


def opens(src, dst):
    ext = dst.rsplit(".", 1)[-1].lower()
    if ext in ("jpg", "png", "webp", "gif"):
        from PIL import Image, ImageSequence
        a = [f.convert("RGBA").tobytes() for f in ImageSequence.Iterator(Image.open(src))]
        b = [f.convert("RGBA").tobytes() for f in ImageSequence.Iterator(Image.open(dst))]
        return None if a == b else "pixels changed"
    if ext in ("mp4", "mov", "m4a", "mp3"):
        r = subprocess.run(["ffmpeg", "-v", "error", "-i", dst, "-f", "null", "-"], capture_output=True, text=True)
        return r.stderr.strip() or None
    if ext == "pdf":
        tmp = tempfile.mkdtemp()
        if shutil.which("pdftoppm"):
            r = subprocess.run(["pdftoppm", "-png", dst, f"{tmp}/p"], capture_output=True, text=True)
        else:
            r = subprocess.run(["sips", "-s", "format", "png", dst, "--out", f"{tmp}/p.png"], capture_output=True, text=True)
        ok = r.returncode == 0 and os.listdir(tmp)
        shutil.rmtree(tmp)
        return None if ok else f"PDF does not render: {r.stderr.strip()}"
    if ext == "docx":
        import docx
        docx.Document(dst)
    if ext == "xlsx":
        import openpyxl
        wb = openpyxl.load_workbook(dst)
        if wb.active["B1"].value != 1234:
            return "cell value lost"
    if ext == "pptx":
        import pptx
        pptx.Presentation(dst)
    if ext in ("docx", "xlsx", "pptx", "odt") and shutil.which("soffice"):
        tmp = tempfile.mkdtemp()
        r = subprocess.run(["soffice", "--headless", "--convert-to", "pdf", "--outdir", tmp, dst],
                           capture_output=True, text=True, timeout=180)
        ok = any(n.endswith(".pdf") for n in os.listdir(tmp))
        shutil.rmtree(tmp)
        if not ok:
            return f"LibreOffice cannot open it: {r.stderr.strip()[:200]}"
    return None


def main():
    out = tempfile.mkdtemp()
    failures = 0
    for name in sorted(os.listdir(FIX)):
        src = os.path.join(FIX, name)
        if not os.path.isfile(src) or name.startswith("."):
            continue
        before = leaks(src)
        r = subprocess.run([CLI, "limpiar", "--json", "-o", out, src], capture_output=True, text=True)
        stem, ext = name.rsplit(".", 1)
        dst = os.path.join(out, f"{stem}.limpio.{ext}")
        problems = []
        if r.returncode != 0 or not os.path.exists(dst):
            problems.append(f"clean failed: {r.stderr.strip()}")
        else:
            problems += [f"leak {x}" for x in leaks(dst)]
            problems += [f"exiftool {x}" for x in exif_leaks(dst)]
            try:
                e = opens(src, dst)
            except Exception as ex:  # noqa: BLE001
                e = f"{type(ex).__name__}: {ex}"
            if e:
                problems.append(f"broken: {e}")
        status = "OK  " if not problems else "FAIL"
        print(f"{status} {name:22} planted secrets found before: {len(before):2}  after: {len([p for p in problems if p.startswith('leak')])}")
        for p in problems:
            print(f"     - {p}")
        failures += bool(problems)
    shutil.rmtree(out)
    print("\nall checks passed" if failures == 0 else f"\n{failures} file(s) failed")
    sys.exit(1 if failures else 0)


if __name__ == "__main__":
    main()
