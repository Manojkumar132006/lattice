#!/usr/bin/env bash
set -euo pipefail

# Check if gh is authenticated
if ! /opt/homebrew/bin/gh auth status >/dev/null 2>&1; then
    echo "❌ Please log in to GitHub first by running:"
    echo "   gh auth login"
    exit 1
fi

echo "🚀 Publishing tickets to GitHub Issues (https://github.com/Manojkumar132006/lattice)..."

TICKET1=$(/opt/homebrew/bin/gh issue create \
  --title "01: Content-Addressed Mini Object Store (lt-cas)" \
  --label "ready-for-agent" \
  --body-file ".scratch/lattice-v1/issues/01-mini-content-addressed-object-store.md")
echo "Created $TICKET1"

TICKET2=$(/opt/homebrew/bin/gh issue create \
  --title "02: Tree-sitter Rust Symbol Extraction (lt-ast)" \
  --label "ready-for-agent" \
  --body-file ".scratch/lattice-v1/issues/02-treesitter-rust-symbol-extraction.md")
echo "Created $TICKET2"

TICKET3=$(/opt/homebrew/bin/gh issue create \
  --title "03: High-Density Symbol Skeleton Generation & CLI (lt skeleton)" \
  --label "ready-for-agent" \
  --body-file ".scratch/lattice-v1/issues/03-symbol-skeleton-generation-and-cli.md")
echo "Created $TICKET3"

TICKET4=$(/opt/homebrew/bin/gh issue create \
  --title "04: Local Model Context Protocol Server (lt mcp)" \
  --label "ready-for-agent" \
  --body-file ".scratch/lattice-v1/issues/04-local-mcp-server-for-skeletons.md")
echo "Created $TICKET4"

TICKET5=$(/opt/homebrew/bin/gh issue create \
  --title "05: AST Logic Hashing & Semantic Diff (lt diff)" \
  --label "ready-for-agent" \
  --body-file ".scratch/lattice-v1/issues/05-ast-logic-hashing-and-semantic-diff.md")
echo "Created $TICKET5"

TICKET6=$(/opt/homebrew/bin/gh issue create \
  --title "06: Reproducible Token Reduction Benchmark Suite" \
  --label "ready-for-agent" \
  --body-file ".scratch/lattice-v1/issues/06-token-reduction-benchmark-suite.md")
echo "Created $TICKET6"

echo "✅ All 6 tickets published successfully to GitHub Issues!"
