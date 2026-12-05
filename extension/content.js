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
        big: "Sin Rastro: archivo demasiado grande, no se limpió.",
        fail: "Sin Rastro no pudo limpiar este archivo. Revísalo antes de compartirlo.",
      }
    : {
        cleaned: (n, f) => `Sin Rastro removed ${n} ${n === 1 ? "item" : "items"} from ${f === 1 ? "your file" : `${f} files`} before upload.`,
        big: "Sin Rastro: file too large, not cleaned.",
        fail: "Sin Rastro could not clean this file. Check it before sharing.",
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
    let warn = null;
    const out = [];
    for (const f of files) {
      if (f.size > MAX) {
        warn = T.big;
        out.push(f);
        continue;
      }
      const data = new Uint8Array(await f.arrayBuffer());
      const r = await api.runtime.sendMessage({ type: "clean", data: toB64(data) }).catch(() => null);
      if (r?.ok && r.data) {
        out.push(new File([fromB64(r.data)], f.name, { type: f.type, lastModified: Date.now() }));
        removed += r.removed;
        changed++;
        if (r.leftover) warn = T.fail;
      } else {
        if (r && !r.ok && r.error && r.error.code !== "unsupported") warn = T.fail;
        out.push(f);
      }
    }
    if (changed) toast(T.cleaned(removed, changed));
    if (warn) toast(warn, true);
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

  // A small notice in a shadow root, so page styles cannot touch it.
  let host;
  function toast(text, warning = false) {
    if (!document.body) return;
    if (!host) {
      host = document.createElement("sinrastro-notice");
      host.attachShadow({ mode: "open" }).innerHTML = `<style>
        div{position:fixed;right:16px;bottom:16px;z-index:2147483647;max-width:360px;display:grid;gap:8px;font:15px/1.4 system-ui,sans-serif}
        p{margin:0;padding:12px 14px;border-radius:8px;background:#fff;color:#111316;box-shadow:0 10px 30px -10px rgba(0,0,0,.4);border-left:6px solid #1a2456}
        p.w{border-left-color:#b8321c}
        b{background:#ffe14d;padding:0 3px}
      </style><div></div>`;
      document.documentElement.appendChild(host);
    }
    const p = document.createElement("p");
    p.textContent = text;
    if (warning) p.className = "w";
    host.shadowRoot.querySelector("div").appendChild(p);
    setTimeout(() => p.remove(), 6000);
  }
})();
