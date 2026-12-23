# Radiocove website

Source of [radiocove.xacnio.dev](https://radiocove.xacnio.dev). Vite, React and Tailwind, deployed to GitHub Pages by `.github/workflows/deploy-docs.yml`.

```bash
npm install
npm run dev
npm run build
```

- `scripts/fetch-releases.mjs` writes the latest desktop and Android releases to `src/data/releases.json`.
- `scripts/build-legal.mjs` renders the repo's `PRIVACY.md` and `LICENSE` to `src/data/legal.json`, served at `/privacy/` and `/license/`.
- `scripts/build-site.mjs` builds the site, prerenders every page for search engines and minifies the HTML.

Pages: `/` (English), `/tr/`, `/de/`, `/privacy/`, `/license/`. Texts live in `src/locales`.
