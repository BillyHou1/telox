# Upstream `codex-rs` Audit & Gap Analysis (Baseline: Dec 2026)

This document records the exact architectural findings from auditing upstream `openai/codex` (`codex-rs`) and maps each upstream limitation to its **Telox** countermeasure.

## 1. Verified Upstream Codebase Findings

1. **Single-Wire Lock-In (`codex-rs/model-provider-info/src/lib.rs`)**:
   - `WireApi` contains only `WireApi::Responses`. Setting `wire_api = "chat"` explicitly errors with `CHAT_WIRE_API_REMOVED_ERROR`.
   - Native Anthropic `/v1/messages`, Google Gemini `generateContent`, and generic OpenAI `/v1/chat/completions` endpoints cannot connect without losing native reasoning blocks, cache breakpoints, and tool-grammar compatibility.
   - **Telox Fix**: `telox-providers` introduces `WireDialect`, `CanonicalTurnEvent`, `ToolSurfaceKind`, and `RoleModelRouter`.

2. **Flat String Continuation in `ext/goal` (`codex-rs/ext/goal/src/{extension,runtime,steering}.rs`)**:
   - Upstream already includes a `codex-extension-api` crate (`ExtensionRegistryBuilder`, `ThreadLifecycleContributor`, `TurnLifecycleContributor`, `ModelRequestContributor`, `ToolPolicy`) and a `codex-goal-extension` (`ext/goal`).
   - However, `ext/goal` tracks only a flat `ThreadGoal { objective: String, tokens_used, token_budget }` and re-injects `templates/goals/continuation.md` on `on_thread_idle`.
   - When a human interrupts or steers mid-task (`turn/steer`), the flat history absorbs the local detour without call-stack isolation, causing post-compaction intent hijacking.
   - **Telox Fix**: `telox-intent` provides `IntentContract` (invariants, deliverables, falsifiable assumptions) and `GoalStack` (`push_intervention`, `pop_with_receipt`, `check_parent_invalidation`).

3. **Lossy Summarization & Schema Pollution**:
   - Multi-pass LLM text compaction degrades negative constraints and triggers premature closure bias, while eager MCP tool injection consumes 10k-55k tokens before turn 1.
   - **Telox Fix**: `telox-context` projects fresh turn state from structured artifacts + `FailedAttemptBlacklist` + progressive MCP tool discovery.

4. **Unseparated Test Write Permissions & Runaway Loops**:
   - Execution turns hold equal write access to production source and test suites (enabling reward hacking under continuation pressure) and lack edit-churn / error-signature circuit breakers.
   - **Telox Fix**: `telox-verify` enforces protected read-only verifier paths, `TestAmendmentProposal`, `SubBudgetLease`, and `ProgressCircuitBreaker`.

5. **Static Configuration vs. Learned Human Judgment**:
   - Upstream lacks structured preference learning from human `Intent Renegotiation` decisions and differential code edits.
   - **Telox Fix**: `telox-policy` implements scoped `PolicyRule`s (`Repo` > `User` > `Session`), `BlastRadius` ceilings, and the 4-stage progressive autonomy state machine with instant demotion on user override.

## 2. Strict Workspace Engineering Guardrails

Upstream `codex-rs/Cargo.toml` enforces Rust `edition = "2024"` (`rustc 1.99.1`) and strict workspace Clippy lints:
- `unwrap_used = "deny"`
- `expect_used = "deny"`
- `uninlined_format_args = "deny"`
- `await_holding_lock = "deny"`
- `redundant_clone = "deny"`

Every `telox-*` crate inherits `[lints] workspace = true` and must pass `cargo check` and `cargo test` with zero warnings or unwrap/expect panics.
