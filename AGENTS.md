# Repository guidance

- Preserve compatibility across session replay, headless NDJSON, the TUI, and the browser when changing a shared event. Update affected consumers and tests together. Treat the persisted session log as authoritative; optimize projections rather than rewriting history.
- Keep Agent workflows at parity in the TUI and browser. Share behavior through the host and protocol. Give destructive actions explicit confirmation in both. Hub is browser-only by design. Update the owning user docs when behavior changes.
- Ask before changing compatibility, trust boundaries, or intentional differences between interfaces. Project inputs must only narrow authority; they cannot declare their own trust. Keep Agent, Hub, and Studio profiles strictly isolated. Hub owns background autonomous operations (schedules, webhooks, connectors, inbox); Studio owns interactive creative and AI production (see [Studio](docs/studio.md)). Never cross-import between `meerai-hub` and `meerai-studio*`, and do not mix Studio features into Hub or Hub features into Studio; put shared plumbing in neutral lower crates. External processes keep their own policy; do not describe their integration as a sandbox. See [threat model](docs/threat-model.md) for residual risks.
- Prefer the existing interceptor seam for turn-loop extensions. Preserve provider cache behavior when changing compaction or tool-result handling.
- Treat recoverable failures in library code as errors, not crashes. Prefer narrow types for invariants, and preserve serialized names unless the change is intentional. Treat large files as a review prompt, not a reason to split coherent code.
- If asked to commit, keep the change in one commit with a one-line message. Do not merge or rewrite existing history without approval.

### Code style

- Default to **no comments** (including doc comments). Only add a comment when it is truly crucial:
  changing that code without knowing the invariant would break the application.
- Always run `make fmt` (and verify with `make fmt-check`) before finishing any Rust change.
- Always run `make clippy` (and verify 0 warnings) before finishing any Rust change.
- Always run `flutter analyze` in `meerai-desktop/` (and verify 0 issues) before finishing any
  Flutter/Dart change.
- Think before adding tests: first decide whether a new test is genuinely needed or if existing
  coverage already verifies the behavior. Keep tests minimal and high-signal: add tests only for
  security or trust boundaries, protocol contracts, or critical end-to-end regressions (at most
  one focused test per feature or fix). Do not write repetitive unit or widget test permutations.
- Treat every struct you touch as a design review. Choose the narrowest correct type for each field:
  an enum over a `bool` or a stringly-typed flag, a newtype over a bare primitive when the value has
  invariants, and `Option<T>` only when absence is a real state. Group related fields, order them by
  identity, then state, then metadata, and refactor the struct instead of appending fields to its
  end. Keep serde names and order stable unless the change is intentional.
- Keep provider-specific settings, wire payloads, protocol DTOs, and UI in a standalone provider
  module (for example, `mod openrouter`) with its own structs. Never add provider-specific fields
  to shared provider structs (`SavedProviderSettings`, `RuntimeProviderState`, `HostProviderItem`,
  `ProviderItemDto`, `ProviderSummary`, or shared panels); attach them through the generic
  `ProviderExtension` seam instead.

### Communication

- Respond to the user in ASD-STE100 Simplified Technical English: short sentences, one idea per
  sentence, active voice, no idioms.
- Use BLUF (Bottom Line Up Front): state the result or decision first, then the support.
- Use SBAR (Situation, Background, Assessment, Recommendation) for handovers and status updates.
- These rules do not apply to code, generated files, commit/PR messages, or when the user asks
  otherwise.
