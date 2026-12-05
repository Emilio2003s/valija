# Modelo de amenazas de Valija

*English summary at the end.*

Valija protege a una **fuente** que envía documentos a una **redacción** (o a una ONG, o al canal de denuncias de una institución). Este documento dice con honestidad qué protege, qué no, y qué está hecho hoy.

## Piezas

| Pieza | Qué hace | Estándar usado |
|---|---|---|
| Buzón | La app de la redacción publica un servicio onion v3 y guarda lo recibido cifrado | Arti 0.49 (Tor en Rust) |
| Verificación | 5 palabras derivadas de la dirección onion y de la clave pública del buzón. El medio las publica; la fuente las compara antes de enviar | SHA-256 |
| Limpieza | Quita metadatos sin recomprimir y vuelve a comprobar | Sin Rastro |
| Paquete | Todo (mensaje, archivos, clave de respuesta) en un paquete con relleno hasta tamaños fijos: 64 KiB × 4ᵏ | — |
| Cifrado | De extremo a extremo para la clave del buzón | age 0.13, destinatario híbrido post-cuántico ML-KEM-768 + X25519 |
| Marco en la red | El texto cifrado se envía en un marco de tamaño exacto (paquete + 64 KiB) con relleno aleatorio, para que el tamaño no varíe con la cabecera de age | — |
| Frase en clave | 7 palabras (77 bits) → Argon2id (64 MiB, 3 pasadas) → clave de respuesta y buzón de respuestas | Argon2id, age |
| Clave del buzón en disco | Cifrada con la frase de acceso de la redacción | age scrypt |

## Protege frente a

- **Quien vigila la red de la fuente** (proveedor, empresa, Estado): solo ve tráfico Tor. La fuente nunca se conecta directamente al buzón.
- **El propio buzón**: no conoce la IP de la fuente ni pide cuenta. Lo que guarda en disco es texto cifrado; sin la frase de acceso no se abre.
- **Quien se lleve el equipo del buzón**: los envíos y la clave están cifrados.
- **Suplantación del buzón**: si un atacante difunde otra dirección, su código de verificación no coincide con el que publicó el medio. La app pide a la fuente que lo compare antes de continuar, y la herramienta de línea de comandos se niega a enviar si no coincide (probado en `scripts/tor-e2e.sh`).
- **Quien analice el archivo recibido**: GPS, autor, aparato, historial de PDF y Office, quitados con Sin Rastro. Nombres de archivo neutros opcionales.
- **Correlación por tamaño**: todos los envíos de un mismo rango pesan exactamente lo mismo en la red y en disco.
- **Un ordenador cuántico futuro** que guarde hoy el tráfico: el cifrado de los paquetes es híbrido post-cuántico.

## No protege frente a

- Un equipo de la fuente ya infectado con software espía, o administrado por su empresa. Valija **avisa** si detecta administración (MDM, dominio) o si el archivo está en una carpeta que se sincroniza con la nube, pero no puede garantizar que un equipo esté limpio.
- Lo que dice el contenido: estilo de redacción, datos que solo conoce la fuente, marcas de agua invisibles que su empresa haya puesto en el documento.
- Un adversario capaz de observar a la vez la entrada y la salida de toda la red Tor.
- Una redacción descuidada que revele la identidad.
- La frase en clave anotada en un lugar inseguro.
- Hoy, el envío y la recepción necesitan que el buzón esté encendido (los relevos asíncronos llegan en el MVP).

## Decisiones

- **Nada de criptografía propia.** Solo age, Tor (Arti), Argon2id y SHA-256.
- **La fuente solo usa el cliente Tor**, la parte más madura de Arti. El estado de Tor de la fuente vive en una carpeta temporal que se borra al cerrar la app.
- **El buzón acepta envíos sin secreto previo**: cualquier fuente desconocida debe poder escribir. Por eso limita el tamaño (256 MiB), las conexiones simultáneas (32) y solo acepta marcos de tamaño válido.
- **El TLS de los enlaces Tor usa `ring`**, que no tiene intercambio post-cuántico. La protección post-cuántica de Valija está en age, por encima de Tor.

## Estado (diciembre de 2026)

Hecho y probado: buzón onion, envío por la red Tor real, verificación del buzón, limpieza, paquetes de tamaño fijo, cifrado post-cuántico, frase en clave y respuestas, aviso de equipo administrado y de carpeta en la nube, app de escritorio.

En el plan del MVP (10-feb-2027): relevos asíncronos, puentes Snowflake y obfs4, «modo maleta» (esteganografía, solo frente a revisión casual), borrado de rastros, envío retardado al azar, página para el navegador Tor, USB arrancable reproducible.

---

## English summary

Valija protects a source sending documents to a newsroom. The mailbox is a v3 onion service run by the newsroom's desktop app (Arti). Packages are cleaned with Sin Rastro, padded to fixed sizes, encrypted with age to a hybrid post-quantum recipient (ML-KEM-768 + X25519) and sent over Tor in exact-size frames. The source gets a 7-word codename (77 bits, Argon2id) that derives a reply key, so the conversation continues without accounts. A 5-word verification code binds the onion address to the mailbox key; the app asks the source to compare it before continuing, and the command-line tool refuses to send if it does not match.

It does **not** protect against an already compromised or company-managed computer (it warns when it detects management or cloud-synced folders), the content of the documents itself, a global passive adversary watching all of Tor, or a careless newsroom. No custom cryptography is used.
