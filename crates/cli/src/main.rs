//! `valija`: send documents to a newsroom's mailbox through Tor, or run the mailbox.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, bail};
use clap::{Parser, Subcommand};
use valija_core::codename;
use valija_core::crypto;
use valija_core::mailbox::{self, Store};
use valija_core::pack::{Package, PackedFile};
use valija_core::prepare::{self, Status};
use valija_core::verify;
use valija_net::{http, tor};

#[derive(Parser)]
#[command(name = "valija", version, about = "De la fuente a la redacción, por Tor, sin dejar rastro.")]
struct Cli {
    /// Where Arti keeps its state (directory consensus, onion keys).
    #[arg(long, global = true, env = "VALIJA_TOR_DIR")]
    tor_dir: Option<PathBuf>,
    /// For tests only: talk to a mailbox at HOST:PORT without Tor.
    #[arg(long, global = true, hide = true)]
    sin_tor: Option<String>,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Newsroom: create, open, read and answer the mailbox.
    Buzon {
        #[command(subcommand)]
        cmd: Buzon,
    },
    /// Source: clean, pack, encrypt and send files to a mailbox.
    Enviar {
        /// The mailbox's onion address.
        #[arg(long = "a")]
        address: String,
        /// The verification code published by the newsroom. Sending stops if it differs.
        #[arg(long)]
        codigo: Option<String>,
        #[arg(long, default_value = "")]
        mensaje: String,
        /// Replace file names with "archivo-1.pdf", "archivo-2.jpg"...
        #[arg(long)]
        nombres_neutros: bool,
        /// Send even if a file could not be cleaned.
        #[arg(long)]
        forzar: bool,
        /// Reuse an existing codename instead of creating a new one.
        #[arg(long, env = "VALIJA_FRASE")]
        frase: Option<String>,
        files: Vec<PathBuf>,
    },
    /// Source: read the newsroom's replies with your codename.
    Respuestas {
        #[arg(long = "a")]
        address: String,
        #[arg(long, env = "VALIJA_FRASE")]
        frase: String,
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
    /// Decrypt everything received into a folder.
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
        #[arg(long)]
        texto: String,
    },
}

fn passphrase(prompt: &str) -> anyhow::Result<String> {
    if let Ok(p) = std::env::var("VALIJA_CLAVE") {
        return Ok(p);
    }
    Ok(rpassword::prompt_password(prompt)?)
}

fn tor_dir(cli: &Option<PathBuf>, fallback: &Path) -> PathBuf {
    cli.clone().unwrap_or_else(|| fallback.join("tor"))
}

#[tokio::main]
async fn main() {
    if let Err(e) = run(Cli::parse()).await {
        eprintln!("Error: {e:#}");
        std::process::exit(1);
    }
}

async fn run(cli: Cli) -> anyhow::Result<()> {
    match cli.cmd {
        Cmd::Buzon { cmd: Buzon::Crear { dir, nombre } } => {
            let p = passphrase("Frase de acceso del buzón (mínimo 12 caracteres): ")?;
            let (store, _) = Store::create(&dir, &nombre, &p)?;
            println!("Buzón «{}» creado en {}", store.config.name, dir.display());
            println!("Ábrelo con: valija buzon abrir --dir {}", dir.display());
        }
        Cmd::Buzon { cmd: Buzon::Abrir { dir, local } } => {
            let mut store = Store::open(&dir)?;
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
            let client = tor::connect(&tor_dir(&cli.tor_dir, &dir)).await?;
            let recipient = store.config.recipient.clone();
            // Learn the address first so it can be saved, then serve.
            let (tx, rx) = tokio::sync::oneshot::channel();
            let store_arc = Arc::new(Store::open(&dir)?);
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
            let store = Store::open(&dir)?;
            let key = store.unlock(&passphrase("Frase de acceso: ")?)?;
            std::fs::create_dir_all(&salida)?;
            let list = store.list()?;
            if list.is_empty() {
                println!("El buzón está vacío.");
            }
            for e in list {
                let p = store.read(&e.id, &key)?;
                let out = salida.join(&e.id);
                std::fs::create_dir_all(&out)?;
                p.write_to(&out)?;
                println!("ENVIO {} · {} archivo(s) · {}", e.id, p.files.len(), if p.reply_to.is_some() { "admite respuesta" } else { "sin respuesta" });
                println!("  Mensaje: {}", p.message);
            }
        }
        Cmd::Buzon { cmd: Buzon::Responder { dir, id, texto } } => {
            let store = Store::open(&dir)?;
            let key = store.unlock(&passphrase("Frase de acceso: ")?)?;
            let p = store.read(&id, &key)?;
            store.reply(&p, &texto)?;
            println!("Respuesta guardada. La fuente la verá con su frase en clave.");
        }
        Cmd::Enviar { address, codigo, mensaje, nombres_neutros, forzar, frase, files } => {
            if files.is_empty() && mensaje.trim().is_empty() {
                bail!("nothing to send: add files or --mensaje");
            }
            // 1. Clean.
            let mut packed = vec![];
            for (i, path) in files.iter().enumerate() {
                let bytes = std::fs::read(path).with_context(|| format!("cannot read {}", path.display()))?;
                let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                let p = prepare::prepare(&name, &bytes);
                match &p.status {
                    Status::Cleaned { removed } => println!("LIMPIO {name}: {removed} dato(s) quitado(s)"),
                    Status::AlreadyClean => println!("LIMPIO {name}: no llevaba datos ocultos"),
                    Status::Unsupported => println!("AVISO {name}: formato que no sabemos limpiar; va tal cual"),
                    Status::Failed { reason } => {
                        if !forzar {
                            bail!("{name} could not be cleaned ({reason}); use --forzar to send it anyway");
                        }
                        println!("AVISO {name}: no se pudo limpiar ({reason}); va tal cual");
                    }
                }
                let name = if nombres_neutros { prepare::neutral_name(i, &p.name) } else { p.name };
                packed.push(PackedFile { name, bytes: p.bytes });
            }
            // 2. Codename.
            let phrase = match frase {
                Some(f) => codename::normalize(&f).map(|_| f)?,
                None => codename::generate(),
            };
            let me = codename::derive(&phrase)?;
            // 3. Pack and encrypt for the mailbox, after checking who it is.
            let host;
            let info = if let Some(local) = &cli.sin_tor {
                host = local.clone();
                http::fetch_info(tokio::net::TcpStream::connect(local).await?, &host).await?
            } else {
                println!("Conectando a Tor…");
                let client = tor::connect(&tor_dir(&cli.tor_dir, &std::env::temp_dir().join("valija"))).await?;
                let (s, h) = tor::open(&client, &address).await?;
                host = h;
                let info = http::fetch_info(s, &host).await?;
                let code = verify::code(&host, &info.recipient);
                println!("BUZON «{}» · código de verificación: {code}", info.name);
                if let Some(expected) = &codigo {
                    if expected.trim().to_lowercase() != code {
                        bail!("the verification code does not match: this may not be the mailbox you think. Nothing was sent.");
                    }
                    println!("CODIGO OK: coincide con el publicado");
                }
                let pkg = Package { message: mensaje.clone(), files: packed.clone(), reply_to: Some(me.recipient.to_string()) };
                let frame = crypto::seal(&pkg.encode()?, &crypto::Recipient::parse(&info.recipient)?)?;
                let (s, _) = tor::open(&client, &address).await?;
                http::submit(s, &host, frame.clone()).await?;
                println!("ENVIADO {} bytes por Tor", frame.len());
                println!("FRASE {phrase}");
                println!("Guarda esta frase en clave: es la única forma de leer las respuestas.");
                return Ok(());
            };
            let pkg = Package { message: mensaje, files: packed, reply_to: Some(me.recipient.to_string()) };
            let frame = crypto::seal(&pkg.encode()?, &crypto::Recipient::parse(&info.recipient)?)?;
            http::submit(tokio::net::TcpStream::connect(&host).await?, &host, frame.clone()).await?;
            println!("ENVIADO {} bytes (sin Tor, modo de prueba)", frame.len());
            println!("FRASE {phrase}");
        }
        Cmd::Respuestas { address, frase } => {
            let me = codename::derive(&frase)?;
            let list = if let Some(local) = &cli.sin_tor {
                http::fetch_replies(tokio::net::TcpStream::connect(local).await?, local, &me.token).await?
            } else {
                let client = tor::connect(&tor_dir(&cli.tor_dir, &std::env::temp_dir().join("valija"))).await?;
                let (s, host) = tor::open(&client, &address).await?;
                http::fetch_replies(s, &host, &me.token).await?
            };
            let msgs = mailbox::open_replies(&list, &me);
            if msgs.is_empty() {
                println!("Todavía no hay respuestas.");
            }
            for m in msgs {
                println!("RESPUESTA {m}");
            }
        }
    }
    Ok(())
}
