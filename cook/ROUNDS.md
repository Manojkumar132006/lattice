# Cook Rounds Ledger

## Decisions

- **2026-12-12:** User replied `/prototype defaults`. Built Vite + React + TypeScript documentation site in `website/`, GitHub Pages deployment workflow in `.github/workflows/docs.yml`, curated UI libraries (`cmdk`, `sonner`, `motion`, `recharts`, `next-themes`, `clsx`, `cva`, `shiki`, `@number-flow/react`), `linear` design system, and an isolated `#/prototypes/landing` route hosting 3 divergent hero/landing variants behind the verbatim `PICKER.md` floating dark pill.
- **2026-12-12:** Content ingestion runs at build time via `website/scripts/generate-content.mjs`, pulling directly from `README.md`, `GLOSSARY.md`, `docs/specs/0001-lattice-v1.md`, `docs/benchmarks/README.md`, `docs/adr/*.md`, and `docs/research/*.md`.
- **2026-12-12:** Added `website/.gitignore` for `node_modules/`, `dist/`, and `src/generated/`.

## Round 1 — Initial Build & Verification

- **Status:** Complete
- **Measured checks:**
  - `node website/scripts/generate-content.mjs` → `14 ADRs, 6 research docs, 20 glossary terms, 8 benchmark groups`
  - `./website/node_modules/.bin/tsc --noEmit -p website/tsconfig.json` → exit 0 (zero TypeScript errors)
  - `./website/node_modules/.bin/vite build website` → exit 0, built in `2.40s`
  - `website/dist/` verified: `index.html`, `404.html`, `lattice-mark.svg`, `assets/`
- **Not measured:** Visual screenshot scoring in headless Chrome (dev server/browser acceptance not yet run).
- **Next step:** User flips through `#/prototypes/landing` (`1` / `2` / `3`, `←` / `→`, `R`) and promotes a winning hero direction, or requests any content/theme tweaks before enabling GitHub Pages.
