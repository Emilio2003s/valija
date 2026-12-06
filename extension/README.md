# Extensión de Valija: qué cubre y qué no

*[English below](#sin-rastro-extension-what-it-covers-and-what-it-does-not)*

La extensión protege contra la **fuga accidental** de metadatos en webs normales: correo, redes, formularios. No hace peticiones de red; el motor corre en WebAssembly dentro del navegador. Las pruebas (`cd extension/test && npm test`) cubren cada caso marcado con ✓ en Chromium.

## Cubierto

- ✓ `<input type="file">` normal, aunque la página escuche `change` en `window` en fase de captura: el script entra en `document_start`, antes que cualquier script de la página, y sus oyentes van primero. Mientras se limpia, el campo queda vacío para que la página no lea el original.
- ✓ Campos dentro de *shadow roots* abiertos y cerrados.
- ✓ Campos dentro de iframes `srcdoc` (probado); por las mismas reglas (`match_about_blank`, `match_origin_as_fallback`) también `about:blank` y `blob:`, sin prueba propia.
- ✓ Campos que nunca se añaden a la página y se abren con `click()` o `showPicker()`: un script en el mundo de la página los mete, ocultos, en el documento antes de abrirlos.
- ✓ Arrastrar y soltar.
- ✓ Pegar archivos (por ejemplo, una captura de pantalla).
- ✓ Si un archivo se sube sin limpiar (tipo no compatible, demasiado grande, fallo del motor) o quedan datos, aparece un aviso que no se cierra solo.

## No cubierto (riesgo aceptado)

- **`showOpenFilePicker()`** y el resto de la API File System Access, y los archivos soltados que la página lee con `getAsFileSystemHandle()`: la página lee el archivo del disco sin pasar por ningún evento que la extensión pueda interceptar.
- **Una web diseñada para quedarse con el original.** La extensión no es una barrera contra la propia web a la que subes el archivo. Una página hostil puede, por ejemplo:
  - escuchar en un *shadow root* suyo antes de que llegue el primer evento;
  - abrir un campo no añadido a la página con un clic sintético en lugar de `click()`;
  - meter el campo en un iframe `data:`, donde no se inyectan scripts.
  
  Además, puede detectar que la extensión está instalada (por ejemplo, por el aviso en pantalla). Si no confías en la web, limpia el archivo antes con la app de escritorio.
- **Webs que solo aceptan eventos `isTrusted`.** La extensión entrega la copia limpia volviendo a disparar `input` / `change` / `drop` / `paste`, y esos eventos no son "de confianza". Una web que los ignore no recibirá el archivo: falla la subida, pero no se filtra nada.
- **Pegado nativo.** Al pegar archivos, la extensión cancela el pegado original y entrega uno sintético. Si la página no gestiona el pegado por su cuenta (por ejemplo, un campo editable simple), el navegador no insertará la imagen.
- **Firefox** está en pruebas: las pruebas automáticas solo corren en Chromium.

---

# Valija browser extension: what it covers and what it does not

The extension protects against **accidental** metadata leaks on ordinary websites: mail, social networks, forms. It makes no network requests; the engine runs as WebAssembly inside the browser. The tests (`cd extension/test && npm test`) cover each case marked ✓ in Chromium.

## Covered

- ✓ A normal `<input type="file">`, even when the page listens for `change` on `window` in the capture phase: the script starts at `document_start`, before any page script, so its listeners run first. While cleaning, the input is emptied so the page cannot read the original.
- ✓ Inputs inside open and closed shadow roots.
- ✓ Inputs inside `srcdoc` iframes (tested); by the same rules (`match_about_blank`, `match_origin_as_fallback`) also `about:blank` and `blob:`, without a test of their own.
- ✓ Inputs never added to the page and opened with `click()` or `showPicker()`: a script in the page's world puts them, hidden, into the document before they open.
- ✓ Drag and drop.
- ✓ Pasting files (a screenshot, for example).
- ✓ If a file is uploaded without cleaning (unsupported type, too large, engine failure) or data is left in it, a notice appears and stays until it is closed.

## Not covered (accepted risk)

- **`showOpenFilePicker()`** and the rest of the File System Access API, and dropped files the page reads with `getAsFileSystemHandle()`: the page reads the file from disk without any event the extension can intercept.
- **A website built to keep the original.** The extension is not a barrier against the very site you upload to. A hostile page can, for example:
  - listen on a shadow root of its own before the first event arrives;
  - open an input that is not in the page with a synthetic click instead of `click()`;
  - put the input in a `data:` iframe, where no scripts are injected.
  
  It can also tell that the extension is installed (from the on-screen notice, for example). If you don't trust the site, clean the file first with the desktop app.
- **Sites that only accept `isTrusted` events.** The extension hands over the clean copy by re-firing `input` / `change` / `drop` / `paste`, and those events are not "trusted". A site that ignores them won't receive the file: the upload fails, but nothing leaks.
- **Native paste.** When files are pasted, the extension cancels the original paste and delivers a synthetic one. If the page does not handle paste itself (a plain editable field, for example), the browser won't insert the image.
- **Firefox** is in testing: automated tests run in Chromium only.
