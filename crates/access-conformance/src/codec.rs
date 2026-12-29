// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Validates JSON against the published schema and writes canonical form.

use serde_json::{Map, Value};

use crate::{NULL, Outcome, Refused, at, b64, ensure, raw, refuse};

/// The access protocol schema.
#[derive(Debug)]
pub struct Schema {
    root: Value,
}

fn items<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    at(value, key).as_array().map_or(&[], Vec::as_slice)
}

fn limit(value: &Value, key: &str) -> Option<u64> {
    at(value, key).as_u64()
}

fn within(schema: &Value, name: &str, length: u64) -> Outcome<()> {
    let low = limit(schema, &format!("min{name}")).unwrap_or(0);
    let high = limit(schema, &format!("max{name}")).unwrap_or(u64::MAX);
    ensure(
        (low..=high).contains(&length),
        "length outside schema bounds",
    )
}

impl Schema {
    pub(crate) fn parse(text: &str) -> Self {
        Self {
            root: serde_json::from_str(text).unwrap_or(Value::Null),
        }
    }

    /// Registry stored beside the message types.
    #[must_use]
    pub fn registry(&self, key: &str) -> &Value {
        at(at(&self.root, "x-quantlinks"), key)
    }

    /// One published limit.
    pub fn limit(&self, key: &str) -> Outcome<u64> {
        crate::num(self.registry("limits"), key)
    }

    fn resolve<'a>(&'a self, schema: &'a Value) -> &'a Value {
        at(schema, "$ref")
            .as_str()
            .and_then(|r| r.strip_prefix("#/$defs/"))
            .map_or(schema, |name| at(at(&self.root, "$defs"), name))
    }

    fn definition(&self, kind: &str) -> Outcome<&Value> {
        let found = at(at(&self.root, "$defs"), kind);
        ensure(!found.is_null(), "unknown schema type")?;
        Ok(found)
    }

    /// Canonical encoding of `value` as the named type.
    pub fn encode(&self, kind: &str, value: &Value) -> Outcome<String> {
        self.write(self.definition(kind)?, value)
    }

    /// Canonical encoding that must equal the received bytes.
    pub(crate) fn exact(&self, kind: &str, bytes: &[u8]) -> Outcome<Value> {
        let value = self.decode(kind, bytes)?;
        ensure(
            self.encode(kind, &value)?.as_bytes() == bytes,
            "non-canonical encoding",
        )?;
        Ok(value)
    }

    /// Parses and normalizes a received message.
    pub fn decode(&self, kind: &str, bytes: &[u8]) -> Outcome<Value> {
        self.normalize(kind, &serde_json::from_slice(bytes)?)
    }

    /// Normalizes a value, filling in defaults.
    pub fn normalize(&self, kind: &str, value: &Value) -> Outcome<Value> {
        Ok(serde_json::from_str(&self.encode(kind, value)?)?)
    }

    /// The encoded values of every field but the last, for tuple signatures.
    pub(crate) fn fields(&self, kind: &str, value: &Value, skip: usize) -> Outcome<Vec<String>> {
        let def = self.definition(kind)?;
        let order = items(def, "x-order");
        order[..order.len().saturating_sub(skip)]
            .iter()
            .map(|name| {
                let name = name.as_str().unwrap_or_default();
                let field = at(value, name);
                if field.is_null() {
                    Ok("null".to_owned())
                } else {
                    self.write(at(at(def, "properties"), name), field)
                }
            })
            .collect()
    }

    fn write(&self, schema: &Value, value: &Value) -> Outcome<String> {
        let schema = self.resolve(schema);
        if schema == &Value::Bool(true) {
            return Ok(value.to_string());
        }
        ensure(schema.is_object(), "value not allowed")?;
        if let Some(constant) = schema.get("const") {
            ensure(constant == value, "unexpected constant")?;
            return Ok(value.to_string());
        }
        if let Some(choices) = schema.get("enum").and_then(Value::as_array) {
            ensure(choices.contains(value), "unknown enumeration value")?;
            return Ok(value.to_string());
        }
        for union in ["oneOf", "anyOf"] {
            if let Some(choices) = schema.get(union).and_then(Value::as_array) {
                return choices
                    .iter()
                    .find_map(|choice| self.write(choice, value).ok())
                    .ok_or_else(|| Refused("no matching variant".into()));
            }
        }
        let types: Vec<&str> = match at(schema, "type") {
            Value::String(one) => vec![one],
            Value::Array(many) => many.iter().filter_map(Value::as_str).collect(),
            _ => return Ok(value.to_string()),
        };
        let name = match value {
            Value::Null => "null",
            Value::Bool(_) => "boolean",
            Value::Number(n) if !n.is_f64() => "integer",
            Value::Number(_) => "number",
            Value::String(_) => "string",
            Value::Array(_) if at(schema, "contentEncoding") == "base64url" => "string",
            Value::Array(_) => "array",
            Value::Object(_) => "object",
        };
        ensure(
            types.contains(&name) || (name == "integer" && types.contains(&"number")),
            "unexpected type",
        )?;
        match value {
            Value::Null | Value::Bool(_) => Ok(value.to_string()),
            Value::Number(n) => {
                if let Some(low) = at(schema, "minimum").as_i64() {
                    ensure(n.as_i64().is_none_or(|v| v >= low), "below minimum")?;
                }
                if let Some(high) = limit(schema, "maximum") {
                    ensure(n.as_u64().is_none_or(|v| v <= high), "above maximum")?;
                }
                Ok(n.to_string())
            }
            _ if at(schema, "contentEncoding") == "base64url" => {
                let encoded = b64(&raw(value)?);
                within(schema, "Length", encoded.len() as u64)?;
                Ok(format!("\"{encoded}\""))
            }
            Value::String(s) => {
                within(schema, "Length", s.chars().count() as u64)?;
                Ok(value.to_string())
            }
            Value::Array(list) => self.array(schema, list),
            Value::Object(map) => self.object(schema, map),
        }
    }

    fn array(&self, schema: &Value, list: &[Value]) -> Outcome<String> {
        within(schema, "Items", list.len() as u64)?;
        let prefix = items(schema, "prefixItems");
        let mut parts = Vec::with_capacity(list.len());
        for (index, item) in list.iter().enumerate() {
            let inner = prefix.get(index).unwrap_or_else(|| at(schema, "items"));
            parts.push(if inner == &NULL {
                item.to_string()
            } else {
                self.write(inner, item)?
            });
        }
        if at(schema, "uniqueItems") == true {
            let mut sorted: Vec<(Value, String)> = list.iter().cloned().zip(parts).collect();
            sorted.sort_by(|a, b| a.0.as_str().cmp(&b.0.as_str()));
            sorted.dedup_by(|a, b| a.1 == b.1);
            parts = sorted.into_iter().map(|(_, p)| p).collect();
        }
        Ok(format!("[{}]", parts.join(",")))
    }

    fn nullable(&self, schema: &Value) -> bool {
        self.write(schema, &NULL).is_ok()
    }

    fn object(&self, schema: &Value, map: &Map<String, Value>) -> Outcome<String> {
        let mut out = Vec::new();
        let Some(properties) = at(schema, "properties").as_object() else {
            let inner = at(schema, "additionalProperties");
            for (key, value) in map {
                let encoded = if inner.is_null() {
                    value.to_string()
                } else {
                    self.write(inner, value)?
                };
                out.push(format!("{}:{encoded}", Value::from(key.as_str())));
            }
            return Ok(format!("{{{}}}", out.join(",")));
        };
        if at(schema, "additionalProperties") == false {
            ensure(
                map.keys().all(|k| properties.contains_key(k)),
                "unknown field",
            )?;
        }
        let required = items(schema, "required");
        for field in items(schema, "x-order") {
            let name = field.as_str().unwrap_or_default();
            let property = properties.get(name).unwrap_or(&NULL);
            let key = field.to_string();
            let given = map.get(name);
            if !required.contains(field) {
                // Omitted when it holds its empty value.
                match given {
                    None | Some(Value::Null) => {}
                    Some(Value::Bool(false)) if at(property, "type") == "boolean" => {}
                    Some(Value::Object(m)) if m.is_empty() => {}
                    Some(v) => out.push(format!("{key}:{}", self.write(property, v)?)),
                }
                continue;
            }
            let encoded = match (given, property.get("default")) {
                (Some(v), _) => self.write(property, v)?,
                (None, Some(default)) => self.write(property, default)?,
                (None, None) if property != &Value::Bool(true) && self.nullable(property) => {
                    "null".to_owned()
                }
                (None, None) => return refuse(&format!("missing field {name}")),
            };
            out.push(format!("{key}:{encoded}"));
        }
        Ok(format!("{{{}}}", out.join(",")))
    }
}
