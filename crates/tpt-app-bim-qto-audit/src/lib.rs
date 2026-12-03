// SPDX-License-Identifier: MIT OR Apache-2.0
//! Quantity audit events for tpt-app-bim-qto (spec §8, ADR 0007).
//!
//! Each event is one row of `quantity_audit`. The kinds match that table's CHECK constraint.
//! Events carry only units and values, never money (spec §1).
//!
//! This crate is std-only. It does not use `tpt-c-events`: that crate's `DomainEvent` has no
//! `created` or `overridden` variant, and it includes cost events that this app must never emit.

/// What happened to a quantity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuditKind {
    Created,
    Adjusted,
    Overridden,
}

impl AuditKind {
    /// The value stored in `quantity_audit.event_type`.
    pub fn as_db_str(self) -> &'static str {
        match self {
            AuditKind::Created => "created",
            AuditKind::Adjusted => "adjusted",
            AuditKind::Overridden => "overridden",
        }
    }

    /// Parses a stored `event_type`. `None` for anything the schema does not allow.
    pub fn from_db_str(s: &str) -> Option<Self> {
        match s {
            "created" => Some(AuditKind::Created),
            "adjusted" => Some(AuditKind::Adjusted),
            "overridden" => Some(AuditKind::Overridden),
            _ => None,
        }
    }
}

/// One audit event for one quantity.
#[derive(Debug, Clone, PartialEq)]
pub struct AuditEvent {
    pub kind: AuditKind,
    pub quantity_id: String,
    /// Absent for `created`.
    pub old_value: Option<f64>,
    /// Present for every kind.
    pub new_value: Option<f64>,
    /// The subject of the JWT that made the change.
    pub changed_by: String,
}

/// Why an event was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuditError {
    EmptyQuantityId,
    EmptyActor,
    /// `created` must not carry an old value; the other kinds must.
    WrongOldValue(AuditKind),
    /// `new_value` is required for every kind.
    MissingNewValue,
    NonFinite,
}

impl AuditEvent {
    /// A quantity was created with `value`.
    pub fn created(
        quantity_id: impl Into<String>,
        value: f64,
        changed_by: impl Into<String>,
    ) -> Result<Self, AuditError> {
        Self::build(
            AuditKind::Created,
            quantity_id,
            None,
            Some(value),
            changed_by,
        )
    }

    /// A quantity changed from `old` to `new`.
    pub fn adjusted(
        quantity_id: impl Into<String>,
        old: f64,
        new: f64,
        changed_by: impl Into<String>,
    ) -> Result<Self, AuditError> {
        Self::build(
            AuditKind::Adjusted,
            quantity_id,
            Some(old),
            Some(new),
            changed_by,
        )
    }

    /// A quantity was overridden (for example by a 2D measurement, spec §16) from `old` to `new`.
    pub fn overridden(
        quantity_id: impl Into<String>,
        old: f64,
        new: f64,
        changed_by: impl Into<String>,
    ) -> Result<Self, AuditError> {
        Self::build(
            AuditKind::Overridden,
            quantity_id,
            Some(old),
            Some(new),
            changed_by,
        )
    }

    fn build(
        kind: AuditKind,
        quantity_id: impl Into<String>,
        old_value: Option<f64>,
        new_value: Option<f64>,
        changed_by: impl Into<String>,
    ) -> Result<Self, AuditError> {
        let event = AuditEvent {
            kind,
            quantity_id: quantity_id.into(),
            old_value,
            new_value,
            changed_by: changed_by.into(),
        };
        event.validate()?;
        Ok(event)
    }

    /// Checks the invariants the database also enforces, so a bad event never reaches SQL.
    pub fn validate(&self) -> Result<(), AuditError> {
        if self.quantity_id.trim().is_empty() {
            return Err(AuditError::EmptyQuantityId);
        }
        if self.changed_by.trim().is_empty() {
            return Err(AuditError::EmptyActor);
        }
        let Some(new) = self.new_value else {
            return Err(AuditError::MissingNewValue);
        };
        match (self.kind, self.old_value) {
            (AuditKind::Created, Some(_)) => return Err(AuditError::WrongOldValue(self.kind)),
            (AuditKind::Adjusted | AuditKind::Overridden, None) => {
                return Err(AuditError::WrongOldValue(self.kind))
            }
            _ => {}
        }
        let finite = new.is_finite() && self.old_value.is_none_or(f64::is_finite);
        if !finite {
            return Err(AuditError::NonFinite);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn db_strings_round_trip() {
        for kind in [
            AuditKind::Created,
            AuditKind::Adjusted,
            AuditKind::Overridden,
        ] {
            assert_eq!(AuditKind::from_db_str(kind.as_db_str()), Some(kind));
        }
        assert_eq!(AuditKind::from_db_str("deleted"), None);
    }

    #[test]
    fn created_has_new_value_and_no_old() {
        let e = AuditEvent::created("q1", 42.0, "u1").unwrap();
        assert_eq!(e.kind, AuditKind::Created);
        assert_eq!((e.old_value, e.new_value), (None, Some(42.0)));
    }

    #[test]
    fn adjusted_and_overridden_need_both_values() {
        let a = AuditEvent::adjusted("q1", 40.0, 42.0, "u1").unwrap();
        assert_eq!((a.old_value, a.new_value), (Some(40.0), Some(42.0)));
        let o = AuditEvent::overridden("q1", 42.0, 45.0, "u1").unwrap();
        assert_eq!(o.kind, AuditKind::Overridden);
    }

    #[test]
    fn invariants_are_enforced() {
        assert_eq!(
            AuditEvent::created("", 1.0, "u1"),
            Err(AuditError::EmptyQuantityId)
        );
        assert_eq!(
            AuditEvent::created("q1", 1.0, "  "),
            Err(AuditError::EmptyActor)
        );
        assert_eq!(
            AuditEvent::created("q1", f64::NAN, "u1"),
            Err(AuditError::NonFinite)
        );
        assert_eq!(
            AuditEvent::adjusted("q1", f64::INFINITY, 1.0, "u1"),
            Err(AuditError::NonFinite)
        );
        let bad = AuditEvent {
            kind: AuditKind::Created,
            quantity_id: "q1".into(),
            old_value: Some(1.0),
            new_value: Some(2.0),
            changed_by: "u1".into(),
        };
        assert_eq!(
            bad.validate(),
            Err(AuditError::WrongOldValue(AuditKind::Created))
        );
        let no_old = AuditEvent {
            kind: AuditKind::Overridden,
            quantity_id: "q1".into(),
            old_value: None,
            new_value: Some(2.0),
            changed_by: "u1".into(),
        };
        assert_eq!(
            no_old.validate(),
            Err(AuditError::WrongOldValue(AuditKind::Overridden))
        );
        let no_new = AuditEvent {
            kind: AuditKind::Created,
            quantity_id: "q1".into(),
            old_value: None,
            new_value: None,
            changed_by: "u1".into(),
        };
        assert_eq!(no_new.validate(), Err(AuditError::MissingNewValue));
    }
}
