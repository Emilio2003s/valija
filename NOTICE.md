# Terceros / Third parties

Valija se distribuye bajo MIT o Apache-2.0, a elección. Usa, sin modificarlos:

- [Arti](https://gitlab.torproject.org/tpo/core/arti) (The Tor Project, MIT o Apache-2.0): conexión a Tor y servicio onion.
- [age](https://github.com/str4d/rage) (MIT o Apache-2.0): cifrado, con destinatarios híbridos post-cuánticos ML-KEM-768 + X25519.
- [Sin Rastro](https://github.com/Emilio2003s/sinrastro) (MIT o Apache-2.0): limpieza de metadatos.
- Lista de palabras BIP-39 en español, vía el crate `bip39` (CC0-1.0).
- La app usa las fuentes del sistema; no incluye tipografías de terceros.

Otras dependencias, todas sin modificar, tienen licencias permisivas distintas de MIT/Apache-2.0:
- MPL-2.0: `cssparser`, `cssparser-macros`, `selectors`, `dtoa-short` y `option-ext`. Se enlazan sin cambios; su código fuente está en crates.io.
- BSD-2/3-Clause, ISC, Zlib, Unicode-3.0, BSL-1.0, Unlicense y CC0-1.0: entre otras, `curve25519-dalek`, `ed25519-dalek`, `x25519-dalek`, `subtle`, `zstd`, `rustls-webpki`, `kamadak-exif` y los crates ICU.

La lista completa con sus licencias sale de `cargo metadata` o de `cargo about`.
