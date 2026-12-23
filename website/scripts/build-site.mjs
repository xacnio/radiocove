import { build } from "vite";
import { readFileSync, writeFileSync, rmSync } from "node:fs";
import { fileURLToPath, pathToFileURL } from "node:url";
import path from "node:path";
import { minify } from "html-minifier-terser";

const ROOT = path.dirname(path.dirname(fileURLToPath(import.meta.url)));
const SITE_URL = "https://radiocove.xacnio.dev";
const OUT_DIR = path.join(ROOT, "dist");
const SSR_DIR = path.join(ROOT, ".ssr");
const PAGES = {
  en: "index.html",
  tr: "tr/index.html",
  de: "de/index.html",
  privacy: "privacy/index.html",
  license: "license/index.html",
};

process.env.SITE_URL = SITE_URL;

await build({ root: ROOT, logLevel: "warn" });
await build({
  root: ROOT,
  logLevel: "warn",
  build: { ssr: "src/entry-server.jsx", outDir: SSR_DIR, emptyOutDir: true },
});

const { render } = await import(pathToFileURL(path.join(SSR_DIR, "entry-server.js")).href);

for (const [page, file] of Object.entries(PAGES)) {
  const filePath = path.join(OUT_DIR, file);
  const shell = await minify(readFileSync(filePath, "utf-8"), {
    collapseWhitespace: true,
    removeComments: true,
    removeRedundantAttributes: true,
    minifyCSS: true,
    minifyJS: true,
  });
  writeFileSync(filePath, shell.replace('<div id="root"></div>', `<div id="root">${render(page)}</div>`));
}

for (const file of ["sitemap.xml", "robots.txt"]) {
  const filePath = path.join(OUT_DIR, file);
  writeFileSync(filePath, readFileSync(filePath, "utf-8").replaceAll("__SITE_URL__", SITE_URL));
}

rmSync(SSR_DIR, { recursive: true, force: true });
console.log(`Built ${Object.keys(PAGES).length} pages for ${SITE_URL}`);
