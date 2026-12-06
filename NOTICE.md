# Terceros / Third parties

Valija se distribuye bajo MIT o Apache-2.0, a elección. Usa, sin modificarlos:

- [Arti](https://gitlab.torproject.org/tpo/core/arti) (The Tor Project, MIT o Apache-2.0): conexión a Tor y servicio onion.
- [age](https://github.com/str4d/rage) (MIT o Apache-2.0): cifrado, con destinatarios híbridos post-cuánticos ML-KEM-768 + X25519.
- Lista de palabras BIP-39 en español, vía el crate `bip39` (CC0-1.0).
- Detector de caras YuNet (`face_detection_yunet_2023mar.onnx`, OpenCV Zoo, MIT), en `app/public/models/`.
- ONNX Runtime Web (Microsoft, MIT): ejecuta YuNet dentro de la app, sin red.
- Foto de ejemplo `app/public/samples/foto-reunion.jpg`: retrato de la tripulación de la Expedición 64, NASA (dominio público). Los metadatos de GPS y autor que lleva son **falsos**, añadidos por nosotros para la demo.
- Todas las personas, lugares y empresas de `tests/fixtures/` son ficticios.
- La app usa las fuentes del sistema; no incluye tipografías de terceros.

Otras dependencias, todas sin modificar, tienen licencias permisivas distintas de MIT/Apache-2.0:
- MPL-2.0: `cssparser`, `cssparser-macros`, `selectors`, `dtoa-short` y `option-ext`. Se enlazan sin cambios; su código fuente está en crates.io.
- BSD-2/3-Clause, ISC, Zlib, Unicode-3.0, BSL-1.0, Unlicense y CC0-1.0: entre otras, `curve25519-dalek`, `ed25519-dalek`, `x25519-dalek`, `subtle`, `zstd`, `rustls-webpki`, `kamadak-exif` y los crates ICU.

La lista completa con sus licencias sale de `cargo metadata` o de `cargo about`.
