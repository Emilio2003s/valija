// Sin Rastro — content script. Catches files the moment you pick or drop them on any
// web page, has them cleaned locally, and hands the clean copies to the page instead.
(() => {
  const api = globalThis.browser ?? globalThis.chrome;
  const MAX = 150 * 1024 * 1024; // larger files are left alone (and the person is told)
  const ours = new WeakSet(); // events we dispatch ourselves
  const busy = new WeakSet(); // inputs being processed
  let enabled = true;
  const es = (navigator.language || "").toLowerCase().startsWith("es");
  const T = es
    ? {
        cleaned: (n, f) => `Sin Rastro quitó ${n} ${n === 1 ? "dato" : "datos"} de ${f === 1 ? "tu archivo" : `${f} archivos`} antes de subir${f === 1 ? "lo" : "los"}.`,
        big: (f) => `Sin Rastro no limpió «${f}»: es demasiado grande. Se subió tal cual, con sus datos.`,
        unsupported: (f) => `Sin Rastro no sabe limpiar «${f}» (tipo de archivo no compatible). Se subió tal cual: revísalo antes de compartirlo.`,
        fail: (f) => `Sin Rastro no pudo limpiar «${f}». Se subió tal cual: revísalo antes de compartirlo.`,
        leftover: (f) => `Sin Rastro limpió «${f}», pero quedan datos que no pudo quitar. Revísalo antes de compartirlo.`,
        close: "Cerrar aviso",
      }
    : {
        cleaned: (n, f) => `Sin Rastro removed ${n} ${n === 1 ? "item" : "items"} from ${f === 1 ? "your file" : `${f} files`} before upload.`,
        big: (f) => `Sin Rastro did not clean "${f}": it is too large. It was uploaded as is, with its data.`,
        unsupported: (f) => `Sin Rastro can't clean "${f}" (unsupported file type). It was uploaded as is: check it before sharing.`,
        fail: (f) => `Sin Rastro could not clean "${f}". It was uploaded as is: check it before sharing.`,
        leftover: (f) => `Sin Rastro cleaned "${f}", but some data could not be removed. Check it before sharing.`,
        close: "Close notice",
      };

  api.storage?.local.get("enabled").then?.((v) => (enabled = v.enabled !== false));
  api.storage?.onChanged?.addListener((c) => c.enabled && (enabled = c.enabled.newValue !== false));

  const toB64 = (u8) => {
    let s = "";
    for (let i = 0; i < u8.length; i += 0x8000) s += String.fromCharCode.apply(null, u8.subarray(i, i + 0x8000));
    return btoa(s);
  };
  const fromB64 = (b64) => Uint8Array.from(atob(b64), (c) => c.charCodeAt(0));

  async function cleanFiles(files) {
    let removed = 0;
    let changed = 0;
    const warns = [];
    const out = [];
    for (const f of files) {
      if (f.size > MAX) {
        warns.push(T.big(f.name));
        out.push(f);
        continue;
      }
      const data = new Uint8Array(await f.arrayBuffer());
      const r = await api.runtime.sendMessage({ type: "clean", data: toB64(data) }).catch(() => null);
      if (r?.ok && r.data) {
        out.push(new File([fromB64(r.data)], f.name, { type: f.type, lastModified: Date.now() }));
        removed += r.removed;
        changed++;
        if (r.leftover) warns.push(T.leftover(f.name));
      } else {
        // Nothing to remove is fine; anything else means the file goes up uncleaned: say so.
        if (!r?.ok) warns.push(r?.error?.code === "unsupported" ? T.unsupported(f.name) : T.fail(f.name));
        out.push(f);
      }
    }
    if (changed) toast(T.cleaned(removed, changed));
    warns.forEach((w) => toast(w, true));
    return { out, changed };
  }

  function fileList(files) {
    const dt = new DataTransfer();
    files.forEach((f) => dt.items.add(f));
    return dt;
  }

  // <input type="file">: hold the page's input/change events, clean, then replay them.
  const onInputEvent = async (e) => {
    const el = e.target;
    if (!enabled || ours.has(e) || !(el instanceof HTMLInputElement) || el.type !== "file" || !el.files?.length) return;
    e.stopImmediatePropagation();
    if (e.type === "input" || busy.has(el)) return; // "change" does the work
    busy.add(el);
    try {
      const { out, changed } = await cleanFiles([...el.files]);
      if (changed) el.files = fileList(out).files;
    } finally {
      busy.delete(el);
      for (const type of ["input", "change"]) {
        const ev = new Event(type, { bubbles: true });
        ours.add(ev);
        el.dispatchEvent(ev);
      }
    }
  };
  document.addEventListener("input", onInputEvent, true);
  document.addEventListener("change", onInputEvent, true);

  // Drag and drop onto the page.
  window.addEventListener(
    "drop",
    async (e) => {
      if (!enabled || ours.has(e) || !e.dataTransfer?.files?.length) return;
      e.stopImmediatePropagation();
      e.preventDefault();
      const target = e.target;
      const { out } = await cleanFiles([...e.dataTransfer.files]);
      const ev = new DragEvent("drop", {
        bubbles: true,
        cancelable: true,
        composed: true,
        clientX: e.clientX,
        clientY: e.clientY,
        dataTransfer: fileList(out),
      });
      ours.add(ev);
      target.dispatchEvent(ev);
    },
    true,
  );

  // A small notice in a shadow root, so page styles cannot touch it. Information fades
  // after a few seconds; warnings stay until the person closes them.
  let host;
  function toast(text, warning = false) {
    if (!document.body) return;
    if (!host) {
      host = document.createElement("sinrastro-notice");
      host.attachShadow({ mode: "open" }).innerHTML = `<style>
        div{position:fixed;right:16px;bottom:16px;z-index:2147483647;max-width:360px;display:grid;gap:8px;font:15px/1.4 system-ui,sans-serif}
        p{margin:0;padding:12px 14px;border-radius:8px;background:#fff;color:#111316;box-shadow:0 10px 30px -10px rgba(0,0,0,.4);border-left:6px solid #1a2456}
        p.w{border-left-color:#b8321c;display:flex;gap:10px;align-items:flex-start}
        p.w span{flex:1}
        button{flex:none;border:0;background:none;font:22px/1 system-ui,sans-serif;color:#586174;cursor:pointer;padding:0 2px}
        button:hover{color:#111316}
        button:focus-visible{outline:3px solid #1a2456;outline-offset:2px}
        b{background:#ffe14d;padding:0 3px}
      </style><div></div>`;
      document.documentElement.appendChild(host);
    }
    const p = document.createElement("p");
    host.shadowRoot.querySelector("div").appendChild(p);
    if (warning) {
      p.className = "w";
      p.setAttribute("role", "alert");
      const span = document.createElement("span");
      span.textContent = text;
      const close = document.createElement("button");
      close.type = "button";
      close.textContent = "×";
      close.setAttribute("aria-label", T.close);
      close.addEventListener("click", () => p.remove());
      p.append(span, close);
    } else {
      // Fill a live region that already exists, so screen readers announce it.
      p.setAttribute("role", "status");
      setTimeout(() => (p.textContent = text), 50);
      setTimeout(() => p.remove(), 6000);
    }
  }
})();
