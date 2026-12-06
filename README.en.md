# Sin Rastro

**Before you share a file, see what it says about you.** · [Español](README.md)

Photos, documents and videos carry hidden data: the exact place a photo was taken, the name of whoever wrote the document, the phone model, the time, the software, earlier versions of the text, deleted comments. Sin Rastro ("without a trace") shows that data in plain language, removes it in one click, checks that it is gone, and can cover the faces in a photo. Everything happens on your own device: no server, no uploads, no account.

Built for journalists, activists, sources, lawyers, NGOs and anyone who shares sensitive files without being a security expert.

![Demo: load files, see what they reveal, cover faces and clean](docs/demo/demo.gif)

| What it reveals | Cover faces | Clean and checked |
|---|---|---|
| ![](docs/screenshots/en-2-findings.png) | ![](docs/screenshots/en-3-faces.png) | ![](docs/screenshots/en-4-clean.png) |

## What it does

- **Shows what each file gives away**, grouped as questions anyone understands: *where*, *who*, *which device*, *when*, *which software*, *hidden data*. If there are coordinates, it says so in plain words.
- **Removes it without damaging the file.** Photos are not recompressed (pixels stay identical), videos are not re-encoded, and documents still open in Word, LibreOffice or any PDF reader.
- **Checks the result.** After cleaning it analyses the copy again and only marks it *Clean* if nothing is left.
- **Covers faces and areas** (number plates, names, notifications) with solid blocks. A face detector runs on your device and you choose which boxes stay. We avoid blur and pixelation because they can sometimes be reversed.
- **Never touches the original.** It saves a new copy (`photo.clean.jpg`).

## Formats

| Kind | Formats | What it removes |
|---|---|---|
| Photos | JPEG, PNG, WebP, GIF | EXIF (GPS, camera, serial number, dates), XMP, IPTC, comments, embedded thumbnails, data appended after the image (motion photos). Keeps orientation and colour profile (if the profile carries a personal name, only its text is emptied). |
| Documents | PDF | Author, software, dates, XMP, document IDs, **earlier versions** (incremental updates), attachments (including those tied to pages and annotations), JavaScript (on open, in pages and annotations), annotation authors, page thumbnails and the EXIF of JPEG photos inside, without recompressing them. Form field names are kept. Refuses encrypted PDFs. |
| Office / LibreOffice | DOCX, XLSX, PPTX, ODT, ODS, ODP | Author, last modified by, company, template, printer, file paths, revision IDs, comment and tracked-change authors, deleted text kept by change tracking, hidden variables and custom data, macros, shared-workbook history, links to paths on your computer, and cleans the pictures inside. If a picture inside cannot be cleaned (TIFF, HEIC) it says so instead of calling the file clean. |
| Video and audio | MP4, MOV, M4A, MP3 | Location, device, software, creation dates, telemetry tracks (GPS from action cameras and drones), subtitles carrying coordinates, vendor data (Canon, XMP) at any level of the file, ID3/APE/Lyrics3 tags at the start and the end. No re-encoding. |

HEIC/AVIF are not supported yet: the app says so instead of pretending it cleaned them.

## Three ways to use it

1. **Desktop app** (Windows, macOS, Linux). Drop files on the window or press *Choose files*. Start with *Try with sample files*.
2. **Browser extension** (Chrome, Edge, Brave; Firefox in testing). Cleans every photo or document **the moment you upload it** to any website (mail, social networks, forms) and tells you what it removed. It can be switched off from its icon.
3. **Command line**, for automation and newsrooms:
   ```bash
   sinrastro inspect photo.jpg              # what it reveals
   sinrastro clean photo.jpg letter.docx    # writes photo.clean.jpg and letter.clean.docx
   sinrastro clean --json -o clean/ *.pdf
   ```
   Exits with code 1 if anything could not be cleaned, so scripts can rely on it.

## Quick guide (for non-technical people)

1. Open Sin Rastro and drop in the file you are about to share.
2. Read the summary. If it says **"This file says where it was made"**, whoever receives it can see the exact place.
3. If it is a photo with people in it, press **Cover faces and areas**. Tap a box to leave it uncovered, or drag to cover something else.
4. Press **Clean**. Wait for the **CLEAN** stamp and the *Checked* message.
5. Press **Save clean copies** and share **the copy**, not the original.

**What Sin Rastro cannot do.** It does not remove what is visible in the picture or written in the text. It does not hide your IP address when you upload, nor your camera sensor's "fingerprint". If your safety or your source's depends on it, combine it with Tor or Tails and have someone you trust check the file.

## Why you can trust it

- **No network.** The desktop app contains no networking code and its content security policy blocks every outside connection. The extension makes no requests: the engine runs as WebAssembly inside the browser.
- **One tested engine.** The same Rust core cleans in the app, the extension and the command line.
- **Independent verification.** `scripts/verify.py` cleans 13 test files with planted data and checks them **with tools we did not write**: `exiftool`; a search for the planted strings in UTF-8, Latin-1 and UTF-16 (inside ZIP members too); and it confirms each file still opens in ffmpeg, LibreOffice, python-docx, openpyxl, python-pptx and a PDF rasteriser, with image pixels unchanged.
- **End-to-end tests.** The extension is tested in real Chromium: the file the web page receives is already clean.
- **Verifiable binaries.** See below.

## Verify a download

Every release is built by GitHub Actions from a public commit. Each file is published with its SHA-256 sum and a signed build-provenance attestation:

```bash
sha256sum -c SHA256SUMS --ignore-missing
gh attestation verify Sin-Rastro_0.1.0_x64-setup.exe --repo Emilio2003s/sinrastro
```

**Reproducible build.** The command-line tool, the WebAssembly engine and the extension come out byte-for-byte identical on any Linux machine: pinned Rust version (`rust-toolchain.toml`), pinned dependencies (`Cargo.lock`, `--locked`), no absolute paths and fixed timestamps. Check it yourself:

```bash
scripts/reproducible-build.sh    # prints SHA-256 sums; compare with the published ones
```

Continuous integration builds twice in different folders and fails if a single byte differs. On macOS and Windows the linker adds its own identifiers, so we do not promise identical bytes there; for those downloads, rely on the provenance attestation.

## Build

Requirements: Rust (`rustup` installs the right version), Node 22, `wasm-bindgen-cli 0.2.130`.

```bash
cargo install wasm-bindgen-cli --version 0.2.130 --locked
scripts/build-wasm.sh                      # WebAssembly engine for the app and the extension
cargo test -p sinrastro-core -p sinrastro-cli
cargo install --path crates/cli --locked    # installs the sinrastro command
cd app && npm ci
npx tauri dev                              # desktop app in development mode
npx tauri build                            # installers
```

Extension: after `scripts/build-wasm.sh`, load the `extension/` folder as an unpacked extension (Chrome: `chrome://extensions` → Developer mode). Tests: `cd extension/test && npm ci && npx playwright install chromium && npm test`.

Independent verification (needs exiftool, ffmpeg, LibreOffice, poppler and `pip install pillow python-docx openpyxl python-pptx`):

```bash
cargo build -p sinrastro-cli && python3 scripts/verify.py
```

## Layout

```
crates/core   Rust engine: detects the format, reports and cleans
crates/cli    command-line tool
crates/wasm   the engine compiled to WebAssembly
app/          desktop app (Tauri 2 + React); YuNet face detector on ONNX Runtime Web
extension/    browser extension (Manifest V3)
scripts/      test files, independent verification and reproducible build
```

## License

At your option, [MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE). Third-party material in [NOTICE.md](NOTICE.md).

Submitted to the #cryptograFREE 2027 contest (RootedCON + Criptored).
