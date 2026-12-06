# Valija

**De la fuente a la redacción, sin servidores, sin cuentas y sin dejar rastro.**

*[English](README.en.md)*

Valija es una app de escritorio con dos modos:

- **Recibir**: una redacción, una ONG o el canal de denuncias de una institución crea su buzón con un clic. El buzón es un servicio onion de Tor que vive en su propio equipo. No hay servidor que contratar ni que mantener.
- **Enviar**: una fuente pega la dirección del buzón, comprueba que es el verdadero y envía documentos. Valija revisa su equipo, limpia los archivos, los cifra y los envía por Tor. La fuente recibe una frase en clave de 7 palabras para leer las respuestas, sin crear ninguna cuenta.


## Por qué

A una fuente casi nunca la delata el cifrado. La delata lo que rodea al envío: el PC del trabajo, los metadatos del archivo, la carpeta que se sube sola a la nube, un buzón falso que se hace pasar por el medio. Y las herramientas que protegen bien, como SecureDrop o GlobaLeaks, exigen servidores que una redacción pequeña no puede mantener.

## Cómo se usa

**La redacción**
1. Abre Valija → «Quiero recibir documentos» → pone el nombre que verán las fuentes y una frase de acceso.
2. Pulsa «Publicar el buzón». En uno o dos minutos obtiene una **dirección** `.onion` y un **código de verificación** de 8 palabras.
3. Publica los dos en su web y en sus redes.
4. Lo que llega aparece en la bandeja. Lo abre con su frase de acceso, lo guarda en una carpeta y, si quiere, responde.

**La fuente**
1. Abre Valija → «Quiero enviar documentos» → pega la dirección.
2. Compara el código de verificación con el que publicó el medio. Si no coincide, no envía nada.
3. Valija revisa el equipo: avisa si lo administra una empresa o si el archivo está en una carpeta de la nube.
4. Elige los archivos. Valija quita los datos ocultos (GPS, autor, aparato, historial de PDF y Office) y puede cambiar los nombres por «archivo-1», «archivo-2»…
5. Pulsa «Sellar y enviar» y anota su **frase en clave**. Con ella lee las respuestas más tarde, desde cualquier equipo con Valija.


| Inicio | Enviar | Buzón de la redacción |
|---|---|---|
| ![Inicio](docs/screenshots/es-1-inicio.png) | ![Enviar](docs/screenshots/es-2-enviar.png) | ![Buzón](docs/screenshots/es-3-buzon.png) |
| Comprobar el código | Frase en clave tras enviar | |
| ![Código](docs/screenshots/es-4-codigo.png) | ![Frase](docs/screenshots/es-5-frase.png) | |

## Qué hay dentro

| | |
|---|---|
| Red | Tor integrado ([Arti](https://gitlab.torproject.org/tpo/core/arti) 0.49, en Rust). El buzón es un servicio onion v3. |
| Cifrado | [age](https://age-encryption.org) con destinatario **híbrido post-cuántico** (ML-KEM-768 + X25519). También en el disco del buzón. |
| Tamaño | Paquetes rellenados a tamaños fijos (64 KiB × 4ᵏ) y marcos de tamaño exacto en la red. |
| Limpieza | [Sin Rastro](https://github.com/Emilio2003s/sinrastro): metadatos de JPEG, PNG, WebP, GIF, PDF, Office, OpenDocument, MP4, MOV, M4A y MP3. |
| Frase en clave | 7 palabras de la lista BIP-39 en español (77 bits) → Argon2id → clave de respuesta. |
| Verificación | 8 palabras (88 bits) derivadas de la dirección onion y la clave del buzón. |

Lo que protege y lo que no, en lenguaje claro: **[THREAT-MODEL.md](THREAT-MODEL.md)**.

## Estado

Prototipo de la fase 1 de [#cryptograFREE](https://cryptografree.org/). Funciona y está probado:

- buzón onion, envío y respuestas por la **red Tor real** (`scripts/tor-e2e.sh`)
- el envío se detiene si el código de verificación no coincide
- limpieza verificada con exiftool (`scripts/local-e2e.sh`)
- aviso de equipo administrado y de carpeta en la nube
- app de escritorio en español e inglés

Plan hasta el MVP (10-feb-2027): relevos para buzones que no pueden estar siempre encendidos, puentes Snowflake y obfs4, «modo maleta» (esteganografía), borrado de rastros, envío retardado al azar, página para el navegador Tor y USB arrancable reproducible.

## Compilar

Necesita Rust (la versión está fijada en `rust-toolchain.toml`) y Node 22. Valija usa el núcleo de Sin Rastro: clona los dos repositorios uno al lado del otro.

```bash
git clone https://github.com/Emilio2003s/sinrastro
git clone https://github.com/Emilio2003s/valija
cd valija
cargo test -p valija-core -p valija-net -p valija-cli
cargo build -p valija-cli                  # lo usan los dos scripts de prueba
scripts/local-e2e.sh                       # sin Tor, segundos
scripts/tor-e2e.sh                         # por la red Tor real, unos minutos
cd app && npm ci && npx tauri build        # app de escritorio
```

Herramienta de línea de comandos:

```bash
valija buzon crear --dir mi-buzon --nombre "Redacción Ejemplo"
valija buzon abrir --dir mi-buzon            # imprime DIRECCION y CODIGO
valija enviar --a <direccion.onion> --codigo <codigo> --nombres-neutros informe.pdf foto.jpg
valija respuestas --a <direccion.onion>      # pide la frase en clave sin mostrarla
valija buzon leer --dir mi-buzon --salida recibidos
valija buzon responder --dir mi-buzon --id <envio> --texto-archivo respuesta.txt
```

- Sin `--codigo`, `enviar` muestra el código del buzón y pide confirmarlo escribiendo «si».
- Los formatos que no se pueden limpiar (HEIC, TIFF, ZIP, texto…) no se envían sin `--forzar`, porque pueden llevar ubicación o autor.
- Para que el mensaje o la frase no queden en el historial de la terminal, pásalos por archivo o por la entrada estándar: `--mensaje-archivo -`, `--frase-archivo -`.
- El buzón acepta hasta 2 GiB en total y deja libre 1 GiB del disco; se cambia con `quota_mib` y `reserve_mib` en su `config.json`. `valija buzon borrar-respuestas --dir mi-buzon --dias 30` borra respuestas antiguas.

## Licencia

MIT o Apache-2.0, a elección. Ver [NOTICE.md](NOTICE.md).
