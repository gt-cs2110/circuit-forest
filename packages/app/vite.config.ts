import { fileURLToPath } from "node:url";
import { svelte } from "@sveltejs/vite-plugin-svelte";
import tailwindcss from "@tailwindcss/vite";
import { defineConfig } from "vite";

export default defineConfig({
    plugins: [svelte(), tailwindcss()],
    clearScreen: false,
    server: {
        port: 1420,
        strictPort: true,
        watch: { ignored: ["**/src-tauri/**"] },
        // WASM package is linked from outside of this one.
        fs: { allow: [".", "../wasm/pkg", "../../node_modules"] },
    },
    optimizeDeps: { exclude: ["circuitsim-wasm"] },
    resolve: {
        alias: { "@": fileURLToPath(new URL("./src", import.meta.url)) },
    },
});
