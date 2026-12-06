# Valija

**From source to newsroom: no servers, no accounts, no traces.**

*[Español](README.md)*

Valija is a desktop app with two modes:

- **Receive**: a newsroom, NGO or an institution's whistleblowing channel creates its mailbox with one click. The mailbox is a Tor onion service that lives on its own computer. There is no server to rent or maintain.
- **Send**: a source pastes the mailbox address, checks it is the real one and sends documents. Valija checks their computer, cleans the files, encrypts them and sends them over Tor. The source gets a 7-word codename to read replies, without creating any account.


## Why

Sources are rarely exposed by encryption. They are exposed by everything around the submission: the work computer, file metadata, a folder that syncs itself to the cloud, a fake mailbox posing as the outlet. And the tools that protect well, like SecureDrop or GlobaLeaks, need servers a small newsroom cannot run.

## How it works

**The newsroom**
1. Open Valija → "I want to receive documents" → enter the name sources will see and a passphrase.
2. Click "Publish the mailbox". In a minute or two you get an `.onion` **address** and an 8-word **verification code**.
3. Publish both on your website and social media.
4. Submissions appear in the inbox. Unlock them with your passphrase, save them to a folder and, if you want, reply.

**The source**
1. Open Valija → "I want to send documents" → paste the address.
2. Compare the verification code with the one the outlet published. If it differs, send nothing.
3. Valija checks the computer: it warns if a company manages it or if the file is in a cloud folder.
4. Choose files. Valija removes hidden data (GPS, author, device, PDF and Office history) and can rename them "archivo-1", "archivo-2"…
5. Click "Seal and send" and write down your **codename**. Use it later to read replies, from any computer with Valija.


| Home | Send | Newsroom mailbox |
|---|---|---|
| ![Home](docs/screenshots/es-1-inicio.png) | ![Send](docs/screenshots/es-2-enviar.png) | ![Mailbox](docs/screenshots/es-3-buzon.png) |
| Checking the code | Codename after sending | |
| ![Code](docs/screenshots/es-4-codigo.png) | ![Codename](docs/screenshots/es-5-frase.png) | |

Screenshots show the Spanish interface; switch to English with the ES/EN control.

## Inside

| | |
|---|---|
| Network | Built-in Tor ([Arti](https://gitlab.torproject.org/tpo/core/arti) 0.49, Rust). The mailbox is a v3 onion service. |
| Encryption | [age](https://age-encryption.org) to a **hybrid post-quantum** recipient (ML-KEM-768 + X25519). Also on the mailbox's disk. |
| Size | Packages padded to fixed sizes (64 KiB × 4ᵏ) and exact-size frames on the wire. |
| Cleaning | [Sin Rastro](https://github.com/Emilio2003s/sinrastro): metadata in JPEG, PNG, WebP, GIF, PDF, Office, OpenDocument, MP4, MOV, M4A and MP3. |
| Codename | 7 words from the Spanish BIP-39 list (77 bits) → Argon2id → reply key. |
| Verification | 8 words (88 bits) derived from the onion address and the mailbox key. |

What it protects against and what it does not, in plain words: **[THREAT-MODEL.md](THREAT-MODEL.md)**.

## Status

Phase-1 prototype for [#cryptograFREE](https://cryptografree.org/). Working and tested:

- onion mailbox, sending and replies over the **real Tor network** (`scripts/tor-e2e.sh`)
- sending stops if the verification code does not match
- cleaning checked with exiftool (`scripts/local-e2e.sh`)
- warnings for managed computers and cloud folders
- desktop app in Spanish and English

Plan to the MVP (10 Feb 2027): relays for mailboxes that cannot stay online, Snowflake and obfs4 bridges, "suitcase mode" (steganography), trace wiping, randomly delayed sending, a Tor Browser page and a reproducible bootable USB.

## Build

Needs Rust (version pinned in `rust-toolchain.toml`) and Node 22. Valija uses the Sin Rastro core: clone both repositories side by side.

```bash
git clone https://github.com/Emilio2003s/sinrastro
git clone https://github.com/Emilio2003s/valija
cd valija
cargo test -p valija-core -p valija-net -p valija-cli
cargo build -p valija-cli                  # both test scripts use it
scripts/local-e2e.sh                       # no Tor, seconds
scripts/tor-e2e.sh                         # over the real Tor network, a few minutes
cd app && npm ci && npx tauri build        # desktop app
```

Command-line tool (the commands are in Spanish, like the default interface):

```bash
valija buzon crear --dir my-mailbox --nombre "Example Newsroom"   # create a mailbox
valija buzon abrir --dir my-mailbox          # prints DIRECCION (address) and CODIGO (code)
valija enviar --a <address.onion> --codigo <code> --nombres-neutros report.pdf photo.jpg
valija respuestas --a <address.onion>        # asks for the codename without echoing it
valija buzon leer --dir my-mailbox --salida received
valija buzon responder --dir my-mailbox --id <submission> --texto-archivo reply.txt
```

- Without `--codigo`, `enviar` shows the mailbox code and asks you to confirm it by typing «si».
- Formats that cannot be cleaned (HEIC, TIFF, ZIP, plain text…) are not sent without `--forzar`, because they may carry a location or an author.
- To keep the message or the codename out of your shell history, pass them through a file or standard input: `--mensaje-archivo -`, `--frase-archivo -`.
- A mailbox accepts up to 2 GiB in total and keeps 1 GiB of the disk free; change it with `quota_mib` and `reserve_mib` in its `config.json`. `valija buzon borrar-respuestas --dir my-mailbox --dias 30` deletes old replies.

## License

MIT or Apache-2.0, at your option. See [NOTICE.md](NOTICE.md).
