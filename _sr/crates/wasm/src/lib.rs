//! WebAssembly bindings used by the desktop app, the web app and the browser extension.
use wasm_bindgen::prelude::*;

fn err_json(e: &sinrastro_core::Error) -> String {
    serde_json::to_string(e).unwrap_or_else(|_| "{\"code\":\"malformed\"}".into())
}

/// Returns `{"ok":true,"report":{...}}` or `{"ok":false,"error":{...}}`.
#[wasm_bindgen]
pub fn inspect(bytes: &[u8]) -> String {
    match sinrastro_core::inspect(bytes) {
        Ok(r) => serde_json::json!({ "ok": true, "report": r }).to_string(),
        Err(e) => format!("{{\"ok\":false,\"error\":{}}}", err_json(&e)),
    }
}

/// Returns the cleaned file, or throws a JSON error string.
#[wasm_bindgen]
pub fn clean(bytes: &[u8]) -> Result<Vec<u8>, JsValue> {
    sinrastro_core::clean(bytes).map_err(|e| JsValue::from_str(&err_json(&e)))
}

/// Format detected from content (`jpeg`, `docx`...), or empty string.
#[wasm_bindgen]
pub fn detect(bytes: &[u8]) -> String {
    sinrastro_core::detect(bytes).map(|f| f.name().to_string()).unwrap_or_default()
}
