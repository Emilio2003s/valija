import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

// Everything is served from the app itself: no CDN, no network at runtime.
export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: { port: 5174, strictPort: true },
  optimizeDeps: { exclude: ["onnxruntime-web"] },
  build: { target: "es2022", sourcemap: false, chunkSizeWarningLimit: 2000 },
});
