import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";
import { siteUrlPlugin } from "./scripts/site-url-plugin.mjs";

const SITE_URL = (process.env.SITE_URL || "https://radiocove.xacnio.dev").replace(/\/$/, "");

export default defineConfig({
  base: "/",
  plugins: [react(), tailwindcss(), siteUrlPlugin(SITE_URL)],
  build: {
    outDir: "dist",
    rollupOptions: {
      input: {
        main: "index.html",
        tr: "tr/index.html",
        de: "de/index.html",
        privacy: "privacy/index.html",
        license: "license/index.html",
      },
    },
  },
});
