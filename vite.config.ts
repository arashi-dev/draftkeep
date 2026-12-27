import path from "node:path";
import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";

export default defineConfig({
  plugins: [react(), tailwindcss()],
  resolve: {
    alias: {
      "@": path.resolve(import.meta.dirname, "./src"),
    },
  },
  server: {
    port: 5173,
    strictPort: true,
  },
  clearScreen: false,
  build: {
    outDir: "dist",
    emptyOutDir: true,
    assetsInlineLimit: 0,
    rollupOptions: {
      input: {
        overlay: path.resolve(import.meta.dirname, "overlay.html"),
        settings: path.resolve(import.meta.dirname, "settings.html"),
        mobile: path.resolve(import.meta.dirname, "mobile.html"),
      },
    },
  },
});
