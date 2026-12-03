// SPDX-License-Identifier: MIT OR Apache-2.0
//! Edge quantity overrides with CRDT merge and a text delta format (ADR 0017).
//!
//! Each quantity id holds one last-writer-wins register from `tpt-c-sync`. A local write
//! queues an op. `take_delta` encodes the queue for the server or another device.
//! `apply_delta` parses a whole delta, then merges it, so a bad delta changes nothing.
//!
//! The delta is plain text with no serde (ADR 0012). Its first line is `tpt-delta v1`.
//! Each op is `put <key-hex> <counter> <actor-hex> <value-bits-hex>`.

use std::collections::BTreeMap;
use std::fmt;

use tpt_c_sync::{LwwRegister, LwwTimestamp};

const HEADER: &str = "tpt-delta v1";

/// One queued or received register write.
#[derive(Debug, Clone, PartialEq)]
pub struct Op {
    pub key: String,
    pub register: LwwRegister<f64>,
}

/// Why a value or delta was refused. Nothing is applied when a delta is refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeltaError {
    /// The first line is not `tpt-delta v1`.
    Header,
    /// A line does not have the `put` shape, or a field does not parse.
    Malformed(&'static str),
    /// A value is NaN or infinite.
    NonFinite,
    /// A quantity id is empty.
    EmptyKey,
    /// An actor id is empty.
    EmptyActor,
}

impl fmt::Display for DeltaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DeltaError::Header => write!(f, "delta header is not `{HEADER}`"),
            DeltaError::Malformed(why) => write!(f, "malformed delta: {why}"),
            DeltaError::NonFinite => write!(f, "quantity value must be finite"),
            DeltaError::EmptyKey => write!(f, "quantity id must not be empty"),
            DeltaError::EmptyActor => write!(f, "actor id must not be empty"),
        }
    }
}

impl std::error::Error for DeltaError {}

/// Quantity overrides held on one device, merged with other devices by LWW.
#[derive(Debug, Clone)]
pub struct EdgeQuantities {
    actor: String,
    /// Lamport clock: raised to the highest counter seen, bumped on each local write.
    clock: u64,
    state: BTreeMap<String, LwwRegister<f64>>,
    pending: Vec<Op>,
}

impl EdgeQuantities {
    /// An empty store for the device or user identified by `actor`.
    pub fn new(actor: impl Into<String>) -> Self {
        Self {
            actor: actor.into(),
            clock: 0,
            state: BTreeMap::new(),
            pending: Vec::new(),
        }
    }

    pub fn actor(&self) -> &str {
        &self.actor
    }

    /// The current value for a quantity id, after every merge so far.
    pub fn get(&self, key: &str) -> Option<f64> {
        self.state.get(key).map(|r| r.value)
    }

    /// Every held value, in key order. Two stores that have converged return equal snapshots.
    pub fn snapshot(&self) -> BTreeMap<String, f64> {
        self.state
            .iter()
            .map(|(k, r)| (k.clone(), r.value))
            .collect()
    }

    /// How many local writes are waiting to be pushed.
    pub fn pending_len(&self) -> usize {
        self.pending.len()
    }

    /// Record a local override. It applies at once and is queued for the next push.
    pub fn set(&mut self, key: &str, value: f64) -> Result<(), DeltaError> {
        validate_key(key)?;
        if !value.is_finite() {
            return Err(DeltaError::NonFinite);
        }
        self.clock += 1;
        let register = LwwRegister::new(value, LwwTimestamp::new(self.clock, self.actor.clone()));
        self.state.insert(key.to_owned(), register.clone());
        self.pending.push(Op {
            key: key.to_owned(),
            register,
        });
        Ok(())
    }

    /// Push side: encode and clear the queued writes. An empty queue gives the header only.
    pub fn take_delta(&mut self) -> String {
        let ops = std::mem::take(&mut self.pending);
        encode(&ops)
    }

    /// Pull side: merge a delta from the server or another device. Returns how many ops it
    /// carried. The delta is parsed in full first, so a refused delta leaves the store as it was.
    /// Applied ops are not queued again.
    pub fn apply_delta(&mut self, text: &str) -> Result<usize, DeltaError> {
        let ops = decode(text)?;
        let count = ops.len();
        for op in ops {
            self.clock = self.clock.max(op.register.ts.counter);
            match self.state.get_mut(&op.key) {
                Some(existing) => existing.merge(&op.register),
                None => {
                    self.state.insert(op.key, op.register);
                }
            }
        }
        Ok(count)
    }
}

fn validate_key(key: &str) -> Result<(), DeltaError> {
    if key.is_empty() {
        Err(DeltaError::EmptyKey)
    } else {
        Ok(())
    }
}

fn encode(ops: &[Op]) -> String {
    let mut out = String::from(HEADER);
    out.push('\n');
    for op in ops {
        out.push_str(&format!(
            "put {} {} {} {:016x}\n",
            hex_encode(op.key.as_bytes()),
            op.register.ts.counter,
            hex_encode(op.register.ts.actor.as_bytes()),
            op.register.value.to_bits()
        ));
    }
    out
}

fn decode(text: &str) -> Result<Vec<Op>, DeltaError> {
    let mut lines = text.split('\n');
    if lines.next() != Some(HEADER) {
        return Err(DeltaError::Header);
    }
    let mut ops = Vec::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        let fields: Vec<&str> = line.split(' ').collect();
        let [verb, key, counter, actor, bits] = fields.as_slice() else {
            return Err(DeltaError::Malformed("expected five fields per line"));
        };
        if *verb != "put" {
            return Err(DeltaError::Malformed("unknown verb"));
        }
        let key = hex_decode(key)?;
        validate_key(&key)?;
        let actor = hex_decode(actor)?;
        if actor.is_empty() {
            return Err(DeltaError::EmptyActor);
        }
        let counter: u64 = counter
            .parse()
            .map_err(|_| DeltaError::Malformed("counter is not an integer"))?;
        if bits.len() != 16 {
            return Err(DeltaError::Malformed("value must be 16 hex digits"));
        }
        let raw =
            u64::from_str_radix(bits, 16).map_err(|_| DeltaError::Malformed("value is not hex"))?;
        let value = f64::from_bits(raw);
        if !value.is_finite() {
            return Err(DeltaError::NonFinite);
        }
        ops.push(Op {
            key,
            register: LwwRegister::new(value, LwwTimestamp::new(counter, actor)),
        });
    }
    Ok(ops)
}

fn hex_encode(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn hex_decode(text: &str) -> Result<String, DeltaError> {
    if !text.len().is_multiple_of(2) {
        return Err(DeltaError::Malformed("hex field has odd length"));
    }
    let mut bytes = Vec::with_capacity(text.len() / 2);
    for pair in text.as_bytes().chunks(2) {
        let s = std::str::from_utf8(pair).map_err(|_| DeltaError::Malformed("hex not ascii"))?;
        let b =
            u8::from_str_radix(s, 16).map_err(|_| DeltaError::Malformed("hex field not hex"))?;
        bytes.push(b);
    }
    String::from_utf8(bytes).map_err(|_| DeltaError::Malformed("hex field not utf-8"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Exchange every pending op both ways, as a sync would.
    fn exchange(a: &mut EdgeQuantities, b: &mut EdgeQuantities) {
        let da = a.take_delta();
        let db = b.take_delta();
        b.apply_delta(&da).expect("apply a->b");
        a.apply_delta(&db).expect("apply b->a");
    }

    #[test]
    fn a_pushed_override_arrives_with_its_exact_value() {
        let mut a = EdgeQuantities::new("device-a");
        let mut b = EdgeQuantities::new("device-b");
        a.set("wall-1", 0.1 + 0.2).unwrap();
        let delta = a.take_delta();
        assert_eq!(b.apply_delta(&delta).unwrap(), 1);
        assert_eq!(b.get("wall-1"), Some(0.1 + 0.2));
        assert_eq!(a.pending_len(), 0);
    }

    #[test]
    fn applied_ops_are_not_queued_again() {
        let mut a = EdgeQuantities::new("a");
        let mut b = EdgeQuantities::new("b");
        a.set("x", 1.0).unwrap();
        b.apply_delta(&a.take_delta()).unwrap();
        assert_eq!(b.pending_len(), 0);
        assert_eq!(b.take_delta(), "tpt-delta v1\n");
    }

    #[test]
    fn concurrent_edits_to_one_quantity_converge_to_the_same_value() {
        // Both devices edit wall-1 offline with the same counter. The actor tie-break decides.
        let mut a = EdgeQuantities::new("a");
        let mut b = EdgeQuantities::new("b");
        a.set("wall-1", 10.0).unwrap();
        b.set("wall-1", 20.0).unwrap();
        exchange(&mut a, &mut b);
        assert_eq!(a.get("wall-1"), Some(20.0), "actor b wins the tie");
        assert_eq!(b.get("wall-1"), Some(20.0));
        assert_eq!(a.snapshot(), b.snapshot());
    }

    #[test]
    fn merge_order_does_not_change_the_result() {
        let mut a = EdgeQuantities::new("a");
        let mut b = EdgeQuantities::new("b");
        let mut c = EdgeQuantities::new("c");
        a.set("k", 1.0).unwrap();
        b.set("k", 2.0).unwrap();
        c.set("k", 3.0).unwrap();
        let (da, db, dc) = (a.take_delta(), b.take_delta(), c.take_delta());
        // Apply in two different orders on two fresh stores.
        let mut x = EdgeQuantities::new("x");
        for d in [&da, &db, &dc] {
            x.apply_delta(d).unwrap();
        }
        let mut y = EdgeQuantities::new("y");
        for d in [&dc, &da, &db] {
            y.apply_delta(d).unwrap();
        }
        assert_eq!(x.snapshot(), y.snapshot());
        assert_eq!(x.get("k"), Some(3.0), "actor c wins the tie");
    }

    #[test]
    fn a_later_counter_beats_an_earlier_one_from_another_device() {
        let mut a = EdgeQuantities::new("a");
        let mut b = EdgeQuantities::new("b");
        a.set("x", 1.0).unwrap();
        exchange(&mut a, &mut b);
        // b has seen counter 1, so its next write is counter 2 and outranks a's first write.
        b.set("x", 2.0).unwrap();
        exchange(&mut a, &mut b);
        assert_eq!(a.get("x"), Some(2.0));
        assert_eq!(b.get("x"), Some(2.0));
    }

    #[test]
    fn delivering_the_same_delta_twice_changes_nothing() {
        let mut a = EdgeQuantities::new("a");
        let mut b = EdgeQuantities::new("b");
        a.set("x", 5.0).unwrap();
        let d = a.take_delta();
        b.apply_delta(&d).unwrap();
        let once = b.snapshot();
        b.apply_delta(&d).unwrap();
        assert_eq!(b.snapshot(), once);
    }

    #[test]
    fn three_devices_editing_offline_converge() {
        let mut devices: Vec<EdgeQuantities> = ["a", "b", "c"]
            .iter()
            .map(|n| EdgeQuantities::new(*n))
            .collect();
        devices[0].set("wall", 1.0).unwrap();
        devices[1].set("wall", 2.0).unwrap();
        devices[1].set("slab", 9.0).unwrap();
        devices[2].set("wall", 3.0).unwrap();
        devices[2].set("door", 4.0).unwrap();
        let deltas: Vec<String> = devices.iter_mut().map(|d| d.take_delta()).collect();
        // Each device receives every other device's delta, in a different order.
        for (i, device) in devices.iter_mut().enumerate() {
            for j in (0..3).rev() {
                if i != j {
                    device.apply_delta(&deltas[j]).unwrap();
                }
            }
        }
        assert_eq!(devices[0].snapshot(), devices[1].snapshot());
        assert_eq!(devices[1].snapshot(), devices[2].snapshot());
        assert_eq!(devices[0].get("wall"), Some(3.0));
        assert_eq!(devices[0].get("slab"), Some(9.0));
        assert_eq!(devices[0].get("door"), Some(4.0));
    }

    #[test]
    fn a_refused_delta_applies_nothing() {
        let mut a = EdgeQuantities::new("a");
        a.set("keep", 1.0).unwrap();
        let good = a.take_delta();
        let mut b = EdgeQuantities::new("b");
        // The second line is malformed, so the first must not be applied either.
        let bad = format!("{good}put zz 1 6162 3ff0000000000000\n");
        assert!(b.apply_delta(&bad).is_err());
        assert!(b.snapshot().is_empty());
    }

    #[test]
    fn malformed_deltas_are_refused() {
        let mut s = EdgeQuantities::new("s");
        assert_eq!(s.apply_delta("wrong header\n"), Err(DeltaError::Header));
        assert_eq!(s.apply_delta(""), Err(DeltaError::Header));
        assert!(matches!(
            s.apply_delta("tpt-delta v1\nput 78 1 6162\n"),
            Err(DeltaError::Malformed(_))
        ));
        assert!(matches!(
            s.apply_delta("tpt-delta v1\nget 78 1 6162 3ff0000000000000\n"),
            Err(DeltaError::Malformed(_))
        ));
        assert!(matches!(
            s.apply_delta("tpt-delta v1\nput 78 1 6162 3ff000000000000\n"),
            Err(DeltaError::Malformed(_))
        ));
        assert!(matches!(
            s.apply_delta("tpt-delta v1\nput 78 x 6162 3ff0000000000000\n"),
            Err(DeltaError::Malformed(_))
        ));
        assert!(matches!(
            s.apply_delta("tpt-delta v1\nput 7 1 6162 3ff0000000000000\n"),
            Err(DeltaError::Malformed(_))
        ));
        assert_eq!(
            s.apply_delta("tpt-delta v1\nput 78 1 6162 7ff8000000000000\n"),
            Err(DeltaError::NonFinite)
        );
        assert_eq!(
            s.apply_delta("tpt-delta v1\nput 78 1 zz 3ff0000000000000\n"),
            Err(DeltaError::Malformed("hex field not hex"))
        );
        assert_eq!(
            s.apply_delta("tpt-delta v1\nput 78 1 - 3ff0000000000000\n"),
            Err(DeltaError::Malformed("hex field has odd length"))
        );
        assert_eq!(
            s.apply_delta("tpt-delta v1\nput  1 6162 3ff0000000000000\n"),
            Err(DeltaError::EmptyKey)
        );
        assert_eq!(
            s.apply_delta("tpt-delta v1\nput 78 1  3ff0000000000000\n"),
            Err(DeltaError::EmptyActor)
        );
        assert_eq!(
            s.apply_delta("tpt-delta v1\nput 78 1 6162\n"),
            Err(DeltaError::Malformed("expected five fields per line"))
        );
        assert!(s.snapshot().is_empty());
    }

    #[test]
    fn local_writes_reject_bad_input() {
        let mut a = EdgeQuantities::new("a");
        assert_eq!(a.set("", 1.0), Err(DeltaError::EmptyKey));
        assert_eq!(a.set("x", f64::NAN), Err(DeltaError::NonFinite));
        assert_eq!(a.set("x", f64::INFINITY), Err(DeltaError::NonFinite));
        assert_eq!(a.pending_len(), 0);
    }

    #[test]
    fn unicode_ids_round_trip() {
        let mut a = EdgeQuantities::new("tēst-δ");
        let mut b = EdgeQuantities::new("b");
        a.set("Wand-Ä/1", 2.5).unwrap();
        b.apply_delta(&a.take_delta()).unwrap();
        assert_eq!(b.get("Wand-Ä/1"), Some(2.5));
    }
}
