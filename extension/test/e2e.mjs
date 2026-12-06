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
<script>
  window.got = [];
  const keep = async (files, via) => { for (const f of files) window.got.push({ via, name: f.name, bytes: Array.from(new Uint8Array(await f.arrayBuffer())) }); };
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
