# Lattice Documentation Site — Cook Brief

- **Start time:** 2026-12-12T13:28+05:30
- **Mode:** Focused capped build (confirmed defaults + `/prototype` landing variant harness)
- **Target:** Detailed, publication-grade documentation site for **Lattice (`lt`)** deployed via GitHub Pages.
- **Location:** `website/` + `.github/workflows/docs.yml` (deploying to `https://manojkumar132006.github.io/lattice/`).
- **Publishing rule:** Do not push to GitHub unless explicitly requested.

## Design System (`linear` recipe)

- **Ground:** `#08090A` (warm near-black) / Light mode ground `#FAFAFA`
- **Surfaces:** `#16171C` / `#1E1F25` / `#26272E` (dark)
- **Hairline border:** `rgba(255,255,255,0.06)` (dark) / `rgba(0,0,0,0.08)` (light)
- **Text:** `#F7F8F8` primary / `#9CA3AF` secondary / `#6B7280` muted
- **Accent:** `#5E6AD2` (< 5% of pixels; inline code bg `#1E1F25`, text `#A78BFA`)
- **Typography:** `Inter Tight` (display, 600, `-0.02em`) · `Inter` (body, 14–15px) · `JetBrains Mono` (code)
- **Radius:** `6px` small / `12px` cards / `16px` panels (never > 16)
- **Motion:** `150ms ease-out` hover; `350–450ms cubic-bezier(0.22, 1, 0.36, 1)` layout moves; respects `prefers-reduced-motion`

## Content Scope (single source of truth from repo)

1. Landing page (hero, interactive skeleton-vs-raw token savings demo, architecture map, install)
2. Guides (Installation, Quickstart, Agent Workspaces & Promotion Gates, MCP Server, Supported Languages)
3. CLI Reference (all `lt` and `lt ws` subcommands from `crates/lt-cli/src/main.rs`)
4. Benchmarks (interactive `recharts` breakdowns from `docs/benchmarks/README.md`)
5. Architecture & Spec (`docs/specs/0001-lattice-v1.md`)
6. ADRs (`0001`–`0014` from `docs/adr/`)
7. Research (6 papers from `docs/research/`)
8. Glossary (`GLOSSARY.md`)
9. Global `⌘K` search (`cmdk`)
10. Isolated `/prototype` harness (`#/prototypes/landing`) with 3 divergent landing hero directions behind the verbatim `PICKER.md` floating pill: **Quiet**, **Editorial**, **Terminal**

## Quality Bar

- Clean production build (`npm run build` exits 0 with zero TS errors)
- Zero broken internal links, zero missing assets, zero fabricated metrics
- Verified GitHub Pages workflow (`.github/workflows/docs.yml`)
- Responsive layout across 1440px desktop and 390px mobile
- Visual craft target: >= 8.5/10
