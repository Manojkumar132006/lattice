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
- **2026-12-12:** User selected **Editorial** hero. Promoted Editorial into `website/src/components/LandingPage.tsx`, added responsive mobile stacking (`editorial-hero` / `editorial-metric`), kept the interactive Raw ↔ Skeleton demo and Architecture Crate Grid below the fold, and deleted the prototype harness (`LandingVariants.tsx`, `ProtoPicker.tsx`, `#/prototypes/landing`, picker CSS).
- **Next step:** Enable GitHub Pages (Source: GitHub Actions) when pushing to `main`, or request any further polish.

## Round 2 — Bundle Optimization & Reading UX

- **Status:** Complete
- **Changes:**
  - Replaced full `shiki` bundle with fine-grained `shiki/core` + JavaScript RegExp engine (`website/src/lib/highlighter.ts`) loading only 13 relevant languages (`bash`, `rust`, `json`, `typescript`, `javascript`, `python`, `go`, `yaml`, `toml`, `markdown`, `scheme`, `diff`, `sql`) and 2 themes (`github-dark-default`, `github-light-default`).
  - Added breadcrumb trail, sequential Previous / Next page pagination across all guides/reference/ADRs/research, and IntersectionObserver scroll-spy highlighting on the right TOC (`website/src/App.tsx`, `website/src/index.css`).
  - Added visual Raw ↔ Skeleton token reduction meter bar and an Explore the Documentation grid to `website/src/components/LandingPage.tsx`.
- **Measured checks:**
  - `npm run build` → exit 0, built in `1.88s` (down from `2.10s`)
  - `dist/assets/` chunk count: **307 → 6 files** (**-98.0%**)
  - Total `dist/` size: **2.3 MB** (`shiki` chunk: `90.29 kB`, gzip `28.63 kB`)
  - Zero TypeScript errors (`tsc --noEmit` exit 0)
- **Not measured:** Live browser visual screenshot pass (no browser acceptance requested).

## Round 3 — Editorial Hero Alignment Fix (User Feedback)

- **User feedback:** "hero is a bit weird, it's not aligned properly"
- **Root causes fixed:**
  - Changed `.editorial-hero` from `align-items: end` to `align-items: stretch` with both columns using `justify-content: center`, so the `-78.2%` metric block sits optically centered and the hairline divider spans the full hero height.
  - Separated the long `brew install Manojkumar132006/tap/lattice` chip onto its own clean line (`.install-chip`) below the two primary CTAs (`Read the Quickstart`, `Explore Benchmarks`) so buttons never wrap unevenly.
  - Relaxed `h1` `line-height` from `0.98` to `1.04` and enabled `tabular-nums` on `-78.2%`.
- **Verification:** `npm run build` exit 0.
