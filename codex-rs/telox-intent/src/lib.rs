//! Versioned Intent Contracts and side-effect-aware Goal Call Stack (`Interrupt & Resume`).

use serde::Deserialize;
use serde::Serialize;
use std::collections::BTreeSet;
use std::path::PathBuf;
use thiserror::Error;

/// Non-negotiable boundary constraint that must hold throughout the task.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HardInvariant {
    pub id: String,
    pub description: String,
}

/// Concrete deliverable mapped to an objective verification check.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Deliverable {
    pub id: String,
    pub description: String,
    pub verification_hint: String,
    pub verified: bool,
}

/// Status of an architectural or environmental assumption made during planning.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum AssumptionStatus {
    Unverified,
    Confirmed,
    Falsified { evidence: String },
}

/// Premise recorded in the contract that triggers `Intent Renegotiation` if falsified.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FalsifiableAssumption {
    pub id: String,
    pub statement: String,
    pub status: AssumptionStatus,
}

/// Versioned contract separating durable user intent from ephemeral chat history.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IntentContract {
    pub contract_id: String,
    pub revision: u32,
    pub root_objective: String,
    pub hard_invariants: Vec<HardInvariant>,
    pub deliverables: Vec<Deliverable>,
    pub assumptions: Vec<FalsifiableAssumption>,
}

/// Structured event raised when execution evidence contradicts a planning assumption.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RenegotiationRequest {
    pub contract_id: String,
    pub contract_revision: u32,
    pub assumption_id: String,
    pub assumption_statement: String,
    pub falsifying_evidence: String,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum IntentError {
    #[error("unknown assumption id `{0}`")]
    UnknownAssumption(String),
    #[error("cannot pop the root goal frame from GoalStack; mark deliverables verified instead")]
    CannotPopRootFrame,
    #[error("goal stack is unexpectedly empty")]
    EmptyStack,
}

impl IntentContract {
    pub fn new(contract_id: impl Into<String>, root_objective: impl Into<String>) -> Self {
        Self {
            contract_id: contract_id.into(),
            revision: 1,
            root_objective: root_objective.into(),
            hard_invariants: Vec::new(),
            deliverables: Vec::new(),
            assumptions: Vec::new(),
        }
    }

    pub fn is_fulfilled(&self) -> bool {
        !self.deliverables.is_empty() && self.deliverables.iter().all(|d| d.verified)
    }

    /// Marks an assumption falsified and produces a `RenegotiationRequest` to pause blind execution.
    pub fn falsify_assumption(
        &mut self,
        assumption_id: &str,
        evidence: impl Into<String>,
    ) -> Result<RenegotiationRequest, IntentError> {
        let evidence_str = evidence.into();
        let Some(assumption) = self.assumptions.iter_mut().find(|a| a.id == assumption_id) else {
            return Err(IntentError::UnknownAssumption(assumption_id.to_string()));
        };
        assumption.status = AssumptionStatus::Falsified {
            evidence: evidence_str.clone(),
        };
        Ok(RenegotiationRequest {
            contract_id: self.contract_id.clone(),
            contract_revision: self.revision,
            assumption_id: assumption.id.clone(),
            assumption_statement: assumption.statement.clone(),
            falsifying_evidence: evidence_str,
        })
    }

    /// Applies an agreed renegotiation amendment and bumps the contract revision.
    pub fn amend_objective(&mut self, updated_objective: impl Into<String>) {
        self.root_objective = updated_objective.into();
        self.revision = self.revision.saturating_add(1);
    }
}

/// Classification of a frame pushed onto the `GoalStack`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FrameKind {
    RootGoal,
    ScopedIntervention,
    RenegotiationResolution,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FrameStatus {
    Active,
    Suspended,
    NeedsReplan,
}

/// Scoped execution frame isolating local human steering detours from the parent objective.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GoalFrame {
    pub frame_id: u64,
    pub kind: FrameKind,
    pub objective: String,
    /// Files or module paths that this frame's current plan assumes remain unchanged.
    pub assumed_clean_paths: BTreeSet<PathBuf>,
    pub status: FrameStatus,
    /// Compact receipts folded from completed child interventions (replaces 100s of raw debug turns).
    pub child_receipts: Vec<FrameReturnReceipt>,
}

/// Compact side-effect receipt returned when a child intervention pops off the stack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrameReturnReceipt {
    pub frame_id: u64,
    pub objective: String,
    pub outcome_summary: String,
    pub touched_paths: BTreeSet<PathBuf>,
    pub public_interface_changes: Vec<String>,
    pub discovered_constraints: Vec<String>,
}

/// Result of checking whether a popped child intervention invalidated the suspended parent frame.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "verdict", rename_all = "snake_case")]
pub enum ParentInvalidationOutcome {
    /// No path overlap or public contract shift; parent frame resumes directly.
    CleanResume { resumed_frame_id: u64 },
    /// Child side effects touched parent dependencies or public interfaces; incremental replan needed.
    RequiresReplan {
        affected_frame_id: u64,
        overlapping_paths: Vec<PathBuf>,
        public_interface_changes: Vec<String>,
    },
}

/// Hierarchical goal call stack enabling local human `Interrupt & Resume` without losing global intent.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GoalStack {
    next_frame_id: u64,
    frames: Vec<GoalFrame>,
}

impl GoalStack {
    pub fn new(root_objective: impl Into<String>, root_dependencies: BTreeSet<PathBuf>) -> Self {
        let root = GoalFrame {
            frame_id: 1,
            kind: FrameKind::RootGoal,
            objective: root_objective.into(),
            assumed_clean_paths: root_dependencies,
            status: FrameStatus::Active,
            child_receipts: Vec::new(),
        };
        Self {
            next_frame_id: 2,
            frames: vec![root],
        }
    }

    pub fn active_frame(&self) -> Result<&GoalFrame, IntentError> {
        self.frames.last().ok_or(IntentError::EmptyStack)
    }

    pub fn depth(&self) -> usize {
        self.frames.len()
    }

    /// Breadcrumb trail from root objective down to the currently active scoped frame.
    pub fn breadcrumb_objectives(&self) -> Vec<&str> {
        self.frames.iter().map(|f| f.objective.as_str()).collect()
    }

    /// Suspends the current frame and pushes an isolated local human intervention frame.
    pub fn push_intervention(
        &mut self,
        objective: impl Into<String>,
        assumed_clean_paths: BTreeSet<PathBuf>,
    ) -> u64 {
        if let Some(current) = self.frames.last_mut() {
            current.status = FrameStatus::Suspended;
        }
        let id = self.next_frame_id;
        self.next_frame_id = self.next_frame_id.saturating_add(1);
        self.frames.push(GoalFrame {
            frame_id: id,
            kind: FrameKind::ScopedIntervention,
            objective: objective.into(),
            assumed_clean_paths,
            status: FrameStatus::Active,
            child_receipts: Vec::new(),
        });
        id
    }

    /// Pops the finished local intervention, folds it into a compact receipt on the parent frame,
    /// and verifies whether child filesystem/interface mutations invalidated the parent's plan.
    pub fn pop_with_receipt(
        &mut self,
        outcome_summary: impl Into<String>,
        touched_paths: BTreeSet<PathBuf>,
        public_interface_changes: Vec<String>,
        discovered_constraints: Vec<String>,
    ) -> Result<ParentInvalidationOutcome, IntentError> {
        if self.frames.len() <= 1 {
            return Err(IntentError::CannotPopRootFrame);
        }
        let Some(popped) = self.frames.pop() else {
            return Err(IntentError::EmptyStack);
        };
        let Some(parent) = self.frames.last_mut() else {
            return Err(IntentError::EmptyStack);
        };

        let overlapping_paths: Vec<PathBuf> = parent
            .assumed_clean_paths
            .intersection(&touched_paths)
            .cloned()
            .collect();

        let receipt = FrameReturnReceipt {
            frame_id: popped.frame_id,
            objective: popped.objective,
            outcome_summary: outcome_summary.into(),
            touched_paths,
            public_interface_changes: public_interface_changes.clone(),
            discovered_constraints,
        };
        parent.child_receipts.push(receipt);

        if overlapping_paths.is_empty() && public_interface_changes.is_empty() {
            parent.status = FrameStatus::Active;
            Ok(ParentInvalidationOutcome::CleanResume {
                resumed_frame_id: parent.frame_id,
            })
        } else {
            parent.status = FrameStatus::NeedsReplan;
            Ok(ParentInvalidationOutcome::RequiresReplan {
                affected_frame_id: parent.frame_id,
                overlapping_paths,
                public_interface_changes,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    #[test]
    fn clean_local_intervention_resumes_parent_without_replan() -> Result<(), IntentError> {
        let root_deps = BTreeSet::from([PathBuf::from("src/billing/invoice.rs")]);
        let mut stack = GoalStack::new("Implement end-to-end multi-currency invoicing", root_deps);

        let child_id = stack.push_intervention(
            "Fix timezone formatting glitch in logger",
            BTreeSet::from([PathBuf::from("src/logging/tz.rs")]),
        );
        assert_eq!(child_id, 2);
        assert_eq!(stack.depth(), 2);

        let outcome = stack.pop_with_receipt(
            "Fixed UTC offset sign in tz.rs",
            BTreeSet::from([PathBuf::from("src/logging/tz.rs")]),
            Vec::new(),
            Vec::new(),
        )?;

        assert_eq!(
            outcome,
            ParentInvalidationOutcome::CleanResume {
                resumed_frame_id: 1
            }
        );
        assert_eq!(stack.active_frame()?.status, FrameStatus::Active);
        assert_eq!(stack.active_frame()?.child_receipts.len(), 1);
        Ok(())
    }

    #[test]
    fn overlapping_side_effect_marks_parent_for_incremental_replan() -> Result<(), IntentError> {
        let root_deps = BTreeSet::from([PathBuf::from("src/auth/token.rs")]);
        let mut stack = GoalStack::new("Migrate API gateway to OAuth 2.1", root_deps);

        stack.push_intervention("Refactor token claims struct", BTreeSet::new());
        let outcome = stack.pop_with_receipt(
            "Changed TokenClaims::subject from String to UserId",
            BTreeSet::from([PathBuf::from("src/auth/token.rs")]),
            vec!["TokenClaims::subject: String -> UserId".to_string()],
            vec!["All callers must parse UserId at boundary".to_string()],
        )?;

        assert_eq!(
            outcome,
            ParentInvalidationOutcome::RequiresReplan {
                affected_frame_id: 1,
                overlapping_paths: vec![PathBuf::from("src/auth/token.rs")],
                public_interface_changes: vec![
                    "TokenClaims::subject: String -> UserId".to_string()
                ],
            }
        );
        assert_eq!(stack.active_frame()?.status, FrameStatus::NeedsReplan);
        Ok(())
    }

    #[test]
    fn falsifying_assumption_emits_renegotiation_request() -> Result<(), IntentError> {
        let mut contract = IntentContract::new("c-01", "Add zero-downtime Redis session cache");
        contract.assumptions.push(FalsifiableAssumption {
            id: "a-redis".to_string(),
            statement: "Production cluster already exposes Redis 7+".to_string(),
            status: AssumptionStatus::Unverified,
        });

        let req = contract.falsify_assumption(
            "a-redis",
            "infra/terraform shows Valkey/Redis is absent; only PostgreSQL 17 is provisioned",
        )?;
        assert_eq!(req.assumption_id, "a-redis");
        assert_eq!(req.contract_revision, 1);

        contract.amend_objective("Use PostgreSQL UNLOGGED session table instead of Redis");
        assert_eq!(contract.revision, 2);
        Ok(())
    }
}
