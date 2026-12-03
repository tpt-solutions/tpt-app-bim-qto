// SPDX-License-Identifier: MIT OR Apache-2.0
//! Quantity payloads (spec §7, §11).
//!
//! Hand-written `nanojson` impls, because derive is off (ADR 0011). Each payload
//! carries a unit and provenance. None carries money, rates or currency (spec §1).

use nanojson::{Deserialize, ParseError, Parser, Serialize, SerializeError, Serializer, Write};

/// Trace from a quantity back to the measurement and rule that produced it.
#[derive(Debug, Clone, PartialEq)]
pub struct Provenance {
    pub measurement_id: String,
    pub rule_id: String,
    pub computed_at: String,
}

/// One quantity row, as returned by the takeoff results API.
#[derive(Debug, Clone, PartialEq)]
pub struct QuantityResponse {
    pub id: String,
    pub element_id: String,
    pub classification: String,
    pub quantity: f64,
    pub unit: String,
    pub provenance: Provenance,
}

impl Serialize for Provenance {
    fn serialize<W: Write>(&self, ser: &mut Serializer<W>) -> Result<(), SerializeError<W::Error>> {
        ser.object_begin()?;
        ser.member("measurement_id")?;
        self.measurement_id.serialize(ser)?;
        ser.member("rule_id")?;
        self.rule_id.serialize(ser)?;
        ser.member("computed_at")?;
        self.computed_at.serialize(ser)?;
        ser.object_end()
    }
}

impl Serialize for QuantityResponse {
    fn serialize<W: Write>(&self, ser: &mut Serializer<W>) -> Result<(), SerializeError<W::Error>> {
        ser.object_begin()?;
        ser.member("id")?;
        self.id.serialize(ser)?;
        ser.member("element_id")?;
        self.element_id.serialize(ser)?;
        ser.member("classification")?;
        self.classification.serialize(ser)?;
        ser.member("quantity")?;
        self.quantity.serialize(ser)?;
        ser.member("unit")?;
        self.unit.serialize(ser)?;
        ser.member("provenance")?;
        self.provenance.serialize(ser)?;
        ser.object_end()
    }
}

impl<'src> Deserialize<'src> for Provenance {
    fn deserialize<'buf>(parser: &mut Parser<'src, 'buf>) -> Result<Self, ParseError> {
        let (mut measurement_id, mut rule_id, mut computed_at) = (None, None, None);
        parser.object_begin()?;
        while let Some(key) = parser.member()? {
            match key {
                "measurement_id" => measurement_id = Some(String::deserialize(parser)?),
                "rule_id" => rule_id = Some(String::deserialize(parser)?),
                "computed_at" => computed_at = Some(String::deserialize(parser)?),
                _ => return Err(parser.unknown_field()),
            }
        }
        parser.object_end()?;
        Ok(Provenance {
            measurement_id: measurement_id.ok_or_else(|| parser.unknown_field())?,
            rule_id: rule_id.ok_or_else(|| parser.unknown_field())?,
            computed_at: computed_at.ok_or_else(|| parser.unknown_field())?,
        })
    }
}

impl<'src> Deserialize<'src> for QuantityResponse {
    fn deserialize<'buf>(parser: &mut Parser<'src, 'buf>) -> Result<Self, ParseError> {
        let (mut id, mut element_id, mut classification) = (None, None, None);
        let (mut quantity, mut unit, mut provenance) = (None, None, None);
        parser.object_begin()?;
        while let Some(key) = parser.member()? {
            match key {
                "id" => id = Some(String::deserialize(parser)?),
                "element_id" => element_id = Some(String::deserialize(parser)?),
                "classification" => classification = Some(String::deserialize(parser)?),
                "quantity" => quantity = Some(f64::deserialize(parser)?),
                "unit" => unit = Some(String::deserialize(parser)?),
                "provenance" => provenance = Some(Provenance::deserialize(parser)?),
                _ => return Err(parser.unknown_field()),
            }
        }
        parser.object_end()?;
        Ok(QuantityResponse {
            id: id.ok_or_else(|| parser.unknown_field())?,
            element_id: element_id.ok_or_else(|| parser.unknown_field())?,
            classification: classification.ok_or_else(|| parser.unknown_field())?,
            quantity: quantity.ok_or_else(|| parser.unknown_field())?,
            unit: unit.ok_or_else(|| parser.unknown_field())?,
            provenance: provenance.ok_or_else(|| parser.unknown_field())?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> QuantityResponse {
        QuantityResponse {
            id: "q-1".to_owned(),
            element_id: "wall-001".to_owned(),
            classification: "NRM2:2.3.1".to_owned(),
            quantity: 45.6,
            unit: "m2".to_owned(),
            provenance: Provenance {
                measurement_id: "meas-789".to_owned(),
                rule_id: "rule-001".to_owned(),
                computed_at: "2026-12-03T00:00:00Z".to_owned(),
            },
        }
    }

    #[test]
    fn quantity_round_trips() {
        let q = sample();
        let json = nanojson::stringify(&q).expect("serialize");
        let back: QuantityResponse = nanojson::parse(&json).expect("parse");
        assert_eq!(back, q);
    }

    #[test]
    fn provenance_round_trips() {
        let p = sample().provenance;
        let json = nanojson::stringify(&p).expect("serialize");
        let back: Provenance = nanojson::parse(&json).expect("parse");
        assert_eq!(back, p);
    }

    #[test]
    fn payload_is_free_of_boundary_terms() {
        // Spec §1 and todo.md Boundary checks: no currency, rate or price keys, ever.
        let json = nanojson::stringify(&sample()).expect("serialize");
        // boundary-allow: this test asserts the words are absent.
        for banned in ["currency", "rate", "price", "cost", "amount", "money"] {
            // boundary-allow
            assert!(
                !json.contains(&format!("\"{banned}\"")),
                "found {banned} in {json}"
            );
        }
    }

    #[test]
    fn unknown_field_is_rejected() {
        let bad = r#"{"id":"q","element_id":"e","classification":"c","quantity":1.0,"unit":"m2","provenance":{"measurement_id":"m","rule_id":"r","computed_at":"t"},"rate":9}"#; // boundary-allow
        assert!(nanojson::parse::<QuantityResponse>(bad).is_err());
    }

    #[test]
    fn missing_field_is_rejected() {
        let bad = r#"{"id":"q","element_id":"e","classification":"c","unit":"m2","provenance":{"measurement_id":"m","rule_id":"r","computed_at":"t"}}"#;
        assert!(nanojson::parse::<QuantityResponse>(bad).is_err());
    }
}
