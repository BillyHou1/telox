# Telox Repository Map (`AGENTS.md`)

**Telox** is an open-source, multi-model, intent-driven, self-evolving Agent Harness forked from `openai/codex` (`codex-rs` + `app-server` JSON-RPC 2.0).

## 1. Load-Bearing Documentation (Progressive Disclosure)
Keep root context minimal. Load detailed design documents on demand:
- **System Architecture & M0-M4 Roadmap**: `docs/telox/ARCHITECTURE.md`
- **Upstream `codex-rs` Audit & Gap Mapping**: `docs/telox/UPSTREAM_GAP_ANALYSIS.md`

## 2. Telox Core Crates (`codex-rs/`)
Do **not** scatter invasive business logic inside `codex-rs/core`. Implement features inside the five sibling crates and bridge via `codex-extension-api`, `codex-model-provider`, and `app-server-protocol`:
- `codex-rs/telox-providers`: Multi-wire LLM dialects (`Responses`, `AnthropicMessages`, `GeminiGenerateContent`, `OpenAiChatCompletions`), reasoning/cache preservation, model-native edit tool surfaces (`apply_patch` / `str_replace` / `edit_file`), and role-based heterogeneous model routing.
- `codex-rs/telox-intent`: Versioned `IntentContract` (hard invariants, deliverables, falsifiable assumptions) and side-effect-aware `GoalStack` (`push` local intervention, `pop` with `FrameReturnReceipt` + parent invalidation check).
- `codex-rs/telox-context`: `StateProjector` (deterministic state projection replacing lossy LLM `/compact` summaries), `FailedAttemptBlacklist`, and progressive MCP tool schema disclosure.
- `codex-rs/telox-policy`: Progressive human decision learning (`DecisionEpisode` -> scoped `PolicyRule` across `Repository` > `GlobalUser` > `Session` -> `HardGate` / `Renegotiate` / `ShadowConfirm` / `AutonomousWithAudit` with instant demotion on user override).
- `codex-rs/telox-verify`: Anti-reward-hacking `ProtectedPathGuard`, `TestAmendmentProposal` assertion integrity checks, `SubBudgetLease` for subagents, and monotonic `ProgressCircuitBreaker`.

## 3. Build, Lint & Test Rules (`codex-rs/`)
- Toolchain: Rust `1.99.1` (`edition = "2024"`).
- Strict Workspace Clippy Rules: `unwrap_used = "deny"`, `expect_used = "deny"`, `uninlined_format_args = "deny"`, `await_holding_lock = "deny"`. Never introduce `.unwrap()` or `.expect()` (even in tests; return `Result` or use `assert!`).
- Standard verification command from `codex-rs/`:
  `cargo test -p telox-providers -p telox-intent -p telox-context -p telox-policy -p telox-verify`
