#!/usr/bin/env python3
"""Builds the test corpus in tests/fixtures: one file per format, full of the
metadata real devices and programs leave behind (fictitious person and place).

Needs: Pillow, openpyxl, python-docx, python-pptx, exiftool, ffmpeg.
Run from the repository root:  python3 scripts/make-fixtures.py
"""
import io
import os
import shutil
import subprocess
import sys
import zipfile

from PIL import Image, PngImagePlugin

OUT = os.path.join(os.path.dirname(__file__), "..", "tests", "fixtures")
PERSON = "María Pérez"
LAT, LON = -2.89733, -79.00452  # a public square
EXIF_ARGS = [
    f"-GPSLatitude={abs(LAT)}", "-GPSLatitudeRef=S",
    f"-GPSLongitude={abs(LON)}", "-GPSLongitudeRef=W",
    "-GPSAltitude=2560",
    "-Make=ACME Phones", "-Model=ACME X100 Pro",
    "-BodySerialNumber=SN-4815162342",
    f"-Artist={PERSON}", f"-OwnerName={PERSON}",
    "-DateTimeOriginal=2026:11:28 18:42:07", "-Software=CameraApp 4.2",
    f"-XMP-dc:Creator={PERSON}", "-XMP-photoshop:City=Cuenca",
]


def run(*cmd):
    subprocess.run(cmd, check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def exiftool(path, *args):
    run("exiftool", "-overwrite_original", "-m", *args, path)


def picture(w=96, h=64):
    img = Image.new("RGB", (w, h))
    px = img.load()
    for y in range(h):
        for x in range(w):
            px[x, y] = (x * 255 // w, y * 255 // h, (x * y) % 256)
    return img


def jpeg():
    p = f"{OUT}/photo.jpg"
    picture().save(p, quality=90)
    exiftool(p, *EXIF_ARGS, "-Orientation#=6", "-Comment=Sent from my phone")
    # Motion-photo style trailer: a fake video appended after the end of the image.
    with open(p, "ab") as f:
        f.write(b"\x00\x00\x00\x18ftypmp42" + b"\x00" * 64)


def png():
    p = f"{OUT}/screenshot.png"
    info = PngImagePlugin.PngInfo()
    info.add_text("Author", PERSON)
    info.add_text("Software", "ScreenGrabber 2.0")
    info.add_text("parameters", "a portrait of a person, steps 30, seed 1234")
    info.add_itxt("Comment", "Captura del chat con la fuente", zip=True)
    picture().save(p, pnginfo=info)
    exiftool(p, *EXIF_ARGS)


def webp():
    p = f"{OUT}/image.webp"
    picture().save(p, lossless=True)
    exiftool(p, *EXIF_ARGS)


def gif():
    p = f"{OUT}/animation.gif"
    frames = [picture(), picture().transpose(Image.FLIP_LEFT_RIGHT)]
    frames[0].save(p, save_all=True, append_images=frames[1:], loop=0, duration=200,
                   comment=f"Made by {PERSON}".encode())
    exiftool(p, f"-XMP-dc:Creator={PERSON}")


def pdf():
    p = f"{OUT}/document.pdf"
    picture().save(p)
    # exiftool appends an incremental update: the original version stays inside the file.
    exiftool(p, f"-PDF:Author={PERSON}", "-PDF:Title=Informe confidencial",
             "-PDF:Creator=Writer 7.1", f"-XMP-dc:Creator={PERSON}")


def docx():
    from docx import Document
    p = f"{OUT}/letter.docx"
    d = Document()
    d.add_paragraph("Carta de prueba.")
    d.add_picture(f"{OUT}/photo.jpg")
    cp = d.core_properties
    cp.author = PERSON
    cp.last_modified_by = PERSON
    cp.title = "Carta a la fiscalía"
    cp.comments = "Borrador 3"
    d.save(p)
    # Add what Word leaves behind: edit-session IDs, tracked changes, comments,
    # company name and a template path with the user name.
    patch_zip(p, {
        "word/document.xml": lambda x: x.replace(
            b"<w:p>", b'<w:p w:rsidR="00A1B2C3" w:rsidRDefault="00A1B2C3">', 1).replace(
            b"</w:body>",
            f'<w:p><w:ins w:id="1" w:author="{PERSON}" w:date="2026-11-28T10:00:00Z"><w:r><w:t>texto nuevo</w:t></w:r></w:ins></w:p></w:body>'.encode()),
        "word/settings.xml": lambda x: x.replace(
            b"</w:settings>", b'<w:rsids><w:rsidRoot w:val="00A1B2C3"/><w:rsid w:val="00D4E5F6"/></w:rsids></w:settings>'),
        "docProps/app.xml": lambda x: x.replace(
            b"</Properties>", b"<Company>Diario El Ejemplo</Company><Template>Normal.dotm</Template></Properties>"),
    }, add={
        "word/_rels/settings.xml.rels": f'<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/attachedTemplate" Target="file:///C:/Users/mperez/AppData/Roaming/Microsoft/Templates/Normal.dotm" TargetMode="External"/></Relationships>'.encode(),
        "word/people.xml": f'<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w15:people xmlns:w15="http://schemas.microsoft.com/office/word/2012/wordml"><w15:person w15:author="{PERSON}"><w15:presenceInfo w15:providerId="AD" w15:userId="mperez@example.org"/></w15:person></w15:people>'.encode(),
    })


def patch_zip(path, edits, add=None):
    src = zipfile.ZipFile(path)
    buf = io.BytesIO()
    with zipfile.ZipFile(buf, "w", zipfile.ZIP_DEFLATED) as dst:
        for info in src.infolist():
            data = src.read(info.filename)
            if info.filename in edits:
                data = edits[info.filename](data)
            dst.writestr(info, data)
        for name, data in (add or {}).items():
            dst.writestr(name, data)
    src.close()
    with open(path, "wb") as f:
        f.write(buf.getvalue())


def xlsx():
    import openpyxl
    from openpyxl.comments import Comment
    p = f"{OUT}/budget.xlsx"
    wb = openpyxl.Workbook()
    ws = wb.active
    ws["A1"] = "Total"
    ws["B1"] = 1234
    ws["B1"].comment = Comment("Revisar esta cifra", PERSON)
    wb.properties.creator = PERSON
    wb.properties.lastModifiedBy = PERSON
    wb.properties.title = "Presupuesto"
    wb.save(p)
    patch_zip(p, {"docProps/app.xml": lambda x: x.replace(
        b"</Properties>", b"<Company>Diario El Ejemplo</Company><Manager>Jefe de Redaccion</Manager></Properties>")})


def pptx():
    from pptx import Presentation
    p = f"{OUT}/slides.pptx"
    pr = Presentation()
    s = pr.slides.add_slide(pr.slide_layouts[0])
    s.shapes.title.text = "Hallazgos"
    pr.core_properties.author = PERSON
    pr.core_properties.last_modified_by = PERSON
    pr.save(p)
    patch_zip(p, {}, add={
        "ppt/commentAuthors.xml": f'<?xml version="1.0" encoding="UTF-8" standalone="yes"?><p:cmAuthorLst xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"><p:cmAuthor id="0" name="{PERSON}" initials="MP" lastIdx="1" clrIdx="0"/></p:cmAuthorLst>'.encode(),
    })


def odt():
    soffice = shutil.which("soffice")
    if not soffice:
        print("soffice not found: skipping ODT", file=sys.stderr)
        return
    tmp = f"{OUT}/_tmp"
    os.makedirs(tmp, exist_ok=True)
    run(soffice, "--headless", "--convert-to", "odt", "--outdir", tmp, f"{OUT}/letter.docx")
    shutil.move(f"{tmp}/letter.odt", f"{OUT}/letter.odt")
    shutil.rmtree(tmp)
    patch_zip(f"{OUT}/letter.odt", {
        "meta.xml": lambda x: x.replace(
            b"</office:meta>",
            f"<meta:initial-creator>{PERSON}</meta:initial-creator><dc:creator>{PERSON}</dc:creator></office:meta>".encode()),
        "settings.xml": lambda x: x.replace(
            b"</config:config-item-set>",
            b'<config:config-item config:name="PrinterName" config:type="string">HP-Redaccion-2piso</config:config-item></config:config-item-set>', 1),
    })


def mp4():
    p = f"{OUT}/video.mp4"
    run("ffmpeg", "-y", "-f", "lavfi", "-i", "testsrc=duration=1:size=160x120:rate=10",
        "-f", "lavfi", "-i", "sine=duration=1", "-shortest", "-c:v", "libx264", "-c:a", "aac",
        "-metadata", f"artist={PERSON}", "-metadata", "location=-02.8973-079.0045/",
        "-metadata", "creation_time=2026-11-28T18:42:07Z", "-movflags", "+faststart", p)
    p2 = f"{OUT}/video.mov"
    run("ffmpeg", "-y", "-i", p, "-c", "copy", "-movflags", "use_metadata_tags",
        "-metadata", "com.apple.quicktime.make=ACME Phones",
        "-metadata", "com.apple.quicktime.model=ACME X100 Pro",
        "-metadata", "com.apple.quicktime.location.ISO6709=-02.8973-079.0045+2560.000/",
        "-metadata", "com.apple.quicktime.software=17.1", p2)


def audio():
    p = f"{OUT}/voice-note.m4a"
    run("ffmpeg", "-y", "-f", "lavfi", "-i", "sine=duration=1", "-c:a", "aac",
        "-metadata", f"artist={PERSON}", "-metadata", "comment=Grabado en la oficina", p)
    p = f"{OUT}/interview.mp3"
    run("ffmpeg", "-y", "-f", "lavfi", "-i", "sine=duration=1", "-c:a", "libmp3lame",
        "-metadata", f"artist={PERSON}", "-metadata", "title=Entrevista con la fuente",
        "-metadata", "encoded_by=Recorder Pro", p)


if __name__ == "__main__":
    os.makedirs(OUT, exist_ok=True)
    for make in (jpeg, png, webp, gif, pdf, docx, xlsx, pptx, odt, mp4, audio):
        make()
        print("ok", make.__name__)
