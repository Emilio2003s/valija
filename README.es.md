<div align="center">

<img src="docs/brand/valija-icon.png" width="112" alt="" />

# Valija

**Que los documentos de una fuente lleguen a un periodista de forma segura, sin servidor, sin cuentas y sin dejar rastro.**

Una sola app de escritorio quita los datos ocultos de tus archivos, los sella con cifrado post-cuántico y los entrega por Tor.

[English](README.md) · [Para quién es](#para-quién-es) · [Cómo funciona](#cómo-funciona) · [Modelo de amenazas](THREAT-MODEL.md) · [Compilar](#compilar-y-verificar)

![Rust](https://img.shields.io/badge/Rust-2024-b7410e) ![Tor](https://img.shields.io/badge/red-Tor%20(Arti)-7d4698) ![Cifrado](https://img.shields.io/badge/cifrado-ML--KEM--768%20%2B%20X25519-2f6fd0) ![Licencia](https://img.shields.io/badge/licencia-MIT%20%2F%20Apache--2.0-3c873a) ![Plataformas](https://img.shields.io/badge/escritorio-macOS%20·%20Windows%20·%20Linux-555)

<img src="docs/screenshots/es-1-inicio.png" width="760" alt="Pantalla de inicio de Valija: enviar documentos, recibir documentos, limpiar un archivo" />

</div>

---

## El problema

A una fuente casi nunca la descubren porque alguien rompió el cifrado. La delata todo lo que rodea al envío:

- las **coordenadas GPS** dentro de la foto, el **nombre del autor** dentro del Word, las **versiones anteriores** escondidas en el PDF
- el **portátil del trabajo**, que administra la empresa
- la carpeta que **se sube sola a la nube**
- un **buzón falso** que se hace pasar por el periódico
- una redacción que **no puede pagar** los servidores dedicados de SecureDrop y termina recibiendo la denuncia por correo o por WhatsApp

Valija cierra esos huecos en una sola app que cualquier persona sin conocimientos técnicos usa en cinco minutos.

## Qué hace

| | |
|---|---|
| 🧹 **Limpiar** | Te dice con palabras sencillas lo que un archivo revela de ti (*dónde*, *quién*, *con qué aparato*, *cuándo*) y lo quita sin estropear el archivo. Tapa caras en fotos con bloques sólidos y vuelve a revisar la copia. Funciona sin internet y sirve a cualquiera, aunque nunca envíe nada. |
| ✉️ **Enviar** | La fuente pega la dirección de la redacción y comprueba un código de verificación de 8 palabras. Valija revisa el equipo, limpia cada archivo, rellena y cifra el paquete y lo entrega por Tor. La fuente recibe una frase en clave de 7 palabras para leer las respuestas. Sin cuenta, sin correo, sin número de teléfono. |
| 📮 **Recibir** | Una redacción, una ONG o un canal de denuncias crea su buzón con un clic. El buzón es un servicio onion de Tor que funciona **en su propio equipo**: no hay nada que alquilar ni que administrar. Lo que llega queda cifrado en el disco hasta que alguien lo abre con la frase de acceso. |

## Para quién es

| Quién | Qué le da Valija |
|---|---|
| **Redacciones pequeñas y locales** | Un canal seguro para recibir filtraciones sin servidores, sin técnicos y sin cuotas. Publicas una dirección y un código en tu web, abres la app y ya estás recibiendo. |
| **Fuentes y denunciantes** | Una forma de entregar documentos que no revela quién eres: ni por los metadatos del archivo, ni por tu red, ni por una cuenta. |
| **ONG y defensores de derechos humanos** | Un canal para testimonios, fotos y pruebas de personas en riesgo. Antes de publicar el material, le quitas la ubicación y tapas las caras. |
| **Organizaciones obligadas a tener un canal de denuncias anónimas** (Directiva europea 2019/1937, Ley 2/2023 en España) | Un canal interno gratuito y de código abierto que acepta denuncias anónimas y permite responder al denunciante sin llegar a saber quién es. |
| **Abogados e investigadores** | Limpias los expedientes antes de compartirlos y recibes documentos de tus clientes por un canal que no deja rastro. |
| **Cualquier persona** | Antes de publicar una foto o mandar un documento, ves lo que delata y guardas una copia limpia. |

### Casos de uso

- **Un funcionario municipal encuentra pruebas de una licitación amañada.** Fotografía el documento y lo envía desde su portátil personal. Valija quita el modelo del teléfono y la posición GPS de la oficina, y le avisa de que su carpeta de Descargas se sincroniza con iCloud. Después entrega la foto por Tor. La redacción le responde con preguntas, que él lee con su frase en clave.
- **Un diario regional no tiene personal técnico.** Una periodista abre Valija en un portátil que no usa y pulsa **Publicar el buzón**. La dirección y el código de 8 palabras van a la página «Envíanos tu denuncia» del periódico.
- **Una ONG de derechos humanos recibe vídeos de violencia policial.** Antes de publicarlos, quita los datos del aparato y tapa las caras de los transeúntes en los fotogramas.
- **Una empresa de 50 o más trabajadores debe tener un canal de denuncias anónimas.** En lugar de pagar una plataforma, monta el buzón de Valija en un equipo dedicado.
- **Una activista va a publicar una foto de una protesta.** Valija le muestra que la foto todavía lleva las coordenadas de la calle y el número de serie del teléfono, y guarda una copia limpia.

## Cómo funciona

```
 EQUIPO DE LA FUENTE                                        EQUIPO DE LA REDACCIÓN
 ┌──────────────────────────────┐                          ┌──────────────────────────┐
 │ 1. Revisa: ¿lo administra la │                          │ Buzón = servicio onion   │
 │    empresa? ¿carpeta en nube?│                          │ de Tor, lo abre la app   │
 │ 2. Limpia: GPS, autor,       │   Tor (servicio onion,   │                          │
 │    aparato, historial        │   sin nodo de salida)    │ Guardado cifrado en el   │
 │ 3. Empaqueta y rellena       │ ───────────────────────▶ │ disco hasta abrirlo con  │
 │ 4. Cifra: age, híbrido       │                          │ la frase de acceso       │
 │    ML-KEM-768 + X25519       │ ◀─────────────────────── │                          │
 │ 5. Guarda su frase en clave  │   respuestas, se leen    │ Responde a cada envío    │
 └──────────────────────────────┘   con la frase en clave  └──────────────────────────┘
```

1. **La redacción publica dos cosas**: una dirección `.onion` y un código de verificación de 8 palabras que sale de las claves del buzón. El código frena a un buzón falso: si no coincide con el de la web del periódico, Valija no envía.
2. **Valija revisa el equipo de la fuente.** Avisa si está inscrito en gestión de dispositivos (MDM en macOS, unido a un dominio o a Entra ID en Windows). También avisa si un archivo está en una carpeta que se sincroniza con iCloud, OneDrive, Google Drive, Dropbox, Nextcloud o MEGA.
3. **Cada archivo se limpia** con el motor propio de Valija y se vuelve a revisar. Los que no sabe limpiar (HEIC, TIFF, ZIP, texto…) solo se envían si la fuente lo confirma expresamente.
4. **El paquete se rellena** hasta tamaños fijos (64 KiB × 4ᵏ), así su tamaño dice poco de lo que lleva. Luego se **cifra** con [age](https://age-encryption.org) para un destinatario híbrido post-cuántico (ML-KEM-768 + X25519).
5. **Viaja por Tor** con [Arti](https://gitlab.torproject.org/tpo/core/arti), la implementación en Rust del Tor Project, integrada en la app. No hay que instalar nada más.
6. **La fuente guarda su frase en clave**: 7 palabras (77 bits), reforzadas con Argon2id. Es la única forma de leer las respuestas de la redacción, desde cualquier equipo con Valija.

## Limpiar: mira lo que tus archivos dicen de ti

<img src="docs/screenshots/es-2-limpiar.png" width="760" alt="Valija muestra la ubicación, el aparato y las fechas de una foto y los tacha tras limpiarla" />

| Tipo | Formatos | Lo que quita |
|---|---|---|
| Fotos | JPEG, PNG, WebP, GIF | EXIF (GPS, cámara, número de serie, fechas), XMP, IPTC, comentarios, miniaturas incrustadas y datos añadidos tras la imagen. Los píxeles no cambian. |
| Documentos | PDF | Autor, programa, fechas, XMP, identificadores, **versiones anteriores** (actualizaciones incrementales), adjuntos, JavaScript, autores de anotaciones y el EXIF de las fotos de dentro. Rechaza los PDF cifrados. |
| Office y LibreOffice | DOCX, XLSX, PPTX, ODT, ODS, ODP | Autor, último editor, empresa, plantilla, impresora, rutas de archivo, autores de comentarios y de cambios, **texto borrado que guarda el control de cambios**, macros, datos personalizados y las imágenes de dentro. |
| Vídeo y audio | MP4, MOV, M4A, MP3 | Ubicación, aparato, programa, fechas, pistas de telemetría (GPS de cámaras deportivas y drones), datos del fabricante y etiquetas ID3/APE. No vuelve a codificar nada. |

**Tapar caras y zonas.** Un detector de caras ([YuNet](https://github.com/opencv/opencv_zoo)) funciona dentro de la app y encuentra las caras. Tú eliges cuáles tapar, o arrastras sobre una matrícula o un nombre. Valija pinta bloques sólidos, porque el desenfoque y el pixelado a veces se pueden revertir.

<img src="docs/screenshots/es-3-caras.png" width="620" alt="El editor de caras con las caras de una foto de grupo tapadas con bloques negros" />

La limpieza también viene en otras dos formas:

- una **extensión del navegador** que limpia fotos y documentos en el momento de subirlos a cualquier web
- una **línea de comandos** (`valija revisar` / `valija limpiar`) para redacciones que procesan muchos archivos

## Enviar y recibir

| Comprobar que el buzón es el verdadero | Guardar tu frase en clave | La bandeja de la redacción |
|---|---|---|
| ![El código de verificación de 8 palabras](docs/screenshots/es-4-codigo.png) | ![La frase en clave tras enviar](docs/screenshots/es-5-frase.png) | ![El buzón de la redacción](docs/screenshots/es-3-buzon.png) |

## Comparación

|  | Valija | SecureDrop | GlobaLeaks | OnionShare | Signal / correo |
|---|:-:|:-:|:-:|:-:|:-:|
| Sin servidor que montar o alquilar | ✅ | ❌ equipos dedicados | ❌ servidor 24/7 | ✅ | ⚠️ el de otro |
| La fuente no necesita cuenta ni teléfono | ✅ | ✅ | ✅ | ✅ | ❌ |
| Viaja por Tor | ✅ integrado | ✅ | ✅ | ✅ | ❌ |
| Respuestas sin cuenta | ✅ frase en clave | ✅ | ✅ | ⚠️ chat, ambos conectados | ❌ |
| Limpia metadatos en el lado de la fuente | ✅ | ⚠️ en la redacción | ❌ | ❌ | ❌ |
| Tapa caras en fotos | ✅ | ❌ | ❌ | ❌ | ⚠️ a mano |
| Avisa de equipo administrado o carpeta en la nube | ✅ | ❌ | ❌ | ❌ | ❌ |
| Detecta un buzón impostor | ✅ código de 8 palabras | ⚠️ huella, a mano | ❌ | ❌ | ⚠️ números de seguridad |
| Cifrado post-cuántico | ✅ | ❌ | ❌ | ❌ | ✅ Signal |
| Recibe con el equipo de la redacción apagado | ❌ *(relevos en el plan)* | ✅ | ✅ | ❌ | ✅ |

SecureDrop y GlobaLeaks son sistemas maduros y auditados, y siguen siendo la opción correcta para las grandes redacciones que pueden mantenerlos. Valija es para todas las demás.

## Límites, sin rodeos

- **El buzón solo está en línea mientras la app de la redacción está abierta.** Los relevos asíncronos están en el plan.
- Valija no puede ocultar **lo que se ve** en una foto ni **lo que está escrito** en un documento, ni tu forma de escribir.
- No puede proteger un equipo que ya **controla un programa espía**.
- Los servicios onion de Arti son más jóvenes que los de C Tor. El lado que más anonimato necesita, la fuente, solo usa el cliente de Tor.
- Valija **todavía no tiene una auditoría independiente**.

Todo lo que protege y lo que no, en lenguaje claro: **[THREAT-MODEL.md](THREAT-MODEL.md)**.

## Por qué puedes confiar

- **Nada de criptografía casera.** Usa age, Arti, Argon2id y listas de palabras BIP-39: piezas estándar y revisadas.
- **Probado en la red Tor real.** `scripts/tor-e2e.sh` publica un buzón, envía un paquete, responde y comprueba que un código de verificación equivocado bloquea el envío. La CI lo ejecuta cada semana.
- **La limpieza la comprueban herramientas que no escribimos.** `scripts/verify.py` limpia 13 archivos con secretos plantados. Después los revisa con exiftool, ffmpeg, LibreOffice y un rasterizador de PDF.
- **La extensión se prueba en Chromium real.** La web recibe el archivo limpio, nunca el original.
- **Binarios verificables.** GitHub Actions compila cada versión a la vista de todos, con sumas SHA-256 y atestaciones firmadas de procedencia. En Linux, la línea de comandos, el motor WebAssembly y la extensión salen **idénticos byte a byte** (`scripts/reproducible-build.sh`).
- **La ventana no tiene acceso a la red.** Su política de seguridad de contenido bloquea toda conexión externa. Todo el tráfico pasa por Arti, en Rust.

## Compilar y verificar

Necesita Rust (la versión está fijada en `rust-toolchain.toml`) y Node 22.

```bash
git clone https://github.com/Emilio2003s/valija && cd valija
cargo test --workspace                     # todos los crates
cargo build -p valija-cli
scripts/local-e2e.sh                       # enviar, leer y responder sin Tor, en segundos
scripts/tor-e2e.sh                         # lo mismo por la red Tor real, unos minutos
cd app && npm ci && npx tauri build        # app de escritorio
```

Línea de comandos:

```bash
valija revisar foto.jpg                    # lo que revela un archivo
valija limpiar foto.jpg carta.docx         # escribe foto.limpio.jpg y carta.limpio.docx
valija buzon crear --dir mi-buzon --nombre "Redacción Ejemplo"
valija buzon abrir --dir mi-buzon          # imprime la DIRECCIÓN y el CÓDIGO
valija enviar --a <direccion.onion> --codigo <codigo> --nombres-neutros informe.pdf
valija respuestas --a <direccion.onion>    # pide la frase en clave sin mostrarla
valija buzon leer --dir mi-buzon --salida recibidos
```

- Sin `--codigo`, `enviar` muestra el código del buzón y pide confirmarlo escribiendo «si».
- Para que el mensaje o la frase no queden en el historial de la terminal, pásalos por archivo o por la entrada estándar: `--mensaje-archivo -`, `--frase-archivo -`.
- El buzón acepta hasta 2 GiB en total y deja libre 1 GiB del disco. Se cambia con `quota_mib` y `reserve_mib` en su `config.json`.

Extensión del navegador: ejecuta `cargo install wasm-bindgen-cli --version 0.2.130 --locked && scripts/build-wasm.sh` y carga la carpeta `extension/` como extensión sin empaquetar.

```
crates/clean       motor de limpieza: detecta el formato, informa, quita y vuelve a revisar
crates/clean-wasm  el mismo motor en WebAssembly, para la extensión
crates/core        empaquetado, relleno, cifrado, frases en clave y el buzón en disco
crates/net         Tor (Arti) y el HTTP del buzón sobre el servicio onion
crates/cli         el comando valija
app/               app de escritorio (Tauri 2 + React), con YuNet sobre ONNX Runtime Web
extension/         extensión del navegador (Manifest V3)
scripts/           pruebas de punta a punta, verificación independiente, build reproducible
```

## Lo que viene

- Relevos, para que el buzón reciba con el equipo de la redacción apagado
- Puentes Snowflake y obfs4 para países que bloquean Tor
- Un retraso al azar antes de enviar, para que la hora no coincida con un turno de trabajo
- Una página para el navegador Tor, para enviar sin instalar nada
- Un USB arrancable reproducible
- Pruebas de uso con periodistas de Ecuador

## Contribuir

Se agradecen los avisos de errores, las traducciones y las revisiones de seguridad. Para informar de una vulnerabilidad, abre un aviso de seguridad privado en GitHub en lugar de un issue público.

Si Valija puede ayudar a alguien que conoces, **dale una estrella al repositorio y compártelo**. Así es como lo encuentran las redacciones y las fuentes.

## Licencia

MIT o Apache 2.0, a elección: [MIT](LICENSE-MIT), [Apache 2.0](LICENSE-APACHE). El material de terceros está en [NOTICE.md](NOTICE.md).

Presentado a [#cryptograFREE](https://cryptografree.org/) 2027 (RootedCON + Criptored).
