import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

// The Tauri window loads this dev server (tauri.conf.json devUrl).
export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: { port: 5190, strictPort: true },
});
