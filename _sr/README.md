# Sin Rastro

**Antes de compartir un archivo, mira lo que dice de ti.** · [English](README.en.md)

Las fotos, los documentos y los videos llevan datos ocultos: el lugar exacto donde se hizo la foto, el nombre de quien escribió el documento, el modelo del teléfono, la hora, el programa, versiones anteriores del texto, comentarios borrados. Sin Rastro los muestra en lenguaje sencillo, los quita con un clic, comprueba que ya no están y, si hace falta, tapa las caras de una foto. Todo pasa en tu equipo: no hay servidor, no se envía nada, no hay cuenta.

Pensado para periodistas, activistas, fuentes, abogadas, ONG y cualquiera que comparte archivos sensibles sin ser experto en seguridad.

![Demo: cargar archivos, ver lo que revelan, tapar caras y limpiar](docs/demo/demo.gif)

| Lo que revela | Tapar caras | Limpio y comprobado |
|---|---|---|
| ![](docs/screenshots/es-2-findings.png) | ![](docs/screenshots/es-3-faces.png) | ![](docs/screenshots/es-4-clean.png) |

## Qué hace

- **Muestra lo que delata cada archivo**, agrupado en preguntas que cualquiera entiende: *dónde*, *quién*, *con qué aparato*, *cuándo*, *con qué programa*, *datos ocultos*. Si hay coordenadas, lo dice con todas las letras.
- **Lo quita sin dañar el archivo.** Las fotos no se vuelven a comprimir (los píxeles quedan idénticos), los videos no se recodifican y los documentos se siguen abriendo en Word, LibreOffice o el lector de PDF.
- **Comprueba el resultado.** Después de limpiar, vuelve a analizar la copia y solo la marca como *Limpio* si ya no queda nada.
- **Tapa caras y zonas** (placas, nombres, notificaciones) con bloques sólidos. Un detector de caras corre en tu equipo; tú decides qué recuadros quedan. No usamos desenfoque ni pixelado porque a veces se pueden revertir.
- **Nunca toca el original.** Guarda una copia nueva (`foto.limpio.jpg`).

## Formatos

| Tipo | Formatos | Qué quita |
|---|---|---|
| Fotos | JPEG, PNG, WebP, GIF | EXIF (GPS, cámara, número de serie, fechas), XMP, IPTC, comentarios, miniaturas incrustadas, datos pegados al final (fotos «en movimiento»). Conserva la orientación y el perfil de color (si el perfil lleva un nombre personal, vacía solo sus textos). |
| Documentos | PDF | Autor, programa, fechas, XMP, identificadores, **versiones anteriores** (actualizaciones incrementales), adjuntos (también los asociados a páginas y anotaciones), JavaScript (al abrir, en páginas y anotaciones), autores de anotaciones, miniaturas de página y el EXIF de las fotos JPEG que lleva dentro, sin recomprimirlas. Los nombres de los campos de formulario se conservan. Rechaza PDF cifrados. |
| Office / LibreOffice | DOCX, XLSX, PPTX, ODT, ODS, ODP | Autor, última persona que lo modificó, empresa, plantilla, impresora, rutas de archivos, identificadores de revisión, autores de comentarios y cambios, texto borrado que guarda el control de cambios, variables y datos personalizados ocultos, macros, historial de libros compartidos, enlaces a rutas de tu equipo, y limpia las fotos que llevan dentro. Si una imagen interna no se puede limpiar (TIFF, HEIC), lo avisa en lugar de darlo por limpio. |
| Video y audio | MP4, MOV, M4A, MP3 | Ubicación, aparato, programa, fechas de creación, pistas de telemetría (GPS de cámaras de acción y drones), subtítulos con coordenadas, datos de fabricante (Canon, XMP) en cualquier nivel del archivo, etiquetas ID3/APE/Lyrics3 al principio y al final. Sin recodificar. |

HEIC/AVIF todavía no: la app lo dice en lugar de fingir que limpió.

## Tres formas de usarlo

1. **App de escritorio** (Windows, macOS, Linux). Arrastra los archivos a la ventana o pulsa *Elegir archivos*. Prueba primero con *Probar con archivos de ejemplo*.
2. **Extensión del navegador** (Chrome, Edge, Brave; Firefox en pruebas). Limpia cada foto o documento **en el momento de subirlo** a cualquier web (correo, redes, formularios) y avisa de lo que quitó. Se puede apagar desde su icono.
3. **Línea de comandos**, para automatizar o para redacciones:
   ```bash
   sinrastro inspect foto.jpg            # qué revela
   sinrastro clean foto.jpg carta.docx   # crea foto.clean.jpg y carta.clean.docx
   sinrastro clean --json -o limpios/ *.pdf
   ```
   Termina con código 1 si algo no se pudo limpiar, para usarlo en scripts.

## Guía rápida (para quien no es técnico)

1. Abre Sin Rastro y arrastra el archivo que vas a compartir.
2. Lee el resumen. Si dice **«Este archivo dice dónde se hizo»**, quien lo reciba puede ver el lugar exacto.
3. Si es una foto con personas, pulsa **Tapar caras y zonas**. Toca un recuadro para dejarlo sin tapar o arrastra para tapar otra cosa.
4. Pulsa **Limpiar**. Espera el sello **LIMPIO** y el mensaje *Comprobado*.
5. Pulsa **Guardar copias limpias** y comparte **la copia**, no el original.

**Lo que Sin Rastro no puede hacer.** No borra lo que se ve en la imagen ni lo que dice el texto. Tampoco oculta tu IP cuando subes el archivo ni la «huella» del sensor de tu cámara. Si tu vida o la de tu fuente depende de esto, combínalo con Tor o Tails y con una persona de confianza que revise el archivo.

## Por qué confiar en él

- **Sin red.** La app de escritorio no incluye código de red y su política de seguridad (CSP) bloquea cualquier conexión externa. La extensión no hace peticiones: el motor corre en WebAssembly dentro del navegador.
- **Un solo motor, probado.** El mismo núcleo en Rust limpia en la app, en la extensión y en la línea de comandos.
- **Verificación independiente.** `scripts/verify.py` limpia 13 archivos de prueba con datos plantados y los revisa **con herramientas que no escribimos**: `exiftool`, búsqueda de los textos secretos en UTF-8, Latin-1 y UTF-16 (también dentro de los ZIP), y comprueba que cada archivo sigue abriéndose con ffmpeg, LibreOffice, python-docx, openpyxl, python-pptx y un rasterizador de PDF, y que los píxeles no cambiaron.
- **Pruebas de extremo a extremo.** La extensión se prueba en Chromium real: el archivo que recibe la página ya está limpio.
- **Binarios verificables.** Ver abajo.

## Verificar una descarga

Cada versión se compila en GitHub Actions a partir de un commit público. Junto a cada archivo se publican sus sumas SHA-256 y una atestación firmada de procedencia:

```bash
sha256sum -c SHA256SUMS --ignore-missing
gh attestation verify Sin-Rastro_0.1.0_x64-setup.exe --repo Emilio2003s/sinrastro
```

**Compilación reproducible.** La herramienta de línea de comandos, el motor WebAssembly y la extensión salen idénticos byte a byte en cualquier máquina Linux: versión de Rust fijada (`rust-toolchain.toml`), dependencias fijadas (`Cargo.lock`, `--locked`), sin rutas absolutas y con fechas fijas. Compruébalo tú:

```bash
scripts/reproducible-build.sh    # imprime los SHA-256; compáralos con los publicados
```

La integración continua compila dos veces en carpetas distintas y falla si un solo byte cambia. En macOS y Windows el enlazador añade identificadores propios, así que allí no prometemos los mismos bytes; para esas descargas vale la atestación de procedencia.

## Compilar

Requisitos: Rust (la versión se instala sola con `rustup`), Node 22, `wasm-bindgen-cli 0.2.130`.

```bash
cargo install wasm-bindgen-cli --version 0.2.130 --locked
scripts/build-wasm.sh                      # motor WebAssembly para la app y la extensión
cargo test -p sinrastro-core -p sinrastro-cli
cargo install --path crates/cli --locked    # instala el comando sinrastro
cd app && npm ci
npx tauri dev                              # app de escritorio en modo desarrollo
npx tauri build                            # instaladores
```

Extensión: tras `scripts/build-wasm.sh`, carga la carpeta `extension/` como «extensión sin empaquetar» (Chrome: `chrome://extensions` → Modo desarrollador). Pruebas: `cd extension/test && npm ci && npx playwright install chromium && npm test`.

Verificación independiente (necesita exiftool, ffmpeg, LibreOffice, poppler y `pip install pillow python-docx openpyxl python-pptx`):

```bash
cargo build -p sinrastro-cli && python3 scripts/verify.py
```

## Estructura

```
crates/core   motor en Rust: detecta el formato, informa y limpia
crates/cli    herramienta de línea de comandos
crates/wasm   el motor compilado a WebAssembly
app/          app de escritorio (Tauri 2 + React); detector de caras YuNet con ONNX Runtime Web
extension/    extensión de navegador (Manifest V3)
scripts/      archivos de prueba, verificación independiente y compilación reproducible
```

## Licencia

A elección de quien lo use, [MIT](LICENSE-MIT) o [Apache 2.0](LICENSE-APACHE). Material de terceros en [NOTICE.md](NOTICE.md).

Proyecto presentado al concurso #cryptograFREE 2027 (RootedCON + Criptored).
