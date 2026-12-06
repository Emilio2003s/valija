// Valija — background worker. Runs the Rust core (WebAssembly) on the files the
// content script intercepts. Files never leave the browser: no network requests are made.
import init, { clean, inspect } from "./wasm/valija_clean_wasm.js";

const api = globalThis.browser ?? globalThis.chrome;
let ready = null;
const load = () => (ready ??= init({ module_or_path: api.runtime.getURL("wasm/valija_clean_wasm_bg.wasm") }));

const toB64 = (u8) => {
  let s = "";
  for (let i = 0; i < u8.length; i += 0x8000) s += String.fromCharCode.apply(null, u8.subarray(i, i + 0x8000));
  return btoa(s);
};
const fromB64 = (b64) => Uint8Array.from(atob(b64), (c) => c.charCodeAt(0));

async function handle(msg) {
  if (msg?.type === "state") {
    const { enabled = true, cleaned = 0, removed = 0 } = await api.storage.local.get(["enabled", "cleaned", "removed"]);
    return { enabled, cleaned, removed };
  }
  if (msg?.type !== "clean") return null;
  await load();
  const bytes = fromB64(msg.data);
  let report;
  try {
    report = JSON.parse(inspect(bytes));
  } catch {
    ready = null;
    return { ok: false };
  }
  if (!report.ok) return { ok: false, error: report.error };
  const found = report.report.findings.length;
  if (found === 0) return { ok: true, unchanged: true, removed: 0 };
  try {
    const out = clean(bytes);
    const after = JSON.parse(inspect(out));
    const { cleaned = 0, removed = 0 } = await api.storage.local.get(["cleaned", "removed"]);
    await api.storage.local.set({ cleaned: cleaned + 1, removed: removed + found });
    return { ok: true, data: toB64(out), removed: found, leftover: after.ok ? after.report.findings.length : 0 };
  } catch (e) {
    let error = { code: "malformed" };
    try {
      error = JSON.parse(e);
    } catch {
      ready = null;
    }
    return { ok: false, error };
  }
}

api.runtime.onMessage.addListener((msg, _sender, reply) => {
  handle(msg).then(reply, () => reply({ ok: false }));
  return true; // async reply
});
