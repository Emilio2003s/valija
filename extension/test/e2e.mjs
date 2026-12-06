// End-to-end test: loads the unpacked extension in Chromium, uploads fixtures through a
// normal <input type="file"> and a drop zone, and checks what the page actually receives.
import { chromium } from "playwright";
import http from "node:http";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import path from "node:path";
import os from "node:os";

const here = path.dirname(fileURLToPath(import.meta.url));
const ext = path.resolve(here, "..");
const fixtures = path.resolve(here, "../../tests/fixtures");
const SECRETS = ["María", "Pérez", "ACME", "Cuenca", "Diario El Ejemplo", "mperez"];

const page_html = `<!doctype html><meta charset="utf-8"><title>upload</title>
<input type="file" id="f" multiple>
<div id="drop" style="width:300px;height:200px;border:1px solid">drop</div>
<input type="file" id="spied">
<closed-up></closed-up>
<open-up></open-up>
<button id="detached">upload</button>
<div id="paste" contenteditable="true">paste here</div>
<iframe id="fr" srcdoc='<input type="file" id="inner"><script>document.getElementById("inner").addEventListener("change", (e) => parent.keep(e.target.files, "srcdoc"))<\/script>'></iframe>
<script>
  window.got = [];
  const keep = async (files, via) => { for (const f of files) window.got.push({ via, name: f.name, bytes: Array.from(new Uint8Array(await f.arrayBuffer())) }); };
  window.keep = keep;
  // (a) a page listening on window in the capture phase, as early as a page can
  window.addEventListener("change", (e) => e.target.id === "spied" && keep(e.target.files, "window-capture"), true);
  // (b) file inputs inside shadow roots, closed and open
  for (const mode of ["closed", "open"]) {
    customElements.define(mode + "-up", class extends HTMLElement {
      constructor() {
        super();
        const root = this.attachShadow({ mode });
        root.innerHTML = '<input type="file">';
        const i = root.querySelector("input");
        i.addEventListener("change", () => keep(i.files, mode + "-shadow"));
        window[mode + "Input"] = i;
      }
    });
  }
  // an input that is never added to the page, opened from a button
  document.getElementById("detached").addEventListener("click", () => {
    const i = document.createElement("input");
    i.type = "file";
    i.onchange = () => keep(i.files, "detached");
    i.click();
  });
  document.getElementById("paste").addEventListener("paste", (e) => { e.preventDefault(); keep(e.clipboardData.files, "paste"); });
  document.getElementById("f").addEventListener("change", (e) => keep(e.target.files, "input"));
  const d = document.getElementById("drop");
  d.addEventListener("dragover", (e) => e.preventDefault());
  d.addEventListener("drop", (e) => { e.preventDefault(); keep(e.dataTransfer.files, "drop"); });
</script>`;

const server = http.createServer((_q, r) => r.writeHead(200, { "content-type": "text/html" }).end(page_html));
await new Promise((r) => server.listen(0, "127.0.0.1", r));
const url = `http://127.0.0.1:${server.address().port}/`;

const ctx = await chromium.launchPersistentContext(path.join(os.tmpdir(), `sinrastro-e2e-${Date.now()}`), {
  channel: "chromium",
  headless: true,
  args: [`--disable-extensions-except=${ext}`, `--load-extension=${ext}`],
});
let failures = 0;
const check = (cond, msg) => {
  console.log(`${cond ? "OK  " : "FAIL"} ${msg}`);
  if (!cond) failures++;
};
const leaks = (bytes) => {
  const buf = Buffer.from(bytes);
  return SECRETS.filter((s) => buf.includes(Buffer.from(s, "utf8")) || buf.includes(Buffer.from(s, "latin1")));
};

try {
  if (!ctx.serviceWorkers().length) await ctx.waitForEvent("serviceworker", { timeout: 15000 });
  const page = await ctx.newPage();
  await page.goto(url);

  // 1. file picker
  const files = ["photo.jpg", "letter.docx", "document.pdf"];
  await page.setInputFiles("#f", files.map((f) => path.join(fixtures, f)));
  await page.waitForFunction((n) => window.got.length >= n, files.length, { timeout: 20000 });
  for (const g of await page.evaluate(() => window.got)) {
    const original = readFileSync(path.join(fixtures, g.name));
    const left = leaks(g.bytes);
    check(left.length === 0 && g.bytes.length !== original.length, `input: ${g.name} reached the page clean (${original.length} → ${g.bytes.length} bytes)${left.length ? " leaks " + left : ""}`);
  }
  const notice = await page.locator("sinrastro-notice").count();
  check(notice === 1, "a notice tells the person what was removed");

  // 2. drag and drop
  await page.evaluate(() => (window.got = []));
  const data = readFileSync(path.join(fixtures, "image.webp")).toString("base64");
  await page.evaluate(async (b64) => {
    const bytes = Uint8Array.from(atob(b64), (c) => c.charCodeAt(0));
    const dt = new DataTransfer();
    dt.items.add(new File([bytes], "image.webp", { type: "image/webp" }));
    document.getElementById("drop").dispatchEvent(new DragEvent("drop", { bubbles: true, cancelable: true, dataTransfer: dt }));
  }, data);
  await page.waitForFunction(() => window.got.length >= 1, null, { timeout: 20000 });
  const dropped = (await page.evaluate(() => window.got))[0];
  check(dropped && leaks(dropped.bytes).length === 0, `drop: image.webp reached the page clean`);

  // 3. unsupported files pass through untouched
  await page.evaluate(() => (window.got = []));
  await page.setInputFiles("#f", { name: "notes.txt", mimeType: "text/plain", buffer: Buffer.from("hola María") });
  await page.waitForFunction(() => window.got.length >= 1, null, { timeout: 20000 });
  const txt = (await page.evaluate(() => window.got))[0];
  check(Buffer.from(txt.bytes).toString() === "hola María", "unsupported files are passed through unchanged");
  const photo = path.join(fixtures, "photo.jpg");
  const photoSize = readFileSync(photo).length;
  const cleanFor = async (via) => {
    await page.waitForFunction((v) => window.got.some((g) => g.via === v), via, { timeout: 20000 }).catch(() => {});
    const all = (await page.evaluate(() => window.got)).filter((g) => g.via === via);
    return all.length > 0 && all.every((g) => leaks(g.bytes).length === 0 && g.bytes.length !== photoSize);
  };

  // 4. (a) a window capture listener registered by the page only ever sees the clean copy
  await page.evaluate(() => (window.got = []));
  await page.setInputFiles("#spied", photo);
  check(await cleanFor("window-capture"), "window capture listener of the page gets the clean file, never the original");

  // 5. (b) inputs inside closed and open shadow roots
  for (const mode of ["closed", "open"]) {
    const input = await page.evaluateHandle((m) => window[m + "Input"], mode);
    await input.asElement().setInputFiles(photo);
    check(await cleanFor(`${mode}-shadow`), `input inside a ${mode} shadow root gets the clean file`);
  }

  // 6. (c) input inside an srcdoc iframe (about:srcdoc)
  await page.frameLocator("#fr").locator("#inner").setInputFiles(photo);
  check(await cleanFor("srcdoc"), "input inside an srcdoc iframe gets the clean file");

  // 7. an input never added to the page
  const chooser = page.waitForEvent("filechooser");
  await page.click("#detached");
  await (await chooser).setFiles(photo);
  check(await cleanFor("detached"), "a detached file input (opened with click()) gets the clean file");

  // 8. pasting a file
  await page.evaluate((b64) => {
    const dt = new DataTransfer();
    dt.items.add(new File([Uint8Array.from(atob(b64), (c) => c.charCodeAt(0))], "photo.jpg", { type: "image/jpeg" }));
    document.getElementById("paste").dispatchEvent(new ClipboardEvent("paste", { bubbles: true, cancelable: true, composed: true, clipboardData: dt }));
  }, readFileSync(photo).toString("base64"));
  check(await cleanFor("paste"), "a pasted file reaches the page clean");
  const alert = page.locator("sinrastro-notice p[role=alert]", { hasText: "notes.txt" });
  await alert.waitFor({ timeout: 5000 }).catch(() => {});
  check((await alert.count()) === 1, "a warning (role=alert) says the unsupported file was uploaded without cleaning");
  await page.waitForTimeout(6500);
  check((await alert.count()) === 1, "the warning stays on screen until closed");
  await alert.locator("button").click();
  check((await alert.count()) === 0, "the warning closes with its button");
} finally {
  await ctx.close();
  server.close();
}
console.log(failures ? `\n${failures} check(s) failed` : "\nall extension checks passed");
process.exit(failures ? 1 : 0);
