// Saving files: native folder picker in the desktop app, downloads in a browser.
export const isDesktop = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export interface OutFile { name: string; data: Uint8Array }

/** Returns where the files went, or null if the person cancelled. */
export async function saveFiles(files: OutFile[], title: string): Promise<string | null> {
  if (isDesktop) {
    const { open } = await import("@tauri-apps/plugin-dialog");
    const { writeFile, exists } = await import("@tauri-apps/plugin-fs");
    const { join } = await import("@tauri-apps/api/path");
    const dir = await open({ directory: true, multiple: false, title });
    if (!dir || Array.isArray(dir)) return null;
    for (const f of files) {
      let target = await join(dir, f.name);
      // Never overwrite: add a number if the name is taken.
      for (let n = 2; await exists(target); n++) target = await join(dir, numbered(f.name, n));
      await writeFile(target, f.data);
    }
    return dir;
  }
  for (const f of files) {
    const url = URL.createObjectURL(new Blob([f.data as BlobPart]));
    const a = document.createElement("a");
    a.href = url;
    a.download = f.name;
    a.rel = "noopener";
    document.body.appendChild(a);
    a.click();
    a.remove();
    setTimeout(() => URL.revokeObjectURL(url), 10_000);
    await new Promise((r) => setTimeout(r, 150));
  }
  return "downloads";
}

function numbered(name: string, n: number) {
  const i = name.lastIndexOf(".");
  return i > 0 ? `${name.slice(0, i)} (${n})${name.slice(i)}` : `${name} (${n})`;
}

/** "carta.docx" -> "carta-limpio.docx" */
export function cleanName(name: string, suffix: string) {
  const i = name.lastIndexOf(".");
  return i > 0 ? `${name.slice(0, i)}-${suffix}${name.slice(i)}` : `${name}-${suffix}`;
}
