# Modelo de amenazas de Valija

*English summary at the end.*

Valija protege a una **fuente** que envía documentos a una **redacción** (o a una ONG, o al canal de denuncias de una institución). Este documento dice con honestidad qué protege, qué no, y qué está hecho hoy.

## Piezas

| Pieza | Qué hace | Estándar usado |
|---|---|---|
| Buzón | La app de la redacción publica un servicio onion v3 y guarda lo recibido cifrado | Arti 0.49 (Tor en Rust) |
| Verificación | 8 palabras (88 bits) derivadas de la dirección onion y de la clave pública del buzón. El medio las publica; la fuente las compara antes de enviar, y el programa vuelve a comprobarlas justo antes de enviar | SHA-256 |
| Limpieza | Quita metadatos sin recomprimir y vuelve a comprobar | Motor propio (`crates/clean`) |
| Paquete | Todo (mensaje, archivos, clave de respuesta) en un paquete con relleno hasta tamaños fijos: 64 KiB × 4ᵏ | — |
| Cifrado | De extremo a extremo para la clave del buzón | age 0.13, destinatario híbrido post-cuántico ML-KEM-768 + X25519 |
| Marco en la red | El texto cifrado se envía en un marco de tamaño exacto (paquete + 64 KiB + 16 bytes por cada bloque de 64 KiB de age) con relleno aleatorio, para que el tamaño no varíe con la cabecera de age | — |
| Frase en clave | 7 palabras (77 bits) → Argon2id (64 MiB, 3 pasadas) → clave de respuesta y buzón de respuestas | Argon2id, age |
| Clave del buzón en disco | Cifrada con la frase de acceso de la redacción | age scrypt |

## Protege frente a

- **Quien vigila la red de la fuente** (proveedor, empresa, Estado): solo ve tráfico Tor. La fuente nunca se conecta directamente al buzón.
- **El propio buzón**: no conoce la IP de la fuente ni pide cuenta. Lo que guarda en disco es texto cifrado; sin la frase de acceso no se abre.
- **Quien se lleve el equipo del buzón**: los envíos y la clave están cifrados.
- **Suplantación del buzón**: si un atacante difunde otra dirección, su código de verificación no coincide con el que publicó el medio. Con 8 palabras (88 bits), fabricar otra clave cuyo código coincida exigiría del orden de 2⁸⁸ intentos, fuera del alcance incluso de un Estado. La app pide a la fuente que lo compare y, al enviar, comprueba en el núcleo (no solo en la interfaz) que el buzón al que llega tiene el código confirmado. La herramienta de línea de comandos se niega a enviar si `--codigo` no coincide, y sin `--codigo` pide confirmarlo en la terminal o no envía (probado en `scripts/tor-e2e.sh`). Al comparar no cuentan tildes, ñ, mayúsculas ni separadores.
- **Quien analice el archivo recibido**: GPS, autor, aparato, historial de PDF y Office, quitados con el motor de limpieza (`crates/clean`). Nombres de archivo neutros opcionales. Un archivo que Valija no sabe limpiar (HEIC, TIFF, ZIP, texto…) o que no se pudo limpiar no sale salvo que la fuente lo acepte expresamente (`--forzar` o «Enviarlos igualmente», comprobado también en el núcleo de la app).
- **Nombres de archivo engañosos**: al guardar lo recibido se quitan los caracteres invisibles o de control de dirección (U+202E, U+200B, separadores de línea, espacios no ASCII), los puntos y espacios finales, y se renombran los nombres reservados de Windows (CON, NUL.txt, COM1…). Los archivos descifrados se crean con permisos 0600 y sus carpetas con 0700.
- **Correlación por tamaño**: todos los envíos de un mismo rango pesan exactamente lo mismo en la red y en disco.
- **Un ordenador cuántico futuro** que guarde hoy el tráfico: el cifrado de los paquetes es híbrido post-cuántico.

## No protege frente a

- Un equipo de la fuente ya infectado con software espía, o administrado por su empresa. Valija **avisa** si detecta administración (MDM, dominio) o si el archivo está en una carpeta que se sincroniza con la nube, pero no puede garantizar que un equipo esté limpio.
- Lo que dice el contenido: estilo de redacción, datos que solo conoce la fuente, marcas de agua invisibles que su empresa haya puesto en el documento.
- Un adversario capaz de observar a la vez la entrada y la salida de toda la red Tor.
- Una redacción descuidada que revele la identidad.
- La frase en clave anotada en un lugar inseguro.
- Hoy, el envío y la recepción necesitan que el buzón esté encendido (los relevos asíncronos llegan en el MVP).
- **Limpiar** no borra lo que se ve en la imagen ni lo que dice el texto, ni la «huella» del sensor de la cámara. Tapar caras es una ayuda: el detector puede no ver una cara de perfil, pequeña o tapada; la persona revisa la foto y puede tapar zonas a mano.
- La **extensión del navegador** limpia lo que se sube por los selectores y arrastres de archivos de las webs; una web puede leer un archivo por otras vías que la extensión no ve (ver `extension/README.md`). Tampoco oculta la IP de quien sube el archivo.

## Decisiones

- **Nada de criptografía propia.** Solo age, Tor (Arti), Argon2id y SHA-256.
- **La fuente solo usa el cliente Tor**, la parte más madura de Arti. El estado de Tor de la fuente vive en una carpeta temporal que se borra al cerrar la app (de forma explícita al salir, porque el sistema de ventanas termina el proceso sin ejecutar destructores); si la app se cuelga o se mata, la carpeta que quede se borra al arrancar la siguiente vez. En la CLI, la fuente usa una carpeta temporal que se borra al terminar la orden, salvo que se le dé `--tor-dir`; si se interrumpe con Ctrl-C puede quedar en la carpeta temporal del sistema (`valija-cli-fuente-*`).
- **El buzón acepta envíos sin secreto previo**: cualquier fuente desconocida debe poder escribir. Por eso:
  - limita el tamaño (256 MiB) y solo acepta marcos de tamaño válido con una cabecera de age bien formada;
  - guarda cada subida en disco a medida que llega, sin tenerla en memoria, y comprueba antes del primer byte que cabe en la cuota del buzón (2 GiB por defecto, `quota_mib` en `config.json`) y que deja libre una reserva del disco (1 GiB, `reserve_mib`);
  - atiende como mucho 32 conexiones; cada una debe enviar sus cabeceras en 30 s, se cierra tras 60 s sin mover datos y, pasado el primer minuto, debe mantener al menos 8 KiB/s;
  - no envía la cabecera HTTP `Date`, que revelaría el reloj del equipo de la redacción.
- **Las carpetas del buzón** (`inbox/`, `incoming/`, `replies/`) son 0700 y sus archivos 0600 en Unix; las de versiones anteriores se corrigen al abrir el buzón.
- **Secretos en la línea de órdenes**: `--frase`, `VALIJA_FRASE`, `--mensaje` y `--texto` quedan en el historial de la shell o a la vista de otros procesos. La CLI ofrece `--frase-archivo`, `--mensaje-archivo` y `--texto-archivo` (con `-` lee la entrada estándar) y, en `respuestas`, pide la frase sin mostrarla. La frase de acceso de la redacción sigue pudiendo darse en `VALIJA_CLAVE`, pensada para pruebas.
- **La salida de la CLI se filtra**: los mensajes, nombres y errores que vienen del otro lado se muestran sin caracteres de control C0/C1 ni de dirección bidi, para que no puedan manejar la terminal.
- **Limpiar es local.** El modo Limpiar de la app y `valija revisar` / `valija limpiar` no abren ninguna conexión: el archivo se lee, se limpia y se vuelve a revisar en el equipo. El detector de caras (YuNet en ONNX Runtime Web) va dentro de la app. La copia limpia nunca sobrescribe un archivo existente y el original no se toca, salvo `--en-su-sitio` en la CLI, que escribe en un temporal y lo renombra.
- **Tapar con bloques sólidos**, no con desenfoque ni pixelado, que a veces se pueden revertir. La foto tapada se vuelve a codificar y luego pasa por el mismo motor de limpieza.
- **El TLS de los enlaces Tor usa `ring`**, que no tiene intercambio post-cuántico. La protección post-cuántica de Valija está en age, por encima de Tor.

## Riesgos aceptados

- **Llenar el buzón**: cualquiera puede enviar paquetes cifrados de verdad (basura cifrada para la clave pública del buzón) hasta agotar la cuota. El buzón no puede distinguirlos sin la clave. Lo que se consigue es que deje de aceptar envíos hasta que la redacción guarde y borre lo recibido; no se llena el disco ni se agota la memoria.
- **Ocupar las conexiones**: un atacante con ancho de banda puede mantener ocupadas las 32 conexiones enviando a 8 KiB/s o más. Le cuesta ancho de banda sostenido por Tor y cada conexión termina cuando acaba su subida.
- **La clave del servicio onion está sin cifrar** en el almacén de claves de Arti, dentro de la carpeta del buzón (`tor/`), para que el buzón pueda arrancar sin pedir la frase. Quien se lleve el equipo puede **suplantar la dirección** del buzón (publicarla desde otro equipo), pero **no puede descifrar** nada: los envíos y la clave del buzón siguen cifrados con la frase de acceso, y lo que llegue a un buzón suplantado va cifrado para la clave del buzón auténtico. Si se pierde el equipo, conviene crear un buzón nuevo y publicar la nueva dirección y el nuevo código.
- **El orden de llegada** se guarda en la fecha de los archivos del disco del buzón; hacia fuera solo se revela el orden de las respuestas, no la hora.

## Estado (diciembre de 2026)

Hecho y probado: buzón onion, envío por la red Tor real, verificación del buzón, limpieza, paquetes de tamaño fijo, cifrado post-cuántico, frase en clave y respuestas, aviso de equipo administrado y de carpeta en la nube, app de escritorio.

En el plan del MVP (10-feb-2027): relevos asíncronos, puentes Snowflake y obfs4, «modo maleta» (esteganografía, solo frente a revisión casual), borrado de rastros, envío retardado al azar, página para el navegador Tor, USB arrancable reproducible.

---

## English summary

Valija protects a source sending documents to a newsroom. The mailbox is a v3 onion service run by the newsroom's desktop app (Arti). Packages are cleaned by Valija's own engine (`crates/clean`), padded to fixed sizes, encrypted with age to a hybrid post-quantum recipient (ML-KEM-768 + X25519) and sent over Tor in exact-size frames. The source gets a 7-word codename (77 bits, Argon2id) that derives a reply key, so the conversation continues without accounts. An 8-word (88-bit) verification code binds the onion address to the mailbox key; the app asks the source to compare it and checks it again in its core before sending, and the command-line tool refuses to send if it does not match (or, without `--codigo`, asks for confirmation at a terminal). The mailbox streams uploads to disk under a total quota (2 GiB by default) and a free-disk reserve, closes idle or trickling connections, and sends no `Date` header. Files Valija cannot clean only leave with the source's explicit consent. Accepted risks: anyone can fill the quota with validly encrypted junk (the mailbox then refuses new uploads until the newsroom clears it), and the onion service key is stored unencrypted in Arti's keystore, so whoever takes the mailbox computer can impersonate its address but cannot decrypt anything.

It does **not** protect against an already compromised or company-managed computer (it warns when it detects management or cloud-synced folders), the content of the documents itself, a global passive adversary watching all of Tor, or a careless newsroom. No custom cryptography is used.
