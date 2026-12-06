//! `valija`: send documents to a newsroom's mailbox through Tor, or run the mailbox.

mod limpiar;

use std::io::{IsTerminal, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, bail};
use clap::{Parser, Subcommand};
use valija_core::codename;
use valija_core::crypto;
use valija_core::mailbox::{self, Store};
use valija_core::pack::{self, Package, PackedFile};
use valija_core::prepare::{self, Status};
use valija_core::verify;
use valija_net::{Info, http, tor};

#[derive(Parser)]
#[command(name = "valija", version, about = "De la fuente a la redacción, por Tor, sin dejar rastro.")]
struct Cli {
    /// Where Arti keeps its state (directory consensus, onion keys). For the mailbox it
    /// defaults to <dir>/tor and is kept (it holds the onion address). For a source it
    /// defaults to a temporary folder deleted when the command ends.
    #[arg(long, global = true, env = "VALIJA_TOR_DIR")]
    tor_dir: Option<PathBuf>,
    /// For tests only: talk to a mailbox at HOST:PORT without Tor. The verification
    /// code is then optional.
    #[arg(long, global = true, hide = true)]
    sin_tor: Option<String>,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Anyone: show what files reveal about you (location, author, device, dates,
    /// hidden comments and edit history). Nothing is changed and nothing leaves the
    /// computer.
    #[command(visible_alias = "inspect")]
    Revisar {
        /// Machine-readable output.
        #[arg(long)]
        json: bool,
        #[arg(required = true)]
        files: Vec<PathBuf>,
    },
    /// Anyone: write a clean copy of each file, NAME.limpio.EXT next to it (or in
    /// --salida). The original is never touched unless --en-su-sitio. Nothing leaves
    /// the computer. Every copy is checked again after cleaning.
    #[command(visible_alias = "clean")]
    Limpiar {
        /// Machine-readable output.
        #[arg(long)]
        json: bool,
        /// Write the clean copies into this folder.
        #[arg(short = 'o', long = "salida", visible_alias = "out")]
        salida: Option<PathBuf>,
        /// Replace each original with its clean copy.
        #[arg(long = "en-su-sitio", visible_alias = "in-place", conflicts_with = "salida")]
        en_su_sitio: bool,
        #[arg(required = true)]
        files: Vec<PathBuf>,
    },
    /// Newsroom: create, open, read and answer the mailbox.
    Buzon {
        #[command(subcommand)]
        cmd: Buzon,
    },
    /// Source: clean, pack, encrypt and send files to a mailbox.
    ///
    /// Secrets typed on the command line (--mensaje, --frase) stay in the shell history
    /// and other programs on the computer can see them while it runs. Prefer
    /// --mensaje-archivo and --frase-archivo, with "-" to read from standard input.
    Enviar {
        /// The mailbox's onion address.
        #[arg(long = "a")]
        address: String,
        /// The verification code published by the newsroom (8 words). Sending stops if it
        /// differs. Without it, the mailbox's code is shown and you must confirm that it
        /// matches; with no terminal to confirm, nothing is sent.
        #[arg(long)]
        codigo: Option<String>,
        /// The message. Visible in the shell history: prefer --mensaje-archivo.
        #[arg(long, default_value = "")]
        mensaje: String,
        /// Read the message from a file ("-" for standard input).
        #[arg(long, conflicts_with = "mensaje")]
        mensaje_archivo: Option<PathBuf>,
        /// Replace file names with "archivo-1.pdf", "archivo-2.jpg"...
        #[arg(long)]
        nombres_neutros: bool,
        /// Send files Valija could not clean (unknown format, or cleaning failed). They
        /// may carry GPS location, author, device, dates and edit history.
        #[arg(long)]
        forzar: bool,
        /// Reuse an existing codename instead of creating a new one. Visible in the shell
        /// history and to other programs: prefer --frase-archivo.
        #[arg(long, env = "VALIJA_FRASE", hide_env_values = true)]
        frase: Option<String>,
        /// Read the codename to reuse from a file ("-" for standard input).
        #[arg(long, conflicts_with = "frase")]
        frase_archivo: Option<PathBuf>,
        files: Vec<PathBuf>,
    },
    /// Source: read the newsroom's replies with your codename. Without --frase or
    /// --frase-archivo it is asked for without showing it.
    Respuestas {
        #[arg(long = "a")]
        address: String,
        /// Your codename. Visible in the shell history and to other programs: prefer
        /// --frase-archivo, or leave both out to type it hidden.
        #[arg(long, env = "VALIJA_FRASE", hide_env_values = true)]
        frase: Option<String>,
        /// Read the codename from a file ("-" for standard input).
        #[arg(long, conflicts_with = "frase")]
        frase_archivo: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
enum Buzon {
    Crear {
        #[arg(long)]
        dir: PathBuf,
        #[arg(long)]
        nombre: String,
    },
    /// Publish the mailbox as an onion service and receive until stopped.
    Abrir {
        #[arg(long)]
        dir: PathBuf,
        /// For tests only: listen on a local port instead of Tor.
        #[arg(long, hide = true)]
        local: Option<String>,
    },
    /// Decrypt everything received into a folder, one subfolder per submission.
    /// Submissions already written there are skipped.
    Leer {
        #[arg(long)]
        dir: PathBuf,
        #[arg(long)]
        salida: PathBuf,
    },
    Responder {
        #[arg(long)]
        dir: PathBuf,
        #[arg(long)]
        id: String,
        /// The reply. Visible in the shell history: prefer --texto-archivo.
        #[arg(long, required_unless_present = "texto_archivo")]
        texto: Option<String>,
        /// Read the reply from a file ("-" for standard input).
        #[arg(long, conflicts_with = "texto")]
        texto_archivo: Option<PathBuf>,
    },
    /// Delete replies already sent: those to one source (--id), those older than some
    /// days (--dias), or both.
    BorrarRespuestas {
        #[arg(long)]
        dir: PathBuf,
        /// The submission whose source the replies went to.
        #[arg(long, required_unless_present = "dias")]
        id: Option<String>,
        /// Only replies older than this many days.
        #[arg(long)]
        dias: Option<u64>,
    },
}

fn passphrase(prompt: &str) -> anyhow::Result<String> {
    if let Ok(p) = std::env::var("VALIJA_CLAVE") {
        return Ok(p);
    }
    Ok(rpassword::prompt_password(prompt)?)
}

/// Reads a file, or standard input for "-", without the final line break.
fn read_text(path: &Path) -> anyhow::Result<String> {
    let s = if path == Path::new("-") {
        let mut s = String::new();
        std::io::stdin().read_to_string(&mut s).context("cannot read standard input")?;
        s
    } else {
        std::fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))?
    };
    Ok(s.trim_end_matches(['\n', '\r']).to_string())
}

/// Removes what could drive the terminal or disguise text: C0 and C1 control characters
/// (escape sequences among them) and bidirectional overrides. Line breaks and tabs stay
/// only in `multiline` text.
fn shown(s: &str, multiline: bool) -> String {
    s.chars()
        .filter(|&c| {
            let bidi = matches!(c, '\u{061C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}');
            !bidi && (!c.is_control() || (multiline && matches!(c, '\n' | '\t')))
        })
        .collect()
}

#[tokio::main]
async fn main() {
    if let Err(e) = run(Cli::parse()).await {
        eprintln!("Error: {}", shown(&e.to_string(), false));
        let detail: Vec<String> = e.chain().skip(1).map(|c| c.to_string()).collect();
        if !detail.is_empty() {
            eprintln!("Detalle: {}", shown(&detail.join(": "), false));
        }
        std::process::exit(1);
    }
}

/// How a source reaches the mailbox: through Tor, or straight to a local port in tests.
enum Link {
    Local(String),
    Tor { client: tor::Client, address: String, _state: Option<tempfile::TempDir> },
}

impl Link {
    async fn new(cli: &Cli, address: &str) -> anyhow::Result<Link> {
        if let Some(local) = &cli.sin_tor {
            return Ok(Link::Local(local.clone()));
        }
        tor::normalize_address(address)?; // fail before waiting for Tor
        // A source's Tor state is temporary unless asked otherwise: the computer keeps no
        // record of having used Tor (a Ctrl-C can leave the folder behind in the temp dir).
        let (dir, state) = match &cli.tor_dir {
            Some(d) => (d.clone(), None),
            None => {
                let t = tempfile::Builder::new().prefix("valija-cli-fuente-").tempdir()?;
                (t.path().to_path_buf(), Some(t))
            }
        };
        println!("Conectando a Tor…");
        let client = tor::connect(&dir).await?;
        Ok(Link::Tor { client, address: address.to_string(), _state: state })
    }

    fn local(&self) -> bool {
        matches!(self, Link::Local(_))
    }

    async fn info(&self) -> anyhow::Result<(String, Info)> {
        match self {
            Link::Local(a) => Ok((a.clone(), http::fetch_info(tokio::net::TcpStream::connect(a).await?, a).await?)),
            Link::Tor { client, address, .. } => {
                let (s, host) = tor::open(client, address).await?;
                let info = http::fetch_info(s, &host).await?;
                Ok((host, info))
            }
        }
    }

    async fn submit(&self, host: &str, frame: Vec<u8>) -> anyhow::Result<()> {
        match self {
            Link::Local(a) => http::submit(tokio::net::TcpStream::connect(a).await?, host, frame).await,
            Link::Tor { client, address, .. } => http::submit(tor::open(client, address).await?.0, host, frame).await,
        }
    }

    async fn replies(&self, token: &str) -> anyhow::Result<Vec<Vec<u8>>> {
        match self {
            Link::Local(a) => http::fetch_replies(tokio::net::TcpStream::connect(a).await?, a, token).await,
            Link::Tor { client, address, .. } => {
                let (s, host) = tor::open(client, address).await?;
                http::fetch_replies(s, &host, token).await
            }
        }
    }
}

/// Without --codigo, the source must confirm the code at a terminal.
fn confirm_code() -> anyhow::Result<()> {
    if !std::io::stdin().is_terminal() {
        bail!("not sent: give the code the newsroom published with --codigo (there is no terminal to confirm it)");
    }
    println!("Compáralo con el código que publicó el medio en su web o sus redes.");
    println!("¿Coincide palabra por palabra? Escribe «si» para enviar:");
    let mut answer = String::new();
    std::io::stdin().read_line(&mut answer)?;
    if codename::loose(answer.trim()) != "si" {
        bail!("not sent: the verification code was not confirmed");
    }
    Ok(())
}

async fn run(cli: Cli) -> anyhow::Result<()> {
    match &cli.cmd {
        Cmd::Revisar { json, files } => limpiar::run(files, false, *json, None, false)?,
        Cmd::Limpiar { json, salida, en_su_sitio, files } => limpiar::run(files, true, *json, salida.as_deref(), *en_su_sitio)?,
        Cmd::Buzon { cmd: Buzon::Crear { dir, nombre } } => {
            let p = passphrase("Frase de acceso del buzón (mínimo 12 caracteres): ")?;
            let (store, _) = Store::create(dir, nombre, &p)?;
            println!("Buzón «{}» creado en {}", shown(&store.config.name, false), dir.display());
            println!("Ábrelo con: valija buzon abrir --dir {}", dir.display());
        }
        Cmd::Buzon { cmd: Buzon::Abrir { dir, local } } => {
            let mut store = Store::open(dir)?;
            store.remove_partial()?;
            if let Some(addr) = local {
                let store = Arc::new(store);
                let l = tokio::net::TcpListener::bind(&addr).await?;
                println!("LOCAL {}", l.local_addr()?);
                loop {
                    let (s, _) = l.accept().await?;
                    tokio::spawn(http::serve_connection(s, store.clone()));
                }
            }
            println!("Conectando a Tor…");
            let client = tor::connect(&cli.tor_dir.clone().unwrap_or_else(|| dir.join("tor"))).await?;
            let recipient = store.config.recipient.clone();
            // Learn the address first so it can be saved, then serve.
            let (tx, rx) = tokio::sync::oneshot::channel();
            let store_arc = Arc::new(Store::open(dir)?);
            let serving = tokio::spawn({
                let client = client.clone();
                async move { tor::host(&client, store_arc, move |a| { let _ = tx.send(a); }).await }
            });
            let onion = rx.await.context("the onion service did not start")?;
            store.set_onion(&onion)?;
            println!("DIRECCION {onion}");
            println!("CODIGO {}", verify::code(&onion, &recipient));
            println!("Publica la dirección y el código en tu web y tus redes. Ctrl-C para cerrar.");
            serving.await??;
        }
        Cmd::Buzon { cmd: Buzon::Leer { dir, salida } } => {
            let store = Store::open(dir)?;
            let key = store.unlock(&passphrase("Frase de acceso: ")?)?;
            pack::create_private_dir(salida).with_context(|| format!("cannot create {}", salida.display()))?;
            let list = store.list()?;
            if list.is_empty() {
                println!("El buzón está vacío.");
            }
            let (mut skipped, mut bad) = (0, 0);
            for e in list {
                let out = salida.join(&e.id);
                if out.exists() {
                    skipped += 1;
                    continue;
                }
                let p = match store.read(&e.id, &key) {
                    Ok(p) => p,
                    Err(err) => {
                        eprintln!("AVISO envío {}: no se pudo leer ({err}); se omite", e.id);
                        bad += 1;
                        continue;
                    }
                };
                // Written aside and renamed, so a half-written folder is never taken as done.
                let part = salida.join(format!(".{}.parcial", e.id));
                let _ = std::fs::remove_dir_all(&part);
                pack::create_private_dir(&part)?;
                p.write_to(&part)?;
                std::fs::rename(&part, &out)?;
                println!("ENVIO {} · {} archivo(s) · {}", e.id, p.files.len(), if p.reply_to.is_some() { "admite respuesta" } else { "sin respuesta" });
                println!("  Mensaje: {}", shown(p.message.trim_end(), true).replace('\n', "\n           "));
            }
            if skipped > 0 {
                println!("{skipped} envío(s) ya estaban en {}; no se repiten.", salida.display());
            }
            if bad > 0 {
                eprintln!("{bad} envío(s) no se pudieron leer: no están cifrados para este buzón o están dañados.");
            }
        }
        Cmd::Buzon { cmd: Buzon::Responder { dir, id, texto, texto_archivo } } => {
            let texto = match texto_archivo {
                Some(f) => read_text(f)?,
                None => texto.clone().unwrap_or_default(),
            };
            let store = Store::open(dir)?;
            let key = store.unlock(&passphrase("Frase de acceso: ")?)?;
            let p = store.read(id, &key)?;
            store.reply(&p, &texto)?;
            println!("Respuesta guardada. La fuente la verá con su frase en clave.");
        }
        Cmd::Buzon { cmd: Buzon::BorrarRespuestas { dir, id, dias } } => {
            let store = Store::open(dir)?;
            let to = match id {
                Some(id) => Some(store.read(id, &store.unlock(&passphrase("Frase de acceso: ")?)?)?),
                None => None,
            };
            let older = dias.map(|d| std::time::Duration::from_secs(d * 86_400));
            let n = store.delete_replies(to.as_ref(), older)?;
            println!("{n} respuesta(s) borrada(s).");
        }
        Cmd::Enviar { address, codigo, mensaje, mensaje_archivo, nombres_neutros, forzar, frase, frase_archivo, files } => {
            if cli.sin_tor.is_none() {
                tor::normalize_address(address)?;
            }
            let mensaje = match mensaje_archivo {
                Some(f) => read_text(f)?,
                None => mensaje.clone(),
            };
            if files.is_empty() && mensaje.trim().is_empty() {
                bail!("nothing to send: add files or --mensaje");
            }
            // 0. Will it fit? Checked from the sizes, before reading anything.
            let sizes = files
                .iter()
                .map(|f| std::fs::metadata(f).map(|m| m.len()).with_context(|| format!("cannot read {}", f.display())))
                .collect::<anyhow::Result<Vec<u64>>>()?;
            pack::check_fits(&sizes, mensaje.len()).context("too large to send in one package: send the files in several parts")?;
            let phrase = match (frase, frase_archivo) {
                (_, Some(f)) => Some(read_text(f)?),
                (Some(f), None) => Some(f.clone()),
                _ => None,
            };
            // 1. Clean.
            let mut packed = vec![];
            let mut unclean = vec![];
            for (i, path) in files.iter().enumerate() {
                let bytes = std::fs::read(path).with_context(|| format!("cannot read {}", path.display()))?;
                let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                let p = prepare::prepare(&name, &bytes);
                let shown_name = shown(&name, false);
                match &p.status {
                    Status::Cleaned { removed } => println!("LIMPIO {shown_name}: {removed} dato(s) quitado(s)"),
                    Status::AlreadyClean => println!("LIMPIO {shown_name}: no llevaba datos ocultos"),
                    Status::Unsupported => {
                        println!("AVISO {shown_name}: formato que Valija no sabe limpiar");
                        unclean.push(shown_name);
                    }
                    Status::Failed { reason } => {
                        println!("AVISO {shown_name}: no se pudo limpiar ({reason})");
                        unclean.push(shown_name);
                    }
                }
                let name = if *nombres_neutros { prepare::neutral_name(i, &p.name) } else { p.name };
                packed.push(PackedFile { name, bytes: p.bytes });
            }
            if !unclean.is_empty() {
                if !forzar {
                    bail!(
                        "not sent: {} could not be cleaned, and {}. Convert to a format Valija cleans (JPEG, PNG, WebP, GIF, PDF, Office, MP4, MP3) or use --forzar to send as is",
                        unclean.join(", "),
                        prepare::UNCLEAN_RISK
                    );
                }
                println!("AVISO se envían sin limpiar (--forzar): {}", unclean.join(", "));
            }
            // 2. Codename.
            let phrase = match phrase {
                Some(f) => codename::normalize(&f).map(|_| f.trim().to_string())?,
                None => codename::generate(),
            };
            let me = codename::derive(&phrase)?;
            // 3. Check who the mailbox is, then pack and encrypt for it.
            let link = Link::new(&cli, address).await?;
            let (host, info) = link.info().await?;
            let code = verify::code(&host, &info.recipient);
            println!("BUZON «{}» · código de verificación: {code}", shown(&info.name, false));
            match codigo {
                Some(expected) if !verify::matches(expected, &host, &info.recipient) => {
                    bail!("the verification code does not match: this may not be the mailbox you think. Nothing was sent.")
                }
                Some(_) => println!("CODIGO OK: coincide con el publicado"),
                None if link.local() => println!("(modo de prueba local: código sin comprobar)"),
                None => confirm_code()?,
            }
            let pkg = Package { message: mensaje, files: packed, reply_to: Some(me.recipient.to_string()) };
            let frame = crypto::seal(&pkg.encode()?, &crypto::Recipient::parse(&info.recipient)?)?;
            let n = frame.len();
            link.submit(&host, frame).await?;
            println!("ENVIADO {n} bytes {}", if link.local() { "(sin Tor, modo de prueba)" } else { "por Tor" });
            println!("FRASE {phrase}");
            println!("Guarda esta frase en clave: es la única forma de leer las respuestas.");
        }
        Cmd::Respuestas { address, frase, frase_archivo } => {
            let phrase = match (frase, frase_archivo) {
                (_, Some(f)) => read_text(f)?,
                (Some(f), None) => f.clone(),
                _ => rpassword::prompt_password("Frase en clave (no se muestra): ")?,
            };
            let me = codename::derive(&phrase)?;
            let link = Link::new(&cli, address).await?;
            let msgs = mailbox::open_replies(&link.replies(&me.token).await?, &me);
            if msgs.is_empty() {
                println!("Todavía no hay respuestas.");
            }
            for m in msgs {
                println!("RESPUESTA {}", shown(&m, true));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn terminal_escapes_are_removed() {
        assert_eq!(super::shown("a\u{1b}[2Jb\u{9b}c\u{7}\u{202E}d\ne", false), "a[2Jbcde");
        assert_eq!(super::shown("uno\ndos\r\n", true), "uno\ndos\n");
    }
}
