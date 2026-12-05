// Thin typed wrapper around the Rust core compiled to WebAssembly.
import init, * as wasm from "./wasm/sinrastro_wasm.js";

export type Kind = "location" | "person" | "device" | "date" | "software" | "hidden" | "other";
export interface Finding { kind: Kind; field: string; value: string }
export interface Report { format: string; findings: Finding[]; gps: { lat: number; lon: number } | null }
export type ErrorCode = "unsupported" | "malformed" | "encrypted" | "refused";
export interface CoreError { code: ErrorCode; detail?: string }

let ready: Promise<unknown> | null = null;
export const loadCore = () => (ready ??= init());

export async function inspect(bytes: Uint8Array): Promise<{ report?: Report; error?: CoreError }> {
  await loadCore();
  try {
    const r = JSON.parse(wasm.inspect(bytes));
    return r.ok ? { report: r.report } : { error: r.error };
  } catch (e) {
    // A panic inside WebAssembly leaves the module unusable: reload it.
    ready = null;
    return { error: { code: "malformed", detail: String(e) } };
  }
}

export async function clean(bytes: Uint8Array): Promise<{ data?: Uint8Array; error?: CoreError }> {
  await loadCore();
  try {
    return { data: wasm.clean(bytes) };
  } catch (e) {
    if (typeof e === "string") {
      try {
        return { error: JSON.parse(e) };
      } catch {
        /* fall through */
      }
    }
    ready = null;
    return { error: { code: "malformed", detail: String(e) } };
  }
}
