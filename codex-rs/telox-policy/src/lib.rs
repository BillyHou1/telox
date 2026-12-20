//! Self-growing human decision & operational habit policy engine.
//! Graduates recurring choices from `Intent Renegotiation` -> `ShadowConfirm` -> `AutonomousWithAudit`
//! while enforcing `BlastRadius` safety ceilings, 3-tier scope precedence, and instant override demotion.

use serde::Deserialize;
use serde::Serialize;
use std::collections::BTreeMap;

/// Blast radius of an operational or architectural decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlastRadius {
    /// Formatting, naming, file layout, local logging conventions.
    L0Trivial,
    /// Reversible module architecture or compatibility shims tracked cleanly in Git.
    L1Reversible,
    /// Public API contract changes, heavy dependency additions, significant budget expansion.
    L2HighImpact,
    /// Destructive mutations, external production writes, secret/permission alterations.
    L3Irreversible,
}

/// Storage and precedence tier for learned or declared policies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PolicyScope {
    /// Personal cross-repository habit (`~/.telox/profile.sqlite`).
    GlobalUser,
    /// Repository-committed team/project policy (`.telox/policies.toml`).
    Repository,
    /// Temporary explicit override for the active session.
    Session,
}

/// Progressive autonomy stage along the human-trust ladder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AutonomyStage {
    /// Permanent human approval gate (`L3Irreversible` actions cannot graduate past this).
    HardGate,
    /// Cold start: pause and present structured renegotiation options to the human.
    Renegotiate,
    /// Calibration: predict human choice, highlight recommendation, require lightweight confirm.
    ShadowConfirm,
    /// Graduated: apply automatically without interrupting and emit an audit receipt.
    AutonomousWithAudit,
}

/// High-signal observation captured when a human resolves an ambiguity or steers an implementation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecisionEpisode {
    pub domain: String,
    pub trigger_key: String,
    pub chosen_strategy: String,
    pub rationale: Option<String>,
    pub blast_radius: BlastRadius,
    pub scope: PolicyScope,
}

/// Learned or configured decision rule tracked by `telox-policy`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PolicyRule {
    pub rule_id: String,
    pub domain: String,
    pub trigger_key: String,
    pub preferred_strategy: String,
    pub rationale: Option<String>,
    pub scope: PolicyScope,
    pub blast_radius: BlastRadius,
    pub stage: AutonomyStage,
    pub consistent_choices: u32,
    pub consecutive_shadow_hits: u32,
    pub override_count: u32,
}

impl PolicyRule {
    /// Threshold of consistent explicit renegotiation choices before entering `ShadowConfirm`.
    pub const SHADOW_PROMOTION_THRESHOLD: u32 = 2;
    /// Consecutive shadow predictions accepted without override before entering `AutonomousWithAudit`.
    pub const AUTONOMOUS_PROMOTION_THRESHOLD: u32 = 3;

    pub fn new(rule_id: impl Into<String>, episode: DecisionEpisode) -> Self {
        let initial_stage = if episode.blast_radius == BlastRadius::L3Irreversible {
            AutonomyStage::HardGate
        } else {
            AutonomyStage::Renegotiate
        };
        Self {
            rule_id: rule_id.into(),
            domain: episode.domain,
            trigger_key: episode.trigger_key,
            preferred_strategy: episode.chosen_strategy,
            rationale: episode.rationale,
            scope: episode.scope,
            blast_radius: episode.blast_radius,
            stage: initial_stage,
            consistent_choices: 1,
            consecutive_shadow_hits: 0,
            override_count: 0,
        }
    }

    /// Records a human observation matching or contradicting this rule and updates its autonomy stage.
    pub fn observe_decision(&mut self, chosen_strategy: &str, rationale: Option<String>) {
        if self.blast_radius == BlastRadius::L3Irreversible {
            self.stage = AutonomyStage::HardGate;
            return;
        }

        if chosen_strategy != self.preferred_strategy {
            self.record_user_override(Some(chosen_strategy.to_string()), rationale);
            return;
        }

        if let Some(reason) = rationale {
            self.rationale = Some(reason);
        }

        match self.stage {
            AutonomyStage::HardGate => {}
            AutonomyStage::Renegotiate => {
                self.consistent_choices = self.consistent_choices.saturating_add(1);
                if self.consistent_choices >= Self::SHADOW_PROMOTION_THRESHOLD {
                    self.stage = AutonomyStage::ShadowConfirm;
                    self.consecutive_shadow_hits = 0;
                }
            }
            AutonomyStage::ShadowConfirm => {
                self.consistent_choices = self.consistent_choices.saturating_add(1);
                self.consecutive_shadow_hits = self.consecutive_shadow_hits.saturating_add(1);
                // Only L0Trivial and L1Reversible actions graduate to silent autonomous execution;
                // L2HighImpact caps at ShadowConfirm (one-key predicted confirmation).
                if self.consecutive_shadow_hits >= Self::AUTONOMOUS_PROMOTION_THRESHOLD
                    && self.blast_radius <= BlastRadius::L1Reversible
                {
                    self.stage = AutonomyStage::AutonomousWithAudit;
                }
            }
            AutonomyStage::AutonomousWithAudit => {
                self.consistent_choices = self.consistent_choices.saturating_add(1);
            }
        }
    }

    /// Instant negative-feedback demotion triggered when the user reverts or steers against the rule.
    pub fn record_user_override(
        &mut self,
        replacement_strategy: Option<String>,
        rationale: Option<String>,
    ) {
        self.override_count = self.override_count.saturating_add(1);
        self.consecutive_shadow_hits = 0;
        if let Some(next_strategy) = replacement_strategy {
            self.preferred_strategy = next_strategy;
            self.consistent_choices = 1;
        } else {
            self.consistent_choices = 0;
        }
        if let Some(reason) = rationale {
            self.rationale = Some(reason);
        }
        if self.blast_radius != BlastRadius::L3Irreversible {
            self.stage = AutonomyStage::Renegotiate;
        }
    }
}

/// Resolution returned to the harness when an architectural or operational fork arises.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum PolicyDecision {
    /// No learned rule or rule still at cold start / hard gate: ask the user explicitly.
    AskHuman {
        stage: AutonomyStage,
        existing_rule_id: Option<String>,
    },
    /// Rule is in `ShadowConfirm`: show predicted recommendation for quick one-key confirmation.
    ProposeShadowPrediction {
        rule_id: String,
        predicted_strategy: String,
        rationale: Option<String>,
    },
    /// Rule graduated to `AutonomousWithAudit`: execute silently and emit audit receipt.
    AutoApply {
        rule_id: String,
        strategy: String,
        audit_tag: String,
    },
}

/// Scoped policy store resolving `Session > Repository > GlobalUser`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PolicyStore {
    next_id: u64,
    rules: BTreeMap<(PolicyScope, String, String), PolicyRule>,
}

impl PolicyStore {
    pub fn record_episode(&mut self, episode: DecisionEpisode) -> &PolicyRule {
        let key = (
            episode.scope,
            episode.domain.clone(),
            episode.trigger_key.clone(),
        );
        if self.rules.contains_key(&key) {
            if let Some(existing) = self.rules.get_mut(&key) {
                existing.observe_decision(&episode.chosen_strategy, episode.rationale);
            }
        } else {
            self.next_id = self.next_id.saturating_add(1);
            let rule_id = format!("P-{:04}", self.next_id);
            let rule = PolicyRule::new(rule_id, episode);
            self.rules.insert(key.clone(), rule);
        }
        // Safe lookup of the entry just updated or inserted without unwrap.
        match self.rules.get(&key) {
            Some(rule) => rule,
            None => unreachable!("rule key was just inserted or updated"),
        }
    }

    /// Evaluates the highest-precedence policy (`Session > Repository > GlobalUser`) for a fork.
    pub fn evaluate(
        &self,
        domain: &str,
        trigger_key: &str,
        blast_radius: BlastRadius,
    ) -> PolicyDecision {
        if blast_radius == BlastRadius::L3Irreversible {
            return PolicyDecision::AskHuman {
                stage: AutonomyStage::HardGate,
                existing_rule_id: None,
            };
        }

        let scopes = [
            PolicyScope::Session,
            PolicyScope::Repository,
            PolicyScope::GlobalUser,
        ];

        for scope in scopes {
            let key = (scope, domain.to_string(), trigger_key.to_string());
            if let Some(rule) = self.rules.get(&key) {
                return match rule.stage {
                    AutonomyStage::HardGate | AutonomyStage::Renegotiate => {
                        PolicyDecision::AskHuman {
                            stage: rule.stage,
                            existing_rule_id: Some(rule.rule_id.clone()),
                        }
                    }
                    AutonomyStage::ShadowConfirm => PolicyDecision::ProposeShadowPrediction {
                        rule_id: rule.rule_id.clone(),
                        predicted_strategy: rule.preferred_strategy.clone(),
                        rationale: rule.rationale.clone(),
                    },
                    AutonomyStage::AutonomousWithAudit => PolicyDecision::AutoApply {
                        rule_id: rule.rule_id.clone(),
                        strategy: rule.preferred_strategy.clone(),
                        audit_tag: format!(
                            "[Policy Applied #{}: {}:{} -> {}]",
                            rule.rule_id, rule.domain, rule.trigger_key, rule.preferred_strategy
                        ),
                    },
                };
            }
        }

        PolicyDecision::AskHuman {
            stage: AutonomyStage::Renegotiate,
            existing_rule_id: None,
        }
    }

    /// Immediately demotes a rule upon human `git revert` or `turn/steer` rejection.
    pub fn demote_on_override(
        &mut self,
        scope: PolicyScope,
        domain: &str,
        trigger_key: &str,
        replacement_strategy: Option<String>,
        rationale: Option<String>,
    ) -> bool {
        let key = (scope, domain.to_string(), trigger_key.to_string());
        if let Some(rule) = self.rules.get_mut(&key) {
            rule.record_user_override(replacement_strategy, rationale);
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    #[test]
    fn graduates_from_renegotiation_to_shadow_to_autonomous_and_demotes_on_override() {
        let mut store = PolicyStore::default();
        let make_episode = || DecisionEpisode {
            domain: "api_compat".to_string(),
            trigger_key: "request_schema_mismatch".to_string(),
            chosen_strategy: "add_backward_compat_adapter".to_string(),
            rationale: Some("Never break existing v1 mobile clients".to_string()),
            blast_radius: BlastRadius::L1Reversible,
            scope: PolicyScope::Repository,
        };

        // 1st choice -> remains Renegotiate
        let r1 = store.record_episode(make_episode());
        assert_eq!(r1.stage, AutonomyStage::Renegotiate);

        // 2nd consistent choice -> promotes to ShadowConfirm
        let r2 = store.record_episode(make_episode());
        assert_eq!(r2.stage, AutonomyStage::ShadowConfirm);

        // 3 consecutive shadow confirmations -> promotes to AutonomousWithAudit
        store.record_episode(make_episode());
        store.record_episode(make_episode());
        let r5 = store.record_episode(make_episode());
        assert_eq!(r5.stage, AutonomyStage::AutonomousWithAudit);

        let decision = store.evaluate(
            "api_compat",
            "request_schema_mismatch",
            BlastRadius::L1Reversible,
        );
        assert!(matches!(decision, PolicyDecision::AutoApply { .. }));

        // Human overrides via turn/steer -> instant demotion back to Renegotiate!
        assert!(store.demote_on_override(
            PolicyScope::Repository,
            "api_compat",
            "request_schema_mismatch",
            Some("strict_schema_bump_v2".to_string()),
            Some("Moving internal endpoint to v2".to_string()),
        ));

        let post_override = store.evaluate(
            "api_compat",
            "request_schema_mismatch",
            BlastRadius::L1Reversible,
        );
        assert_eq!(
            post_override,
            PolicyDecision::AskHuman {
                stage: AutonomyStage::Renegotiate,
                existing_rule_id: Some("P-0001".to_string()),
            }
        );
    }

    #[test]
    fn irreversible_l3_actions_never_graduate_past_hard_gate() {
        let mut store = PolicyStore::default();
        for _ in 0..10 {
            let rule = store.record_episode(DecisionEpisode {
                domain: "database".to_string(),
                trigger_key: "drop_legacy_column".to_string(),
                chosen_strategy: "execute_drop_column".to_string(),
                rationale: None,
                blast_radius: BlastRadius::L3Irreversible,
                scope: PolicyScope::Repository,
            });
            assert_eq!(rule.stage, AutonomyStage::HardGate);
        }
    }

    #[test]
    fn repository_policy_overrides_global_user_habit() {
        let mut store = PolicyStore::default();
        // Global habit graduated to Autonomous
        for _ in 0..5 {
            store.record_episode(DecisionEpisode {
                domain: "error_handling".to_string(),
                trigger_key: "library_return_type".to_string(),
                chosen_strategy: "use_anyhow".to_string(),
                rationale: None,
                blast_radius: BlastRadius::L0Trivial,
                scope: PolicyScope::GlobalUser,
            });
        }
        // Repo policy explicitly prefers thiserror (even at ShadowConfirm stage)
        for _ in 0..2 {
            store.record_episode(DecisionEpisode {
                domain: "error_handling".to_string(),
                trigger_key: "library_return_type".to_string(),
                chosen_strategy: "use_thiserror".to_string(),
                rationale: Some("codex-rs workspace standard".to_string()),
                blast_radius: BlastRadius::L0Trivial,
                scope: PolicyScope::Repository,
            });
        }

        let resolved = store.evaluate(
            "error_handling",
            "library_return_type",
            BlastRadius::L0Trivial,
        );
        assert_eq!(
            resolved,
            PolicyDecision::ProposeShadowPrediction {
                rule_id: "P-0002".to_string(),
                predicted_strategy: "use_thiserror".to_string(),
                rationale: Some("codex-rs workspace standard".to_string()),
            }
        );
    }
}
