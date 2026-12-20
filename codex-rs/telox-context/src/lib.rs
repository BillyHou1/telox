//! Deterministic State Projection replacing multi-pass lossy LLM chat summarization,
//! paired with a `FailedAttemptBlacklist` and progressive MCP tool schema disclosure.

use serde::Deserialize;
use serde::Serialize;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::collections::VecDeque;
use telox_intent::GoalStack;
use telox_intent::IntentContract;

/// Structured record of an approach that failed and was rolled back, preventing repeat loops
/// after ephemeral debug logs are deterministically discarded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FailedAttemptRecord {
    pub signature: String,
    pub attempted_strategy: String,
    pub failure_reason: String,
}

/// Bounded, deduplicated ledger of dead-end approaches for the active session.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FailedAttemptBlacklist {
    max_entries: usize,
    entries: VecDeque<FailedAttemptRecord>,
}

impl FailedAttemptBlacklist {
    pub fn new(max_entries: usize) -> Self {
        Self {
            max_entries: max_entries.max(1),
            entries: VecDeque::new(),
        }
    }

    pub fn record(&mut self, entry: FailedAttemptRecord) {
        self.entries.retain(|e| e.signature != entry.signature);
        if self.entries.len() >= self.max_entries {
            self.entries.pop_front();
        }
        self.entries.push_back(entry);
    }

    pub fn entries(&self) -> &VecDeque<FailedAttemptRecord> {
        &self.entries
    }
}

/// MCP tool definition split into a lightweight 1-line index entry and a lazy full JSON schema.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpToolEntry {
    pub qualified_name: String,
    pub one_line_summary: String,
    pub full_json_schema: String,
}

/// Progressive MCP tool registry that keeps full JSON schemas out of the context window
/// until the agent explicitly activates specific tools.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProgressiveMcpRegistry {
    catalog: BTreeMap<String, McpToolEntry>,
    activated: BTreeSet<String>,
}

impl ProgressiveMcpRegistry {
    pub fn register(&mut self, tool: McpToolEntry) {
        self.catalog.insert(tool.qualified_name.clone(), tool);
    }

    pub fn activate(&mut self, qualified_name: &str) -> bool {
        if self.catalog.contains_key(qualified_name) {
            self.activated.insert(qualified_name.to_string());
            true
        } else {
            false
        }
    }

    /// Compact directory listing (tens of tokens instead of 50,000+ tokens of raw schemas).
    pub fn compact_directory(&self) -> Vec<(&str, &str)> {
        self.catalog
            .values()
            .map(|t| (t.qualified_name.as_str(), t.one_line_summary.as_str()))
            .collect()
    }

    /// Full JSON schemas only for explicitly activated MCP tools.
    pub fn active_schemas(&self) -> Vec<&McpToolEntry> {
        self.activated
            .iter()
            .filter_map(|name| self.catalog.get(name))
            .collect()
    }
}

/// Clean projected context assembled deterministically from structured state rather than
/// rewritten chat summaries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectedTurnContext {
    pub contract_revision: u32,
    pub root_objective: String,
    pub hard_invariants: Vec<String>,
    pub pending_deliverables: Vec<String>,
    pub goal_stack_breadcrumbs: Vec<String>,
    pub active_policy_directives: Vec<String>,
    pub blacklisted_approaches: Vec<FailedAttemptRecord>,
    pub recent_raw_turns: Vec<String>,
}

/// Projects minimal, drift-free context snapshots for each execution step.
#[derive(Debug, Clone, Copy)]
pub struct StateProjector {
    max_recent_raw_turns: usize,
}

impl StateProjector {
    pub fn new(max_recent_raw_turns: usize) -> Self {
        Self {
            max_recent_raw_turns: max_recent_raw_turns.max(1),
        }
    }

    pub fn project(
        self,
        contract: &IntentContract,
        stack: &GoalStack,
        active_policies: &[String],
        blacklist: &FailedAttemptBlacklist,
        raw_turn_buffer: &[String],
    ) -> ProjectedTurnContext {
        let keep_from = raw_turn_buffer
            .len()
            .saturating_sub(self.max_recent_raw_turns);
        ProjectedTurnContext {
            contract_revision: contract.revision,
            root_objective: contract.root_objective.clone(),
            hard_invariants: contract
                .hard_invariants
                .iter()
                .map(|i| i.description.clone())
                .collect(),
            pending_deliverables: contract
                .deliverables
                .iter()
                .filter(|d| !d.verified)
                .map(|d| d.description.clone())
                .collect(),
            goal_stack_breadcrumbs: stack
                .breadcrumb_objectives()
                .into_iter()
                .map(str::to_owned)
                .collect(),
            active_policy_directives: active_policies.to_vec(),
            blacklisted_approaches: blacklist.entries().iter().cloned().collect(),
            recent_raw_turns: raw_turn_buffer[keep_from..].to_vec(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;
    use telox_intent::Deliverable;
    use telox_intent::HardInvariant;

    #[test]
    fn projects_structured_state_and_elides_old_raw_turns() {
        let mut contract = IntentContract::new("c-100", "Ship multi-provider streaming engine");
        contract.hard_invariants.push(HardInvariant {
            id: "inv-1".to_string(),
            description: "Zero .unwrap() across workspace crates".to_string(),
        });
        contract.deliverables.push(Deliverable {
            id: "d-1".to_string(),
            description: "Anthropic Messages SSE parser".to_string(),
            verification_hint: "cargo test -p telox-providers".to_string(),
            verified: true,
        });
        contract.deliverables.push(Deliverable {
            id: "d-2".to_string(),
            description: "Gemini thoughtSignature round-trip".to_string(),
            verification_hint: "cargo test -p telox-providers".to_string(),
            verified: false,
        });

        let mut stack = GoalStack::new(&contract.root_objective, BTreeSet::new());
        stack.push_intervention("Fix clippy lint in sse.rs", BTreeSet::new());

        let mut blacklist = FailedAttemptBlacklist::new(4);
        blacklist.record(FailedAttemptRecord {
            signature: "drop-thought-sig".to_string(),
            attempted_strategy: "Omit thoughtSignature on second tool turn".to_string(),
            failure_reason: "Gemini 4 returns HTTP 400 invalid function call sequence".to_string(),
        });

        let raw_turns = vec![
            "turn-1: large 20KB file dump".to_string(),
            "turn-2: old compiler stderr".to_string(),
            "turn-3: edited sse.rs".to_string(),
            "turn-4: cargo check passed".to_string(),
        ];

        let projector = StateProjector::new(2);
        let projected = projector.project(
            &contract,
            &stack,
            &["Prefer explicit thiserror enums over anyhow in library crates".to_string()],
            &blacklist,
            &raw_turns,
        );

        assert_eq!(
            projected.pending_deliverables,
            vec!["Gemini thoughtSignature round-trip".to_string()]
        );
        assert_eq!(projected.goal_stack_breadcrumbs.len(), 2);
        assert_eq!(projected.recent_raw_turns.len(), 2);
        assert_eq!(projected.blacklisted_approaches.len(), 1);
    }

    #[test]
    fn progressive_mcp_registry_exposes_full_schema_only_when_activated() {
        let mut mcp = ProgressiveMcpRegistry::default();
        mcp.register(McpToolEntry {
            qualified_name: "github/create_pull_request".to_string(),
            one_line_summary: "Open a GitHub pull request".to_string(),
            full_json_schema: "{\"type\":\"object\",\"properties\":{\"title\":{\"type\":\"string\"}}}"
                .to_string(),
        });
        mcp.register(McpToolEntry {
            qualified_name: "jira/search_issues".to_string(),
            one_line_summary: "Query Jira issues via JQL".to_string(),
            full_json_schema:
                "{\"type\":\"object\",\"properties\":{\"jql\":{\"type\":\"string\"}}}".to_string(),
        });

        assert_eq!(mcp.compact_directory().len(), 2);
        assert!(mcp.active_schemas().is_empty());

        assert!(mcp.activate("github/create_pull_request"));
        assert_eq!(mcp.active_schemas().len(), 1);
        assert_eq!(
            mcp.active_schemas()[0].qualified_name,
            "github/create_pull_request"
        );
    }
}
