<div align="center">

<img src="docs/brand/valija-icon.png" width="112" alt="" />

# Valija

**Get documents from a source to a journalist safely, with no server, no account and no trace.**

One desktop app cleans the hidden data out of your files, seals them with post-quantum encryption and delivers them over Tor.

[Español](README.es.md) · [Who it's for](#who-its-for) · [How it works](#how-it-works) · [Threat model](THREAT-MODEL.md) · [Build](#build-and-verify)

![Rust](https://img.shields.io/badge/Rust-2024-b7410e) ![Tor](https://img.shields.io/badge/network-Tor%20(Arti)-7d4698) ![Encryption](https://img.shields.io/badge/encryption-ML--KEM--768%20%2B%20X25519-2f6fd0) ![License](https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-3c873a) ![Platforms](https://img.shields.io/badge/desktop-macOS%20·%20Windows%20·%20Linux-555)

<img src="docs/screenshots/en-1-home.png" width="760" alt="Valija's home screen: send documents, receive documents, clean a file" />

</div>

---

## The problem

Sources rarely get caught because someone broke the encryption. What gives them away is everything around it:

- the **GPS coordinates** inside the photo, the **author's name** inside the Word file, the **earlier versions** hidden in the PDF
- the **work laptop** that the employer manages
- the folder that **syncs itself to the cloud**
- a **fake mailbox** that pretends to be the newspaper
- a newsroom that **can't afford** to run SecureDrop's dedicated servers, so the tip arrives by email or WhatsApp

Valija closes those gaps in one app that a non-technical person can use in five minutes.

## What it does

| | |
|---|---|
| 🧹 **Clean** | Shows in plain words what a file says about you (*where*, *who*, *which device*, *when*) and removes it without damaging the file. Covers faces in photos with solid blocks, then checks the copy again. Works offline, for anyone, even if you never send anything. |
| ✉️ **Send** | The source pastes the newsroom's address and checks an 8-word verification code. Valija checks the computer, cleans every file, pads and encrypts the package and delivers it over Tor. The source gets a 7-word codename to read replies later. No account, no email, no phone number. |
| 📮 **Receive** | A newsroom, NGO or whistleblowing channel creates its mailbox with one click. The mailbox is a Tor onion service that runs **on its own computer**, so there is nothing to rent and nothing to administer. Submissions stay encrypted on disk until someone unlocks them with the passphrase. |

## Who it's for

| Who | What Valija gives them |
|---|---|
| **Small and local newsrooms** | A secure tip line without servers, sysadmins or monthly fees. Put an address and a code on your website, open the app, and you are receiving. |
| **Sources and whistleblowers** | A way to hand over documents that doesn't reveal who you are, whether through the file's metadata, your network or an account. |
| **NGOs and human-rights defenders** | A channel for testimony, photos and evidence from people at risk. Strip location and faces from the material before you publish it. |
| **Organisations that must run an anonymous reporting channel** (EU Whistleblower Directive 2019/1937, Spain's Ley 2/2023) | A free, open-source internal channel that accepts anonymous reports and lets you answer the reporter without ever learning who they are. |
| **Lawyers and investigators** | Clean case files before sharing them, and receive documents from clients over a channel that leaves no trail. |
| **Anyone** | Before you post a photo or send a document, see what it gives away and save a clean copy. |

### Use cases

- **A municipal employee finds proof of a rigged tender.** They photograph the document and send it from their personal laptop. Valija removes the phone model and the office's GPS position and warns that their Downloads folder syncs to iCloud. It then delivers the photo over Tor. The newsroom replies with questions, which the employee reads with their codename.
- **A regional newspaper has no IT staff.** A journalist opens Valija on a spare laptop and presses **Publish the mailbox**. The address and the 8-word code go on the paper's "Send us a tip" page.
- **A human-rights NGO receives videos of police violence.** Before publishing, it removes the device data and covers bystanders' faces in the stills.
- **A company with 50 or more employees must run an anonymous reporting channel.** Instead of paying for a SaaS platform, it runs Valija's mailbox on a dedicated machine.
- **An activist is about to post a protest photo.** Valija shows that the photo still carries the street's coordinates and the phone's serial number, and saves a clean copy.

## How it works

```
 SOURCE'S COMPUTER                                         NEWSROOM'S COMPUTER
 ┌──────────────────────────────┐                          ┌──────────────────────────┐
 │ 1. Check: managed by an      │                          │ Mailbox = Tor onion      │
 │    employer? cloud folder?   │                          │ service, run by the app  │
 │ 2. Clean: GPS, author,       │     Tor (onion service,  │                          │
 │    device, edit history      │     no exit node)        │ Stored encrypted on disk │
 │ 3. Pack + pad to fixed size  │ ───────────────────────▶ │ until unlocked with the  │
 │ 4. Encrypt: age, hybrid      │                          │ newsroom's passphrase    │
 │    ML-KEM-768 + X25519       │ ◀─────────────────────── │                          │
 │ 5. Keep a 7-word codename    │   replies, read with     │ Reply to each submission │
 └──────────────────────────────┘   the codename           └──────────────────────────┘
```

1. **The newsroom publishes two things**: a `.onion` address and an 8-word verification code derived from the mailbox's keys. The code defeats a fake mailbox: if it doesn't match the one on the newspaper's website, Valija refuses to send.
2. **Valija checks the source's computer.** It warns if the computer is enrolled in device management (MDM on macOS, a domain or Entra ID join on Windows). It also warns if a file sits in a folder that syncs to iCloud, OneDrive, Google Drive, Dropbox, Nextcloud or MEGA.
3. **Every file is cleaned** by Valija's own engine and inspected again. Files it cannot clean (HEIC, TIFF, ZIP, plain text…) are only sent if the source explicitly confirms.
4. **The package is padded** to fixed sizes (64 KiB × 4ᵏ), so its size says little about its contents. It is then **encrypted** with [age](https://age-encryption.org) to a hybrid post-quantum recipient (ML-KEM-768 + X25519).
5. **It travels over Tor** with [Arti](https://gitlab.torproject.org/tpo/core/arti), the Tor Project's implementation in Rust, built into the app. There is nothing else to install.
6. **The source keeps a codename**: 7 words (77 bits), stretched with Argon2id. It is the only way to read the newsroom's replies, from any computer with Valija.

## Clean: see what your files say about you

<img src="docs/screenshots/en-2-clean.png" width="760" alt="Valija lists the location, device and dates inside a photo and crosses them out after cleaning" />

| Kind | Formats | What it removes |
|---|---|---|
| Photos | JPEG, PNG, WebP, GIF | EXIF (GPS, camera, serial number, dates), XMP, IPTC, comments, embedded thumbnails and data appended after the image. Pixels stay identical. |
| Documents | PDF | Author, software, dates, XMP, IDs, **earlier versions** (incremental updates), attachments, JavaScript, annotation authors and the EXIF of photos inside. Encrypted PDFs are refused. |
| Office and LibreOffice | DOCX, XLSX, PPTX, ODT, ODS, ODP | Author, last editor, company, template, printer, file paths, comment and tracked-change authors, **deleted text kept by change tracking**, macros, custom data and the pictures inside. |
| Video and audio | MP4, MOV, M4A, MP3 | Location, device, software, dates, telemetry tracks (GPS from action cameras and drones), vendor data and ID3/APE tags. Nothing is re-encoded. |

**Cover faces and areas.** A face detector ([YuNet](https://github.com/opencv/opencv_zoo)) runs inside the app and finds the faces. You choose which ones to cover, or drag over a number plate or a name. Valija paints solid blocks, because blur and pixelation can sometimes be reversed.

<img src="docs/screenshots/en-3-faces.png" width="620" alt="The face editor with the faces in a group photo covered by black blocks" />

Cleaning also comes in two other forms:

- a **browser extension** that cleans photos and documents the moment you upload them to any website
- a **command line** (`valija revisar` / `valija limpiar`) for newsrooms that process files in bulk

## Send and receive

| Check that the mailbox is the real one | Keep your codename | The newsroom's inbox |
|---|---|---|
| ![The 8-word verification code](docs/screenshots/es-4-codigo.png) | ![The codename after sending](docs/screenshots/es-5-frase.png) | ![The newsroom's mailbox](docs/screenshots/es-3-buzon.png) |

## How it compares

|  | Valija | SecureDrop | GlobaLeaks | OnionShare | Signal / email |
|---|:-:|:-:|:-:|:-:|:-:|
| No server to run or rent | ✅ | ❌ dedicated hardware | ❌ server on 24/7 | ✅ | ⚠️ someone else's |
| Source needs no account or phone number | ✅ | ✅ | ✅ | ✅ | ❌ |
| Travels over Tor | ✅ built in | ✅ | ✅ | ✅ | ❌ |
| Two-way replies without an account | ✅ codename | ✅ | ✅ | ⚠️ chat, both online | ❌ |
| Cleans metadata on the source's side | ✅ | ⚠️ newsroom side | ❌ | ❌ | ❌ |
| Covers faces in photos | ✅ | ❌ | ❌ | ❌ | ⚠️ by hand |
| Warns about a managed computer or a cloud folder | ✅ | ❌ | ❌ | ❌ | ❌ |
| Detects an impostor mailbox | ✅ 8-word code | ⚠️ fingerprint, by hand | ❌ | ❌ | ⚠️ safety numbers |
| Post-quantum encryption | ✅ | ❌ | ❌ | ❌ | ✅ Signal |
| Receives while the newsroom's computer is off | ❌ *(relays planned)* | ✅ | ✅ | ❌ | ✅ |

SecureDrop and GlobaLeaks are mature, audited systems, and they remain the right choice for large newsrooms that can run them. Valija is for everyone else.

## Honest limits

- **The mailbox is online only while the newsroom's app is open.** Asynchronous relays are on the roadmap.
- Valija cannot hide **what is visible** in a photo or **written** in a document, nor your writing style.
- It cannot protect a computer that **spyware already controls**.
- Onion services in Arti are younger than in C Tor. The side that needs anonymity most, the source, only uses the Tor client.
- Valija **has not been independently audited** yet.

Everything it protects and everything it doesn't, in plain language: **[THREAT-MODEL.md](THREAT-MODEL.md)**.

## Why you can trust it

- **No home-made cryptography.** It uses age, Arti, Argon2id and BIP-39 word lists: standard, reviewed pieces.
- **Tested on the real Tor network.** `scripts/tor-e2e.sh` publishes a mailbox, sends a package, replies, and checks that a wrong verification code blocks the send. CI runs it every week.
- **Cleaning is checked by tools we didn't write.** `scripts/verify.py` cleans 13 files with planted secrets. It then checks them with exiftool, ffmpeg, LibreOffice and a PDF rasteriser.
- **The extension is tested in real Chromium.** The web page receives the clean file, never the original.
- **Binaries you can verify.** GitHub Actions builds every release in the open, with SHA-256 sums and signed build-provenance attestations. On Linux, the command line, the WebAssembly engine and the extension rebuild **byte for byte** (`scripts/reproducible-build.sh`).
- **The window has no network access.** Its content security policy blocks every outside connection. All traffic goes through Arti, in Rust.

## Build and verify

Requires Rust (version pinned in `rust-toolchain.toml`) and Node 22.

```bash
git clone https://github.com/Emilio2003s/valija && cd valija
cargo test --workspace                     # every crate
cargo build -p valija-cli
scripts/local-e2e.sh                       # send, read and reply without Tor, in seconds
scripts/tor-e2e.sh                         # the same over the real Tor network, a few minutes
cd app && npm ci && npx tauri build        # desktop app
```

Command line:

```bash
valija revisar photo.jpg                   # what a file reveals (alias: inspect)
valija limpiar photo.jpg letter.docx       # writes photo.limpio.jpg and letter.limpio.docx (alias: clean)
valija buzon crear --dir my-box --nombre "Example Newsroom"
valija buzon abrir --dir my-box            # prints the ADDRESS and the CODE
valija enviar --a <address.onion> --codigo <code> --nombres-neutros report.pdf
valija respuestas --a <address.onion>      # asks for the codename without showing it
valija buzon leer --dir my-box --salida received
```

Browser extension: run `cargo install wasm-bindgen-cli --version 0.2.130 --locked && scripts/build-wasm.sh`, then load `extension/` as an unpacked extension.

```
crates/clean       cleaning engine: detects the format, reports, removes, checks again
crates/clean-wasm  the same engine as WebAssembly, for the extension
crates/core        packing, padding, encryption, codenames and the mailbox on disk
crates/net         Tor (Arti) and the mailbox's HTTP over the onion service
crates/cli         the valija command
app/               desktop app (Tauri 2 + React), with YuNet on ONNX Runtime Web
extension/         browser extension (Manifest V3)
scripts/           end-to-end tests, independent verification, reproducible build
```

## Roadmap

- Relays, so a mailbox can receive while the newsroom's computer is off
- Snowflake and obfs4 bridges for countries that block Tor
- A random delay before sending, so the timing doesn't match a work shift
- A page for Tor Browser, so a source can send without installing anything
- A reproducible bootable USB
- Usability tests with journalists in Ecuador

## Contributing

Bug reports, translations and security reviews are very welcome. To report a vulnerability, open a private security advisory on GitHub instead of a public issue.

If Valija could help someone you know, **star the repository and share it**. That is how newsrooms and sources find it.

## License

At your option, [MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE). Third-party material is listed in [NOTICE.md](NOTICE.md).

Submitted to [#cryptograFREE](https://cryptografree.org/) 2027 (RootedCON + Criptored).
