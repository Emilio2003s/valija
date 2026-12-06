// Captures the README screenshots and the demo video from the running dev server
// (cd app && npm run dev). Usage: node capture-docs.mjs [http://localhost:5174]
import { chromium } from "playwright";
import { mkdirSync, renameSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const url = process.argv[2] ?? "http://localhost:5174/";
const docs = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../docs");
const T = {
  es: { samples: "Probar con archivos de ejemplo", cover: "Tapar caras y zonas", found: /Encontramos \d+ caras/, apply: "Tapar y volver", clean: /^Limpiar \d+ archivos/, done: /Guardar \d+ copias/ },
  en: { samples: "Try with sample files", cover: /Cover faces/, found: /Found \d+ faces/, apply: "Cover and go back", clean: /^Clean \d+ files/, done: /Save \d+ clean copies/ },
};
const browser = await chromium.launch();
const viewport = { width: 1100, height: 820 };
const pause = (page, ms) => page.waitForTimeout(ms);

async function run(lang, { shots, video }) {
  const t = T[lang];
  const ctx = await browser.newContext({
    viewport, locale: lang === "es" ? "es-EC" : "en-US", deviceScaleFactor: video ? 1 : 2,
    ...(video ? { recordVideo: { dir: path.join(docs, "demo"), size: viewport } } : {}),
  });
  const page = await ctx.newPage();
  const shot = async (name) => shots && page.screenshot({ path: path.join(docs, "screenshots", `${lang}-${name}.png`) });
  await page.goto(url);
  await page.evaluate(() => localStorage.clear());
  await page.reload();
  await pause(page, video ? 1500 : 300);
  await shot("1-empty");
  await page.getByRole("button", { name: t.samples }).click();
  await page.getByRole("button", { name: t.clean }).waitFor();
  await pause(page, video ? 2500 : 500);
  await shot("2-findings");
  if (video) { await page.mouse.wheel(0, 500); await pause(page, 1800); }
  await page.getByRole("button", { name: t.cover }).first().click();
  await page.getByText(t.found).waitFor({ timeout: 30000 });
  await pause(page, video ? 2200 : 400);
  await shot("3-faces");
  await page.getByRole("button", { name: t.apply }).click();
  await pause(page, video ? 800 : 300);
  await page.getByRole("button", { name: t.clean }).click();
  await page.getByRole("button", { name: t.done }).waitFor();
  await page.evaluate(() => window.scrollTo(0, 0));
  await pause(page, video ? 3500 : 900);
  await shot("4-clean");
  const v = page.video();
  await ctx.close();
  if (v) renameSync(await v.path(), path.join(docs, "demo", "demo.webm"));
}

mkdirSync(path.join(docs, "screenshots"), { recursive: true });
await run("es", { shots: true });
await run("en", { shots: true });
await run("es", { video: true });
await browser.close();
console.log("docs captured");
