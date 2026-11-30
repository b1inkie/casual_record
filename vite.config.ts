import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: {
    host: "127.0.0.1",
    // CASUAL_RECORD_PORT is injected by .dev-services/start.mjs from the Portkeeper allocation; 1420 only when run by hand.
    port: Number(process.env.CASUAL_RECORD_PORT ?? 1420),
    strictPort: true,
  },
  envPrefix: ["VITE_", "TAURI_ENV_*"],
  build: {
    target: "es2022",
    sourcemap: false,
    minify: "esbuild",
  },
});
