import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
// @ts-expect-error type error without @types/node package
import process from "node:process";
const host = process.env.TAURI_DEV_HOST;

// https://vite.dev/config/
export default defineConfig(() => ({
  plugins: [react()],

  // Windows gives every frame Tauri's bridge and locks it, so the chat framed in
  // CiraCode could not put its own in place. Tauri's API reads these names instead,
  // and src/remote-bridge.ts fills them.
  define: {
    "window.__TAURI_INTERNALS__": "window.__CIRACLI_IPC__",
    "window.__TAURI_EVENT_PLUGIN_INTERNALS__": "window.__CIRACLI_IPC_EVENTS__",
  },

  build: {
    rolldownOptions: {
      output: {
        codeSplitting: {
          groups: [
            { name: "xterm", test: /node_modules[\\/]@xterm/ },
            { name: "motion", test: /node_modules[\\/](motion|framer-motion)/ },
            { name: "markdown", test: /node_modules[\\/](react-markdown|remark|rehype|unified|mdast|hast|micromark)/ },
            { name: "react-vendor", test: /node_modules[\\/](react|react-dom|scheduler)/ },
          ],
        },
      },
    },
  },

  // Vite options tailored for Tauri development and only applied in `tauri dev` or `tauri build`
  //
  // 1. prevent Vite from obscuring rust errors
  clearScreen: false,
  // 2. tauri expects a fixed port, fail if that port is not available
  server: {
    port: 1420,
    strictPort: true,
    host: host || false,
    hmr: host
      ? {
          protocol: "ws",
          host,
          port: 1421,
        }
      : undefined,
    watch: {
      // 3. tell Vite to ignore watching `src-tauri`
      ignored: ["**/src-tauri/**"],
    },
  },
}));
