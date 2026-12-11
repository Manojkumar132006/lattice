# Lattice Agent Guide

This repository contains **Lattice**, an AI-native, Git-compatible Super VCS.

## Agent Workflow Rules

- **Snapshot Before Edits:** Before making code edits inside an **Agent Workspace**, call the `lt_workspace_snapshot` MCP tool (or run `lt ws snapshot <workspace-id>`) so your baseline state is recorded in the **Operation Log**.
- **Tests in Separate Files:** Keep implementation files focused; place unit and integration tests in `crates/<crate>/tests/`.

## Agent skills

### Issue tracker

Issues and specs are tracked via GitHub Issues (`https://github.com/Manojkumar132006/lattice.git`). See `docs/agents/issue-tracker.md`.

### Triage labels

Five canonical triage labels are mapped directly (`needs-triage`, `needs-info`, `ready-for-agent`, `ready-for-human`, `wontfix`). See `docs/agents/triage-labels.md`.

### Domain docs

Single-context layout (`GLOSSARY.md` and `docs/adr/` at repo root). See `docs/agents/domain.md`.
