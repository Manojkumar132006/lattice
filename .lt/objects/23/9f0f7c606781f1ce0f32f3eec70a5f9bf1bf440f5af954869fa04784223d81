# Ephemeral Devcontainer Sandboxes with Copy-on-Write Snapshots

We decided to execute agent code checks and test suites inside sub-second ephemeral container sandboxes backed by Copy-on-Write (CoW) filesystem snapshots (OverlayFS/Btrfs).

## Context

Decoupled CI pipelines (e.g., GitHub Actions) take 30–120 seconds to provision runners, install dependencies, and run tests. This asynchronous delay is unacceptable for autonomous agent reasoning loops where speculative code edits must be verified interactively.

## Considered Options

- **Remote CI Webhooks (Actions/GitLab CI)**: High cold-start latency, polling required, non-interactive for inner-loop agent turns.
- **Hermetic Nix/Bazel Environments**: Extreme precision, but steep adoption barrier and complex build declarations for existing codebases.
- **Ephemeral Devcontainers with CoW Snapshots**: Selected. Leverages standard `.devcontainer` and Dockerfiles with sub-second snapshotting via the Docker/Podman API (`bollard`).

## Consequences

Enables agents to test speculative edits in <500ms before finalizing a commit. Requires the host environment to run a Docker or Podman daemon.
