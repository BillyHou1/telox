//! Multi-model native wire dialects, model-aware edit tool surface mapping,
//! reasoning/cache preservation metadata, and role-based heterogeneous routing.

use serde::Deserialize;
use serde::Serialize;
use std::collections::BTreeMap;
use thiserror::Error;

/// Native wire protocol spoken by an upstream LLM endpoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WireDialect {
    /// OpenAI `/v1/responses` API (stateful/encrypted reasoning items).
    OpenAiResponses,
    /// OpenAI-compatible `/v1/chat/completions` (DeepSeek, Qwen, OpenRouter, Ollama, vLLM).
    OpenAiChatCompletions,
    /// Anthropic `/v1/messages` API (`thinking` + `signature`, explicit `cache_control`).
    AnthropicMessages,
    /// Google Gemini / Vertex `generateContent` (`thoughtSignature` across tool turns).
    GeminiGenerateContent,
}

impl WireDialect {
    /// Infers the most likely native wire dialect from a provider base URL or model ID.
    pub fn infer(base_url: Option<&str>, model_id: &str) -> Self {
        let lower_model = model_id.to_ascii_lowercase();
        if let Some(url) = base_url {
            let lower_url = url.to_ascii_lowercase();
            if lower_url.contains("anthropic.com") {
                return Self::AnthropicMessages;
            }
            if lower_url.contains("generativelanguage.googleapis.com")
                || lower_url.contains("aiplatform.googleapis.com")
            {
                return Self::GeminiGenerateContent;
            }
            if lower_url.contains("openrouter.ai")
                || lower_url.contains("deepseek.com")
                || lower_url.contains("localhost:11434")
                || lower_url.contains("127.0.0.1:11434")
            {
                return Self::OpenAiChatCompletions;
            }
        }

        if lower_model.starts_with("claude-") {
            Self::AnthropicMessages
        } else if lower_model.starts_with("gemini-") {
            Self::GeminiGenerateContent
        } else if lower_model.starts_with("gpt-")
            || lower_model.starts_with("o1")
            || lower_model.starts_with("o3")
            || lower_model.starts_with("o4")
            || lower_model.starts_with("codex-")
        {
            Self::OpenAiResponses
        } else {
            Self::OpenAiChatCompletions
        }
    }
}

/// Code-editing tool surface exposed to the model so each model family uses
/// the grammar matching its post-training distribution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolSurfaceKind {
    /// OpenAI V4A patch grammar (`*** Begin Patch` / `*** Update File`).
    ApplyPatch,
    /// Anthropic-style exact `old_str` -> `new_str` editor.
    StrReplace,
    /// Structured JSON multi-hunk `{ target, replacement }` editor.
    StructuredEditFile,
}

impl ToolSurfaceKind {
    /// Selects the lowest-error edit grammar for a given dialect and model ID.
    pub fn recommended_for(dialect: WireDialect, model_id: &str) -> Self {
        let lower = model_id.to_ascii_lowercase();
        if lower.starts_with("claude-") || dialect == WireDialect::AnthropicMessages {
            Self::StrReplace
        } else if dialect == WireDialect::OpenAiResponses
            && (lower.starts_with("gpt-") || lower.starts_with("codex-") || lower.starts_with('o'))
        {
            Self::ApplyPatch
        } else {
            Self::StructuredEditFile
        }
    }
}

/// Provider-specific reasoning state that must round-trip losslessly across tool turns.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ReasoningArtifact {
    OpenAiEncrypted {
        item_id: String,
        encrypted_content: String,
    },
    AnthropicThinking {
        thinking: String,
        signature: String,
    },
    GeminiThoughtSignature {
        thought_summary: Option<String>,
        thought_signature: String,
    },
    PlainReasoningText {
        text: String,
    },
}

/// Normalized streaming event emitted by any `WireDialect` adapter into the Telox turn engine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum CanonicalTurnEvent {
    TextDelta {
        delta: String,
    },
    Reasoning {
        artifact: ReasoningArtifact,
    },
    ToolCallRequested {
        call_id: String,
        tool_name: String,
        arguments_json: String,
    },
    Completed {
        input_tokens: u64,
        cached_input_tokens: u64,
        output_tokens: u64,
    },
}

/// Functional roles inside the Telox harness that can be bound to distinct models.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentRole {
    /// Decomposes intent contracts, handles renegotiation, and replans after invalidation.
    Planner,
    /// Writes production source changes and runs implementation loops.
    Executor,
    /// Performs high-volume codebase search, log distillation, and MCP discovery.
    Explorer,
    /// Adversarially audits completion evidence and reviews test-amendment proposals.
    Verifier,
}

/// Configured model binding for a specific provider and model identifier.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoleModelBinding {
    pub provider_id: String,
    pub model_id: String,
    pub base_url: Option<String>,
    pub dialect_override: Option<WireDialect>,
    pub tool_surface_override: Option<ToolSurfaceKind>,
    pub enable_prompt_caching: bool,
}

impl RoleModelBinding {
    pub fn effective_dialect(&self) -> WireDialect {
        self.dialect_override
            .unwrap_or_else(|| WireDialect::infer(self.base_url.as_deref(), &self.model_id))
    }

    pub fn effective_tool_surface(&self) -> ToolSurfaceKind {
        let dialect = self.effective_dialect();
        self.tool_surface_override
            .unwrap_or_else(|| ToolSurfaceKind::recommended_for(dialect, &self.model_id))
    }
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum RouterError {
    #[error("missing default executor model binding")]
    MissingExecutorBinding,
    #[error(
        "adversarial verifier requires a distinct model from executor (`{model_id}`) when strict heterogeneity is enabled"
    )]
    HomogeneousVerifier { model_id: String },
}

/// Routes each harness role to its configured model and native tool grammar.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoleModelRouter {
    bindings: BTreeMap<AgentRole, RoleModelBinding>,
    enforce_heterogeneous_verifier: bool,
}

impl RoleModelRouter {
    pub fn new(
        bindings: BTreeMap<AgentRole, RoleModelBinding>,
        enforce_heterogeneous_verifier: bool,
    ) -> Result<Self, RouterError> {
        let Some(executor) = bindings.get(&AgentRole::Executor) else {
            return Err(RouterError::MissingExecutorBinding);
        };

        if enforce_heterogeneous_verifier
            && let Some(verifier) = bindings.get(&AgentRole::Verifier)
            && verifier.provider_id == executor.provider_id
            && verifier.model_id == executor.model_id
        {
            return Err(RouterError::HomogeneousVerifier {
                model_id: verifier.model_id.clone(),
            });
        }

        Ok(Self {
            bindings,
            enforce_heterogeneous_verifier,
        })
    }

    /// Resolves the model binding for `role`, falling back to `Executor` when unconfigured.
    pub fn resolve(&self, role: AgentRole) -> Result<&RoleModelBinding, RouterError> {
        if let Some(binding) = self.bindings.get(&role) {
            return Ok(binding);
        }
        self.bindings
            .get(&AgentRole::Executor)
            .ok_or(RouterError::MissingExecutorBinding)
    }

    pub fn enforces_heterogeneous_verifier(&self) -> bool {
        self.enforce_heterogeneous_verifier
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    #[test]
    fn infers_dialects_and_native_tool_surfaces_per_model_family() {
        let claude = RoleModelBinding {
            provider_id: "anthropic".to_string(),
            model_id: "claude-sonnet-4-6".to_string(),
            base_url: Some("https://api.anthropic.com/v1".to_string()),
            dialect_override: None,
            tool_surface_override: None,
            enable_prompt_caching: true,
        };
        assert_eq!(claude.effective_dialect(), WireDialect::AnthropicMessages);
        assert_eq!(claude.effective_tool_surface(), ToolSurfaceKind::StrReplace);

        let gpt = RoleModelBinding {
            provider_id: "openai".to_string(),
            model_id: "gpt-6.2-sol".to_string(),
            base_url: None,
            dialect_override: None,
            tool_surface_override: None,
            enable_prompt_caching: true,
        };
        assert_eq!(gpt.effective_dialect(), WireDialect::OpenAiResponses);
        assert_eq!(gpt.effective_tool_surface(), ToolSurfaceKind::ApplyPatch);

        let gemini = RoleModelBinding {
            provider_id: "google".to_string(),
            model_id: "gemini-4-carbon".to_string(),
            base_url: Some("https://generativelanguage.googleapis.com/v1beta".to_string()),
            dialect_override: None,
            tool_surface_override: None,
            enable_prompt_caching: true,
        };
        assert_eq!(
            gemini.effective_dialect(),
            WireDialect::GeminiGenerateContent
        );
        assert_eq!(
            gemini.effective_tool_surface(),
            ToolSurfaceKind::StructuredEditFile
        );

        let deepseek = RoleModelBinding {
            provider_id: "deepseek".to_string(),
            model_id: "deepseek-v3.2".to_string(),
            base_url: Some("https://api.deepseek.com/v1".to_string()),
            dialect_override: None,
            tool_surface_override: None,
            enable_prompt_caching: false,
        };
        assert_eq!(
            deepseek.effective_dialect(),
            WireDialect::OpenAiChatCompletions
        );
        assert_eq!(
            deepseek.effective_tool_surface(),
            ToolSurfaceKind::StructuredEditFile
        );
    }

    #[test]
    fn enforces_heterogeneous_verifier_when_requested() -> Result<(), RouterError> {
        let mut same_bindings = BTreeMap::new();
        let exec = RoleModelBinding {
            provider_id: "openai".to_string(),
            model_id: "gpt-6.2-sol".to_string(),
            base_url: None,
            dialect_override: None,
            tool_surface_override: None,
            enable_prompt_caching: true,
        };
        same_bindings.insert(AgentRole::Executor, exec.clone());
        same_bindings.insert(AgentRole::Verifier, exec.clone());

        let rejected = RoleModelRouter::new(same_bindings, true);
        assert_eq!(
            rejected.err(),
            Some(RouterError::HomogeneousVerifier {
                model_id: "gpt-6.2-sol".to_string()
            })
        );

        let mut hetero_bindings = BTreeMap::new();
        hetero_bindings.insert(AgentRole::Executor, exec);
        hetero_bindings.insert(
            AgentRole::Verifier,
            RoleModelBinding {
                provider_id: "anthropic".to_string(),
                model_id: "claude-opus-4-6".to_string(),
                base_url: None,
                dialect_override: None,
                tool_surface_override: None,
                enable_prompt_caching: true,
            },
        );
        let router = RoleModelRouter::new(hetero_bindings, true)?;
        assert_eq!(router.resolve(AgentRole::Explorer)?.model_id, "gpt-6.2-sol");
        assert_eq!(
            router.resolve(AgentRole::Verifier)?.model_id,
            "claude-opus-4-6"
        );
        Ok(())
    }
}
