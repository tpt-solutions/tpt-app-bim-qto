// SPDX-License-Identifier: MIT OR Apache-2.0
//! Request and response bodies for projects and models (spec §7).
//!
//! Hand-written `nanojson` impls, as in `payload.rs` (ADR 0011). Parsing is strict:
//! unknown fields are rejected.

use nanojson::{Deserialize, ParseError, Parser, Serialize, SerializeError, Serializer, Write};

/// `POST /api/v1/projects` body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectCreate {
    pub name: String,
}

/// Project as returned by the API.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectResponse {
    pub id: String,
    pub name: String,
}

/// `GET /api/v1/projects` response.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ProjectList {
    pub items: Vec<ProjectResponse>,
}

impl Serialize for ProjectList {
    fn serialize<W: Write>(&self, ser: &mut Serializer<W>) -> Result<(), SerializeError<W::Error>> {
        ser.object_begin()?;
        ser.member("items")?;
        self.items.serialize(ser)?;
        ser.object_end()
    }
}

/// `POST /api/v1/projects/:pid/models` body. The model itself is fetched from object storage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelCreate {
    pub neutral_model_key: String,
}

/// Model metadata as returned by the API.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelResponse {
    pub id: String,
    pub project_id: String,
    pub name: String,
    pub neutral_model_key: String,
    pub version: u32,
}

/// `GET /api/v1/projects/:pid/models` response.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ModelList {
    pub items: Vec<ModelResponse>,
}

impl Serialize for ProjectCreate {
    fn serialize<W: Write>(&self, ser: &mut Serializer<W>) -> Result<(), SerializeError<W::Error>> {
        ser.object_begin()?;
        ser.member("name")?;
        self.name.serialize(ser)?;
        ser.object_end()
    }
}

impl<'src> Deserialize<'src> for ProjectCreate {
    fn deserialize<'buf>(parser: &mut Parser<'src, 'buf>) -> Result<Self, ParseError> {
        let mut name = None;
        parser.object_begin()?;
        while let Some(key) = parser.member()? {
            match key {
                "name" => name = Some(String::deserialize(parser)?),
                _ => return Err(parser.unknown_field()),
            }
        }
        parser.object_end()?;
        Ok(ProjectCreate {
            name: name.ok_or_else(|| parser.unknown_field())?,
        })
    }
}

impl Serialize for ProjectResponse {
    fn serialize<W: Write>(&self, ser: &mut Serializer<W>) -> Result<(), SerializeError<W::Error>> {
        ser.object_begin()?;
        ser.member("id")?;
        self.id.serialize(ser)?;
        ser.member("name")?;
        self.name.serialize(ser)?;
        ser.object_end()
    }
}

impl<'src> Deserialize<'src> for ProjectResponse {
    fn deserialize<'buf>(parser: &mut Parser<'src, 'buf>) -> Result<Self, ParseError> {
        let (mut id, mut name) = (None, None);
        parser.object_begin()?;
        while let Some(key) = parser.member()? {
            match key {
                "id" => id = Some(String::deserialize(parser)?),
                "name" => name = Some(String::deserialize(parser)?),
                _ => return Err(parser.unknown_field()),
            }
        }
        parser.object_end()?;
        Ok(ProjectResponse {
            id: id.ok_or_else(|| parser.unknown_field())?,
            name: name.ok_or_else(|| parser.unknown_field())?,
        })
    }
}

impl Serialize for ModelCreate {
    fn serialize<W: Write>(&self, ser: &mut Serializer<W>) -> Result<(), SerializeError<W::Error>> {
        ser.object_begin()?;
        ser.member("neutral_model_key")?;
        self.neutral_model_key.serialize(ser)?;
        ser.object_end()
    }
}

impl<'src> Deserialize<'src> for ModelCreate {
    fn deserialize<'buf>(parser: &mut Parser<'src, 'buf>) -> Result<Self, ParseError> {
        let mut key = None;
        parser.object_begin()?;
        while let Some(k) = parser.member()? {
            match k {
                "neutral_model_key" => key = Some(String::deserialize(parser)?),
                _ => return Err(parser.unknown_field()),
            }
        }
        parser.object_end()?;
        Ok(ModelCreate {
            neutral_model_key: key.ok_or_else(|| parser.unknown_field())?,
        })
    }
}

impl Serialize for ModelResponse {
    fn serialize<W: Write>(&self, ser: &mut Serializer<W>) -> Result<(), SerializeError<W::Error>> {
        ser.object_begin()?;
        ser.member("id")?;
        self.id.serialize(ser)?;
        ser.member("project_id")?;
        self.project_id.serialize(ser)?;
        ser.member("name")?;
        self.name.serialize(ser)?;
        ser.member("neutral_model_key")?;
        self.neutral_model_key.serialize(ser)?;
        ser.member("version")?;
        self.version.serialize(ser)?;
        ser.object_end()
    }
}

impl<'src> Deserialize<'src> for ModelResponse {
    fn deserialize<'buf>(parser: &mut Parser<'src, 'buf>) -> Result<Self, ParseError> {
        let (mut id, mut project_id, mut name) = (None, None, None);
        let (mut neutral_model_key, mut version) = (None, None);
        parser.object_begin()?;
        while let Some(key) = parser.member()? {
            match key {
                "id" => id = Some(String::deserialize(parser)?),
                "project_id" => project_id = Some(String::deserialize(parser)?),
                "name" => name = Some(String::deserialize(parser)?),
                "neutral_model_key" => neutral_model_key = Some(String::deserialize(parser)?),
                "version" => version = Some(u32::deserialize(parser)?),
                _ => return Err(parser.unknown_field()),
            }
        }
        parser.object_end()?;
        Ok(ModelResponse {
            id: id.ok_or_else(|| parser.unknown_field())?,
            project_id: project_id.ok_or_else(|| parser.unknown_field())?,
            name: name.ok_or_else(|| parser.unknown_field())?,
            neutral_model_key: neutral_model_key.ok_or_else(|| parser.unknown_field())?,
            version: version.ok_or_else(|| parser.unknown_field())?,
        })
    }
}

impl Serialize for ModelList {
    fn serialize<W: Write>(&self, ser: &mut Serializer<W>) -> Result<(), SerializeError<W::Error>> {
        ser.object_begin()?;
        ser.member("items")?;
        self.items.serialize(ser)?;
        ser.object_end()
    }
}

impl<'src> Deserialize<'src> for ModelList {
    fn deserialize<'buf>(parser: &mut Parser<'src, 'buf>) -> Result<Self, ParseError> {
        let mut items = None;
        parser.object_begin()?;
        while let Some(key) = parser.member()? {
            match key {
                "items" => {
                    let mut list = Vec::new();
                    parser.array_begin()?;
                    while parser.array_item()? {
                        list.push(ModelResponse::deserialize(parser)?);
                    }
                    parser.array_end()?;
                    items = Some(list);
                }
                _ => return Err(parser.unknown_field()),
            }
        }
        parser.object_end()?;
        Ok(ModelList {
            items: items.ok_or_else(|| parser.unknown_field())?,
        })
    }
}

/// `POST /api/v1/projects/:pid/takeoffs/:tid/export` body: `{"format":"csv"}` or `"xlsx"`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportCreate {
    pub format: String,
}

impl Serialize for ExportCreate {
    fn serialize<W: Write>(&self, ser: &mut Serializer<W>) -> Result<(), SerializeError<W::Error>> {
        ser.object_begin()?;
        ser.member("format")?;
        self.format.serialize(ser)?;
        ser.object_end()
    }
}

impl<'src> Deserialize<'src> for ExportCreate {
    fn deserialize<'buf>(parser: &mut Parser<'src, 'buf>) -> Result<Self, ParseError> {
        let mut format = None;
        parser.object_begin()?;
        while let Some(key) = parser.member()? {
            match key {
                "format" => format = Some(String::deserialize(parser)?),
                _ => return Err(parser.unknown_field()),
            }
        }
        parser.object_end()?;
        Ok(ExportCreate {
            format: format.ok_or_else(|| parser.unknown_field())?,
        })
    }
}

/// `POST /api/v1/projects/:pid/takeoffs` body: which model to measure with which rule set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TakeoffCreate {
    pub model_id: String,
    pub rule_set_id: String,
}

impl Serialize for TakeoffCreate {
    fn serialize<W: Write>(&self, ser: &mut Serializer<W>) -> Result<(), SerializeError<W::Error>> {
        ser.object_begin()?;
        ser.member("model_id")?;
        self.model_id.serialize(ser)?;
        ser.member("rule_set_id")?;
        self.rule_set_id.serialize(ser)?;
        ser.object_end()
    }
}

impl<'src> Deserialize<'src> for TakeoffCreate {
    fn deserialize<'buf>(parser: &mut Parser<'src, 'buf>) -> Result<Self, ParseError> {
        let (mut model_id, mut rule_set_id) = (None, None);
        parser.object_begin()?;
        while let Some(key) = parser.member()? {
            match key {
                "model_id" => model_id = Some(String::deserialize(parser)?),
                "rule_set_id" => rule_set_id = Some(String::deserialize(parser)?),
                _ => return Err(parser.unknown_field()),
            }
        }
        parser.object_end()?;
        Ok(TakeoffCreate {
            model_id: model_id.ok_or_else(|| parser.unknown_field())?,
            rule_set_id: rule_set_id.ok_or_else(|| parser.unknown_field())?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model() -> ModelResponse {
        ModelResponse {
            id: "m-1".into(),
            project_id: "p-1".into(),
            name: "Mock project".into(),
            neutral_model_key: "s3://models/p-1/m.json".into(),
            version: 3,
        }
    }

    #[test]
    fn project_create_round_trips() {
        let v = ProjectCreate {
            name: "Site A".into(),
        };
        let json = nanojson::stringify(&v).unwrap();
        assert_eq!(nanojson::parse::<ProjectCreate>(&json).unwrap(), v);
    }

    #[test]
    fn project_response_round_trips() {
        let v = ProjectResponse {
            id: "p-1".into(),
            name: "Site A".into(),
        };
        let json = nanojson::stringify(&v).unwrap();
        assert_eq!(nanojson::parse::<ProjectResponse>(&json).unwrap(), v);
    }

    #[test]
    fn model_create_round_trips_and_rejects_extra_fields() {
        let v = ModelCreate {
            neutral_model_key: "s3://b/k".into(),
        };
        let json = nanojson::stringify(&v).unwrap();
        assert_eq!(nanojson::parse::<ModelCreate>(&json).unwrap(), v);
        assert!(
            nanojson::parse::<ModelCreate>(r#"{"neutral_model_key":"s3://b/k","x":1}"#).is_err()
        );
        assert!(nanojson::parse::<ModelCreate>(r#"{}"#).is_err());
    }

    #[test]
    fn model_response_round_trips() {
        let json = nanojson::stringify(&model()).unwrap();
        assert_eq!(nanojson::parse::<ModelResponse>(&json).unwrap(), model());
    }

    #[test]
    fn model_list_round_trips_including_empty() {
        let list = ModelList {
            items: vec![model(), model()],
        };
        let json = nanojson::stringify(&list).unwrap();
        assert_eq!(nanojson::parse::<ModelList>(&json).unwrap(), list);
        let empty = ModelList::default();
        let json = nanojson::stringify(&empty).unwrap();
        assert_eq!(json, r#"{"items":[]}"#);
        assert_eq!(nanojson::parse::<ModelList>(&json).unwrap(), empty);
    }
}
