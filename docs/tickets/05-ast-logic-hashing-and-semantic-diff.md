# 05: Ephemeral CoW Verification Sandbox & Promotion Gate (`lt-sandbox`)

**What to build:** A new `lt-sandbox` crate that materializes an `AgentWorkspace` into an isolated Copy-on-Write filesystem snapshot (APFS `clonefile` / Linux `reflink` / OverlayFS, with OCI/Devcontainer adapter), executes build and test commands, and attaches a cryptographic `PromotionGate` attestation before changes can promote to a shared branch.

**Blocked by:** 02: Multi-Agent Workspaces & Operation Log

**Status:** ready-for-agent

## Acceptance Criteria
- [ ] `lt-sandbox` crate added to Cargo workspace with a `SandboxBackend` trait.
- [ ] Local CoW snapshot backend isolates speculative edits and tears down cleanly on completion.
- [ ] `lt verify <workspace>` runs configured test/build checks and records a signed `PromotionGate` result in the operation log.
- [ ] Unverified workspaces are blocked from promoting to protected branches.
