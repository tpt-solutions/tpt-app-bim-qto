// SPDX-License-Identifier: MIT OR Apache-2.0
//! Takeoff job lifecycle (todo.md Phase 3, spec §8).
//!
//! `pending -> running -> completed | failed`. A failed job is retried only by an
//! explicit `retry()` call, never automatically. The status strings match the
//! `takeoffs.status` CHECK constraint in migration 004.

use std::fmt;

/// Where a takeoff job is in its lifecycle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TakeoffStatus {
    Pending,
    Running,
    Completed,
    /// Carries the reason the job failed. Required by migration 004 for `failed` rows.
    Failed {
        reason: String,
    },
}

/// A move the lifecycle does not allow.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransitionError {
    /// The job is in `from` and cannot move to the requested state.
    Invalid {
        from: &'static str,
        to: &'static str,
    },
    /// A failure needs a non-empty reason.
    EmptyReason,
}

impl fmt::Display for TransitionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TransitionError::Invalid { from, to } => {
                write!(f, "takeoff cannot move from {from} to {to}")
            }
            TransitionError::EmptyReason => write!(f, "a failed takeoff needs a reason"),
        }
    }
}

impl std::error::Error for TransitionError {}

impl TakeoffStatus {
    /// The string stored in `takeoffs.status`.
    pub fn as_db_str(&self) -> &'static str {
        match self {
            TakeoffStatus::Pending => "pending",
            TakeoffStatus::Running => "running",
            TakeoffStatus::Completed => "completed",
            TakeoffStatus::Failed { .. } => "failed",
        }
    }

    /// A worker picks up a pending job.
    pub fn start(self) -> Result<Self, TransitionError> {
        match self {
            TakeoffStatus::Pending => Ok(TakeoffStatus::Running),
            other => Err(invalid(&other, "running")),
        }
    }

    /// The running job produced its quantities.
    pub fn complete(self) -> Result<Self, TransitionError> {
        match self {
            TakeoffStatus::Running => Ok(TakeoffStatus::Completed),
            other => Err(invalid(&other, "completed")),
        }
    }

    /// The running job failed. The reason is required.
    pub fn fail(self, reason: impl Into<String>) -> Result<Self, TransitionError> {
        let reason = reason.into();
        if reason.trim().is_empty() {
            return Err(TransitionError::EmptyReason);
        }
        match self {
            TakeoffStatus::Running => Ok(TakeoffStatus::Failed { reason }),
            other => Err(invalid(&other, "failed")),
        }
    }

    /// An explicit operator request to rerun a failed job. Returns it to pending.
    pub fn retry(self) -> Result<Self, TransitionError> {
        match self {
            TakeoffStatus::Failed { .. } => Ok(TakeoffStatus::Pending),
            other => Err(invalid(&other, "pending")),
        }
    }

    /// Completed jobs never change again.
    pub fn is_terminal(&self) -> bool {
        matches!(self, TakeoffStatus::Completed)
    }
}

fn invalid(from: &TakeoffStatus, to: &'static str) -> TransitionError {
    TransitionError::Invalid {
        from: from.as_db_str(),
        to,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn running() -> TakeoffStatus {
        TakeoffStatus::Pending.start().expect("pending starts")
    }

    #[test]
    fn happy_path_pending_running_completed() {
        let done = running().complete().unwrap();
        assert_eq!(done, TakeoffStatus::Completed);
        assert!(done.is_terminal());
        assert_eq!(done.as_db_str(), "completed");
    }

    #[test]
    fn failure_records_reason_and_needs_explicit_retry() {
        let failed = running()
            .fail("rule set references unknown standard")
            .unwrap();
        assert_eq!(failed.as_db_str(), "failed");
        assert!(!failed.is_terminal());
        // Retry is explicit: it returns the job to pending, and nothing else does.
        assert_eq!(failed.retry().unwrap(), TakeoffStatus::Pending);
    }

    #[test]
    fn failure_requires_a_reason() {
        assert_eq!(running().fail("   "), Err(TransitionError::EmptyReason));
        assert_eq!(running().fail(""), Err(TransitionError::EmptyReason));
    }

    #[test]
    fn illegal_transitions_are_rejected() {
        // Pending cannot jump straight to completed or failed.
        assert_eq!(
            TakeoffStatus::Pending.complete(),
            Err(TransitionError::Invalid {
                from: "pending",
                to: "completed"
            })
        );
        assert_eq!(
            TakeoffStatus::Pending.fail("x"),
            Err(TransitionError::Invalid {
                from: "pending",
                to: "failed"
            })
        );
        // Completed is terminal.
        assert!(TakeoffStatus::Completed.retry().is_err());
        assert!(TakeoffStatus::Completed.start().is_err());
        // Running cannot be started again.
        assert!(running().start().is_err());
        // Retry is only for failed jobs.
        assert!(TakeoffStatus::Pending.retry().is_err());
    }

    #[test]
    fn db_strings_match_migration_check() {
        assert_eq!(TakeoffStatus::Pending.as_db_str(), "pending");
        assert_eq!(TakeoffStatus::Running.as_db_str(), "running");
    }
}
