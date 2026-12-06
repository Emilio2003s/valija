import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

// Everything is bundled: no CDN, no network from the window.
export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: { port: 5175, strictPort: true },
  optimizeDeps: { exclude: ["onnxruntime-web"] },
  build: { target: "es2022", sourcemap: false, chunkSizeWarningLimit: 2000 },
});
