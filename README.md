# Telox

**An open-source, multi-model, self-evolving, intent-driven Agent Harness built in Rust.**

[![License: Apache-2.0](https://img.shields.io/badge/License-Apache_2.0-blue.svg)](./LICENSE)
[![Rust: 1.99.1 / Edition 2024](https://img.shields.io/badge/Rust-1.99.1_(2024)-orange.svg)](./codex-rs/rust-toolchain.toml)

> *Derived from Greek **Telos** (ultimate intent/purpose) + **Execution** — moving coding agents from fragile turn-by-turn chat loops to durable, intent-driven engineering.*

---

## Why Telox?

Most current coding agent harnesses remain bound to a **turn-driven chat-tape paradigm**, creating four structural failure modes on long-horizon engineering tasks:

1. **Human-as-Scheduler Fatigue**: Agents stop prematurely after sub-milestones (or due to post-compaction confirmation bias) and wait for a human to type *"continue"*.
2. **Compaction Drift**: Multi-pass free-text LLM chat summarization erodes negative constraints, architectural boundaries, and original acceptance criteria.
3. **Global Hijacking by Local Interventions**: When a human steers mid-run to fix a local defect, flat message histories elevate the local detour into the new primary objective.
4. **Budget Blindness & Reward Hacking**: Unbounded continuation loops burn token quotas on minor modules or modify/skip tests to fake green builds.

Furthermore, upstream `codex-rs` locked its wire layer exclusively to OpenAI's `/v1/responses` endpoint (`wire_api = "chat"` was removed). **Telox** evolves the `codex-rs` runtime and JSON-RPC 2.0 `app-server` into a **model-agnostic, stateful intent-stack harness** that learns from human operational decisions over time.

---

## Core Architecture (`codex-rs/telox-*`)

Telox follows a **Seam-and-Sibling** architecture on top of `codex-rs`, isolating new intelligence in five dedicated Rust workspace crates while maintaining compatibility with `codex-extension-api` and `app-server`:

| Crate | Purpose |
| :--- | :--- |
| **[`telox-providers`](./codex-rs/telox-providers)** | **Multi-Model Native Dialects & Tool Grammars**: Direct support for `OpenAiResponses`, `AnthropicMessages` (preserving `thinking` + `signature` and cache breakpoints), `GeminiGenerateContent` (preserving `thoughtSignature`), and `OpenAiChatCompletions` (DeepSeek, Qwen, OpenRouter, Ollama, vLLM). Pairs each model family with its native edit surface (`apply_patch`, `str_replace`, or structured `edit_file`) and supports role-based heterogeneous routing (`Planner`, `Executor`, `Explorer`, `Verifier`). |
| **[`telox-intent`](./codex-rs/telox-intent)** | **Versioned Intent Contracts & Stateful Goal Stack**: Separates `hard_invariants`, `deliverables`, and `falsifiable_assumptions` (triggering `Intent Renegotiation` when evidence falsifies a premise). Implements a side-effect-aware `GoalStack` (`push` isolated human steering -> `pop` compact `FrameReturnReceipt` -> check parent dependency invalidation). |
| **[`telox-context`](./codex-rs/telox-context)** | **Deterministic State Projection**: Replaces lossy multi-pass LLM chat summaries with clean per-step projections (`IntentContract + ActiveStackPath + LearnedPolicies + FailedAttemptBlacklist + RecentRawTurns`) plus progressive MCP tool schema disclosure. |
| **[`telox-policy`](./codex-rs/telox-policy)** | **Self-Growing Decision Policy Engine**: Learns recurring architectural and operational choices across `Session > Repository (.telox/policies.toml) > GlobalUser`, graduating rules along a 4-stage trust ladder (`HardGate` for irreversible L3 actions, `Renegotiate` -> `ShadowConfirm` -> `AutonomousWithAudit`) with instant demotion upon user revert/override. |
| **[`telox-verify`](./codex-rs/telox-verify)** | **Privilege-Separated Verification & Progress Circuit Breaker**: Guards protected test/contract paths against reward hacking, detects silent assertion shrinkage or injected skip decorators, enforces `SubBudgetLease` caps on subagents, and trips circuit breakers on repeated error signatures or file edit churn. |

---

## Documentation

- **[System Architecture & M0–M4 Roadmap](./docs/telox/ARCHITECTURE.md)**
- **[Upstream `codex-rs` Audit & Gap Analysis](./docs/telox/UPSTREAM_GAP_ANALYSIS.md)**
- **[Repository Map for Coding Agents (`AGENTS.md`)](./AGENTS.md)**

---

## Quick Verification

Requires Rust `1.99.1` (`edition = "2024"`, managed automatically via [`codex-rs/rust-toolchain.toml`](./codex-rs/rust-toolchain.toml)):

```bash
cd codex-rs
cargo test -p telox-providers -p telox-intent -p telox-context -p telox-policy -p telox-verify
cargo clippy -p telox-providers -p telox-intent -p telox-context -p telox-policy -p telox-verify --all-targets -- -D warnings
```

---

## License & Attribution

Licensed under the [Apache License, Version 2.0](./LICENSE).  
Telox builds upon the open-source `codex-rs` runtime from [openai/codex](https://github.com/openai/codex) (see [`NOTICE`](./NOTICE)). Telox is an independent open-source engineering project and is not affiliated with or endorsed by OpenAI.
