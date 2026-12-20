# Telox Architecture & Engineering Blueprint

**Telox** (*Telos* + *Execution*) is a production-grade, open-source, model-agnostic, self-evolving **intent-driven Agent Harness** built on top of the `codex-rs` Rust runtime and `app-server` JSON-RPC 2.0 protocol.

---

## 1. Core Architectural Principles

1. **Seam-and-Sibling Fork Discipline**:
   - Upstream `codex-rs` already provides `codex-extension-api` (`ExtensionRegistryBuilder`, `ThreadLifecycleContributor`, `TurnLifecycleContributor`, `ModelRequestContributor`, `ToolContributor`, `ApprovalReviewContributor`) alongside `codex-model-provider` and `codex-api`.
   - All Telox intelligence lives in five dedicated sibling crates (`telox-providers`, `telox-intent`, `telox-context`, `telox-policy`, `telox-verify`), keeping modifications to upstream `core`, `model-provider-info`, `app-server`, and `tui` surgical and rebase-friendly.
2. **True Multi-Model Native Wire & Tool Surface Adaptation (`telox-providers`)**:
   - Upstream `codex-rs/model-provider-info` removed `wire_api = "chat"` and speaks only OpenAI's `/v1/responses`.
   - `telox-providers` introduces `WireDialect` (`OpenAiResponses`, `AnthropicMessages`, `GeminiGenerateContent`, `OpenAiChatCompletions`), preserving reasoning signatures (`thinking` + `signature`, `thoughtSignature`, encrypted reasoning items) and explicit prompt-cache breakpoints.
   - Maps each model family to its post-training native edit tool (`ApplyPatch` for OpenAI, `StrReplace` for Anthropic, structured `EditFile` for Gemini and open-weights models), compiling down to a single atomic Rust file-transaction engine (`WorkspaceTransaction`).
   - Supports **Role-Based Heterogeneous Routing** (`planner`, `executor`, `explorer`, `verifier`).
3. **Versioned Intent Contracts & Side-Effect-Aware Goal Stack (`telox-intent`)**:
   - Replaces upstream `ext/goal`'s flat `objective: String` prompt-nudge loop with a structured `IntentContract` (`hard_invariants`, `deliverables`, `assumptions`, `budget_envelope`).
   - Implements a true `GoalStack`: mid-run human `turn/steer` interventions push an isolated child frame; upon completion, popping folds noisy debug turns into a compact `FrameReturnReceipt` (touched files, symbol/interface diffs, newly discovered constraints) and runs a `ParentInvalidationCheck` before resuming the parent frame.
4. **Deterministic State Projection over Lossy LLM Summarization (`telox-context`)**:
   - Replaces multi-pass free-text `/compact` summarization with `StateProjector`: deterministically elides consumed ephemeral file reads/logs and synthesizes clean turn contexts from `IntentContract + ActiveStackPath + ApplicablePolicies + FailedAttemptBlacklist + RecentRawWindow`.
   - Adds progressive MCP tool schema disclosure to eliminate upfront 10k-55k token schema bloat.
5. **Progressive Human Decision Learning (`telox-policy`)**:
   - Captures high-signal `DecisionEpisode`s from explicit `Intent Renegotiation` choices and implicit human diff/steer corrections.
   - Enforces three-tier scoping: `Repo (.telox/policies.toml)` > `User (~/.telox/profile.sqlite)` > `Session`, combined with `BlastRadius` (`L0_Trivial`, `L1_Reversible`, `L2_HighImpact`, `L3_Irreversible`).
   - Graduates policies across a four-stage ladder:
     - `Stage 0 (HardGate)`: `L3_Irreversible` actions never auto-approve from habit.
     - `Stage 1 (Renegotiate)`: Cold-start structured option prompt.
     - `Stage 2 (ShadowConfirm)`: Predicts user preference with one-key confirmation.
     - `Stage 3 (AutonomousWithAudit)`: Silently applies high-confidence `L0/L1` policies with an audit receipt (`[Policy Applied #ID]`), instantly demoting confidence if the user reverts or steers against the decision.
6. **Privilege-Separated Verification & Monotonic Progress Circuit Breaker (`telox-verify`)**:
   - Protects test suites, linters, and `.telox/contract.json` as read-only against execution-agent reward hacking (`TestAmendmentProposal` required for legitimate test changes, reviewed by an independent `verifier` model or human).
   - Tracks `EditChurn`, repeated error stack signatures, and `TokensPerVerifiedDelta` to trip a circuit breaker on thrashing loops instead of burning user quotas indefinitely.
   - Enforces bounded `SubBudgetLease` quotas on all spawned subagents.

---

## 2. Crate Layout (`codex-rs/`)

| Crate | Path | Responsibility |
| :--- | :--- | :--- |
| `telox-providers` | `codex-rs/telox-providers` | Multi-wire LLM dialects, reasoning/cache fidelity, model-native tool surface translation, role-based model router |
| `telox-intent` | `codex-rs/telox-intent` | `IntentContract`, assumption falsification hooks, `GoalStack` (`push`/`pop`), `FrameReturnReceipt`, parent invalidation check |
| `telox-context` | `codex-rs/telox-context` | `StateProjector`, deterministic log/read elision, `FailedAttemptBlacklist`, progressive MCP tool disclosure |
| `telox-policy` | `codex-rs/telox-policy` | `DecisionEpisode` capture, 3-tier scoped policy store, `AutonomyStage` escalation & instant override demotion |
| `telox-verify` | `codex-rs/telox-verify` | Protected read-only test/contract paths, `TestAmendmentProposal`, `SubBudgetLease`, monotonic progress circuit breaker |

---

## 3. Milestone Roadmap (M0 -> M4)

- **M0 (Foundation & Upstream Hardening)**: Workspace scaffolding, five sibling crates compiling cleanly under strict workspace Clippy lints (`unwrap_used = "deny"`, `expect_used = "deny"`), upstream `TRACE` log & Windows patch transport safeguards.
- **M1 (Multi-Model Wire & Tool Surface Integration)**: Wire `telox-providers` into `model-provider-info` / `codex-api` and tool dispatch (`Responses`, `AnthropicMessages`, `GeminiGenerateContent`, `OpenAiChatCompletions`).
- **M2 (Intent Stack & State Projection)**: Register `TeloxIntentExtension` via `codex-extension-api`, replacing flat `ext/goal` continuation with `GoalStack` (`stack/*`, `intent/*` JSON-RPC) and `StateProjector`.
- **M3 (Verification Guardrails & Circuit Breaker)**: Enforce sandbox `protected_paths`, cross-model adversarial `verifier` checks, `SubBudgetLease`, and thrashing circuit breakers (`budget/*` JSON-RPC).
- **M4 (Self-Growing Decision Policy Engine)**: Persist `.telox/policies.toml` & `~/.telox/profile.sqlite`, wire `Renegotiate -> ShadowConfirm -> Autonomous` lifecycle (`policy/*` JSON-RPC + TUI widgets).
