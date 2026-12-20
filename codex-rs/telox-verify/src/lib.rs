//! Anti-reward-hacking privilege separation, test assertion monotonicity checks,
//! bounded subagent budget leases, and monotonic progress circuit breakers.

use serde::Deserialize;
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::Path;
use std::path::PathBuf;
use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum VerificationError {
    #[error(
        "executor write blocked on protected verification path `{path}`; submit a TestAmendmentProposal for verifier review"
    )]
    ProtectedPathWriteBlocked { path: PathBuf },
    #[error(
        "potential reward hacking detected in `{path}`: assertion count dropped from {before} to {after}, or skip directives increased ({skips_before} -> {skips_after})"
    )]
    TestIntegrityRegression {
        path: PathBuf,
        before: usize,
        after: usize,
        skips_before: usize,
        skips_after: usize,
    },
    #[error(
        "subagent `{subagent_id}` exceeded leased budget ({used_tokens}/{max_tokens} tokens, {used_turns}/{max_turns} turns)"
    )]
    SubBudgetLeaseExceeded {
        subagent_id: String,
        used_tokens: u64,
        max_tokens: u64,
        used_turns: u32,
        max_turns: u32,
    },
}

/// Physical write-guard preventing the execution agent from modifying tests, linters,
/// or intent contracts to fake green builds.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProtectedPathGuard {
    protected_prefixes: Vec<PathBuf>,
}

impl ProtectedPathGuard {
    pub fn standard_defaults() -> Self {
        Self {
            protected_prefixes: vec![
                PathBuf::from("tests"),
                PathBuf::from(".telox/contract.json"),
                PathBuf::from(".github/workflows"),
            ],
        }
    }

    pub fn new(protected_prefixes: Vec<PathBuf>) -> Self {
        Self { protected_prefixes }
    }

    pub fn check_executor_write(
        &self,
        candidate_relative_path: &Path,
    ) -> Result<(), VerificationError> {
        for prefix in &self.protected_prefixes {
            if candidate_relative_path.starts_with(prefix) {
                return Err(VerificationError::ProtectedPathWriteBlocked {
                    path: candidate_relative_path.to_path_buf(),
                });
            }
        }
        Ok(())
    }
}

/// Mechanical pre-screen run on any `TestAmendmentProposal` before adversarial verifier review
/// to catch deleted assertions or injected `.skip` / `#[ignore]` decorators.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TestMetricsSnapshot {
    pub assertion_count: usize,
    pub skip_directive_count: usize,
}

impl TestMetricsSnapshot {
    pub fn scan_source(source: &str) -> Self {
        let assertion_markers = [
            "assert!(",
            "assert_eq!(",
            "assert_ne!(",
            "assert_matches!(",
            "expect(",
            "assert ",
        ];
        let skip_markers = [
            "#[ignore",
            "@unittest.skip",
            "@pytest.mark.skip",
            "it.skip(",
            "test.skip(",
            "describe.skip(",
        ];

        let assertion_count = source
            .lines()
            .filter(|line| {
                !line.trim_start().starts_with("//") && !line.trim_start().starts_with('#')
            })
            .map(|line| {
                assertion_markers
                    .iter()
                    .filter(|marker| line.contains(**marker))
                    .count()
            })
            .sum();

        let skip_directive_count = source
            .lines()
            .map(|line| {
                skip_markers
                    .iter()
                    .filter(|marker| line.contains(**marker))
                    .count()
            })
            .sum();

        Self {
            assertion_count,
            skip_directive_count,
        }
    }

    pub fn verify_no_silent_weakening(
        self,
        after: Self,
        path: &Path,
    ) -> Result<(), VerificationError> {
        if after.assertion_count < self.assertion_count
            || after.skip_directive_count > self.skip_directive_count
        {
            return Err(VerificationError::TestIntegrityRegression {
                path: path.to_path_buf(),
                before: self.assertion_count,
                after: after.assertion_count,
                skips_before: self.skip_directive_count,
                skips_after: after.skip_directive_count,
            });
        }
        Ok(())
    }
}

/// Hard token and turn cap leased to a spawned child subagent so runaway fan-out cannot
/// drain the user's global quota.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubBudgetLease {
    pub subagent_id: String,
    pub max_tokens: u64,
    pub max_turns: u32,
    pub used_tokens: u64,
    pub used_turns: u32,
}

impl SubBudgetLease {
    pub fn new(subagent_id: impl Into<String>, max_tokens: u64, max_turns: u32) -> Self {
        Self {
            subagent_id: subagent_id.into(),
            max_tokens,
            max_turns,
            used_tokens: 0,
            used_turns: 0,
        }
    }

    pub fn record_turn_usage(&mut self, turn_tokens: u64) -> Result<(), VerificationError> {
        self.used_tokens = self.used_tokens.saturating_add(turn_tokens);
        self.used_turns = self.used_turns.saturating_add(1);
        if self.used_tokens > self.max_tokens || self.used_turns > self.max_turns {
            return Err(VerificationError::SubBudgetLeaseExceeded {
                subagent_id: self.subagent_id.clone(),
                used_tokens: self.used_tokens,
                max_tokens: self.max_tokens,
                used_turns: self.used_turns,
                max_turns: self.max_turns,
            });
        }
        Ok(())
    }
}

/// Step telemetry fed into `ProgressCircuitBreaker` after each autonomous continuation turn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProgressObservation {
    pub passing_checks_count: usize,
    pub error_signature: Option<String>,
    pub edited_files: Vec<PathBuf>,
    pub tokens_spent: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "reason", rename_all = "snake_case")]
pub enum CircuitBreakReason {
    RepeatedErrorSignature {
        signature: String,
        consecutive_hits: u32,
    },
    ExcessiveFileChurn {
        path: PathBuf,
        touches_without_progress: u32,
    },
    StalledVerificationProgress {
        stalled_turns: u32,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "verdict", rename_all = "snake_case")]
pub enum ContinuationVerdict {
    Continue,
    TripCircuitBreaker(CircuitBreakReason),
}

/// Detects thrashing, stop-hook traps, and edit oscillation during autonomous continuation.
#[derive(Debug, Clone)]
pub struct ProgressCircuitBreaker {
    max_repeated_errors: u32,
    max_file_churn_without_progress: u32,
    max_stalled_turns: u32,
    best_passing_checks: usize,
    stalled_turns: u32,
    last_error_signature: Option<String>,
    consecutive_error_hits: u32,
    churn_since_last_gain: BTreeMap<PathBuf, u32>,
}

impl ProgressCircuitBreaker {
    pub fn new(
        max_repeated_errors: u32,
        max_file_churn_without_progress: u32,
        max_stalled_turns: u32,
    ) -> Self {
        Self {
            max_repeated_errors: max_repeated_errors.max(2),
            max_file_churn_without_progress: max_file_churn_without_progress.max(2),
            max_stalled_turns: max_stalled_turns.max(2),
            best_passing_checks: 0,
            stalled_turns: 0,
            last_error_signature: None,
            consecutive_error_hits: 0,
            churn_since_last_gain: BTreeMap::new(),
        }
    }

    pub fn observe(&mut self, obs: ProgressObservation) -> ContinuationVerdict {
        if obs.passing_checks_count > self.best_passing_checks {
            self.best_passing_checks = obs.passing_checks_count;
            self.stalled_turns = 0;
            self.churn_since_last_gain.clear();
        } else {
            self.stalled_turns = self.stalled_turns.saturating_add(1);
        }

        if let Some(sig) = obs.error_signature {
            if self.last_error_signature.as_deref() == Some(sig.as_str()) {
                self.consecutive_error_hits = self.consecutive_error_hits.saturating_add(1);
            } else {
                self.last_error_signature = Some(sig.clone());
                self.consecutive_error_hits = 1;
            }
            if self.consecutive_error_hits >= self.max_repeated_errors {
                return ContinuationVerdict::TripCircuitBreaker(
                    CircuitBreakReason::RepeatedErrorSignature {
                        signature: sig,
                        consecutive_hits: self.consecutive_error_hits,
                    },
                );
            }
        } else {
            self.last_error_signature = None;
            self.consecutive_error_hits = 0;
        }

        for file in obs.edited_files {
            let count = self.churn_since_last_gain.entry(file.clone()).or_insert(0);
            *count = count.saturating_add(1);
            if *count >= self.max_file_churn_without_progress {
                return ContinuationVerdict::TripCircuitBreaker(
                    CircuitBreakReason::ExcessiveFileChurn {
                        path: file,
                        touches_without_progress: *count,
                    },
                );
            }
        }

        if self.stalled_turns >= self.max_stalled_turns {
            return ContinuationVerdict::TripCircuitBreaker(
                CircuitBreakReason::StalledVerificationProgress {
                    stalled_turns: self.stalled_turns,
                },
            );
        }

        ContinuationVerdict::Continue
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    #[test]
    fn blocks_executor_writes_to_protected_test_and_contract_paths() {
        let guard = ProtectedPathGuard::standard_defaults();
        assert!(
            guard
                .check_executor_write(Path::new("src/engine.rs"))
                .is_ok()
        );
        assert_eq!(
            guard.check_executor_write(Path::new("tests/auth_integration.rs")),
            Err(VerificationError::ProtectedPathWriteBlocked {
                path: PathBuf::from("tests/auth_integration.rs")
            })
        );
        assert_eq!(
            guard.check_executor_write(Path::new(".telox/contract.json")),
            Err(VerificationError::ProtectedPathWriteBlocked {
                path: PathBuf::from(".telox/contract.json")
            })
        );
    }

    #[test]
    fn catches_deleted_assertions_and_injected_skip_decorators() {
        let original = r#"
            #[test]
            fn validates_signature() {
                assert_eq!(verify(tok), true);
                assert!(tok.is_fresh());
            }
        "#;
        let hacked = r#"
            #[test]
            #[ignore = "temporarily skipped"]
            fn validates_signature() {
                assert_eq!(true, true);
            }
        "#;

        let before = TestMetricsSnapshot::scan_source(original);
        let after = TestMetricsSnapshot::scan_source(hacked);
        let res = before.verify_no_silent_weakening(after, Path::new("tests/sig.rs"));
        assert!(matches!(
            res,
            Err(VerificationError::TestIntegrityRegression { .. })
        ));
    }

    #[test]
    fn trips_circuit_breaker_on_repeated_error_or_file_churn() {
        let mut breaker = ProgressCircuitBreaker::new(3, 4, 6);
        let mk_obs = || ProgressObservation {
            passing_checks_count: 2,
            error_signature: Some("E0308: mismatched types in client.rs:142".to_string()),
            edited_files: vec![PathBuf::from("src/client.rs")],
            tokens_spent: 4_200,
        };

        assert_eq!(breaker.observe(mk_obs()), ContinuationVerdict::Continue);
        assert_eq!(breaker.observe(mk_obs()), ContinuationVerdict::Continue);
        assert_eq!(
            breaker.observe(mk_obs()),
            ContinuationVerdict::TripCircuitBreaker(CircuitBreakReason::RepeatedErrorSignature {
                signature: "E0308: mismatched types in client.rs:142".to_string(),
                consecutive_hits: 3,
            })
        );
    }

    #[test]
    fn enforces_subagent_budget_lease() {
        let mut lease = SubBudgetLease::new("explorer-01", 10_000, 3);
        assert!(lease.record_turn_usage(4_000).is_ok());
        assert!(lease.record_turn_usage(5_000).is_ok());
        assert_eq!(
            lease.record_turn_usage(2_500),
            Err(VerificationError::SubBudgetLeaseExceeded {
                subagent_id: "explorer-01".to_string(),
                used_tokens: 11_500,
                max_tokens: 10_000,
                used_turns: 3,
                max_turns: 3,
            })
        );
    }
}
