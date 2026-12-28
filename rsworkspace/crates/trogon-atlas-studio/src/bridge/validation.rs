use std::collections::HashMap;

use prost_reflect::{Kind, MessageDescriptor};
use serde_json::Value;
use tonic::Status;

use super::{read, routes::QUERIES};
use crate::safe;

pub(crate) fn query(
    family: &str,
    name: &str,
    params: &HashMap<String, String>,
) -> Result<(&'static str, Value), Status> {
    let invalid = || Status::invalid_argument(format!("invalid {family} query request"));
    let (_, _, method) = QUERIES
        .iter()
        .find(|(group, route, _)| *group == family && *route == name)
        .ok_or_else(invalid)?;
    if params.contains_key("asOf") {
        return Err(Status::invalid_argument(
            "historical inspection unavailable",
        ));
    }
    let raw = params
        .get("request")
        .filter(|s| s.len() <= 65_536)
        .ok_or_else(invalid)?;
    let input: Value = serde_json::from_str(raw).map_err(|_| invalid())?;
    let allow_lists = !matches!(family, "catalog" | "responsibility");
    if !valid_message(&read(method)?.input(), &input, allow_lists, 1, &mut 10_000) {
        return Err(invalid());
    }
    match family {
        "decision-log" if !valid_decision(name, &input) => return Err(invalid()),
        "glossary" if name == "usage" => {
            let version = &input["id"]["version"];
            if version.as_str().is_none_or(|v| v.starts_with('0'))
                && version.as_u64().is_none_or(|v| v == 0)
                || input.get("kind").is_none()
                || input["kind"] == 0
                || input["kind"] == "ENTITY_KIND_UNSPECIFIED"
            {
                return Err(invalid());
            }
        }
        _ => {}
    }
    Ok((method, input))
}

pub(crate) fn validate_vocabulary(body: &Value) -> Result<(), Status> {
    if !valid_message(
        &read("exploreVocabularies")?.input(),
        body,
        true,
        1,
        &mut 10_000,
    ) {
        return Err(Status::invalid_argument(
            "invalid vocabulary explorer request",
        ));
    }
    if body["selectedTerms"]
        .as_array()
        .is_some_and(|terms| terms.len() > 256)
    {
        return Err(Status::invalid_argument("select at most 256 terms"));
    }
    Ok(())
}

// Protobuf JSON also accepts nulls, alternate spellings and unknown enum
// numbers. Reject them before they can change the meaning of a browser read.
fn valid_message(
    descriptor: &MessageDescriptor,
    value: &Value,
    allow_lists: bool,
    depth: usize,
    budget: &mut usize,
) -> bool {
    let Some(object) = value.as_object() else {
        return false;
    };
    if *budget == 0 || depth > 32 {
        return false;
    }
    *budget -= 1;
    for oneof in descriptor.oneofs() {
        let count = oneof
            .fields()
            .filter(|f| object.contains_key(f.json_name()))
            .count();
        if count > 1 || (oneof.name() == "selection" && count != 1) {
            return false;
        }
    }
    object.iter().all(|(key, value)| {
        let Some(field) = descriptor.get_field_by_json_name(key) else {
            return false;
        };
        if field.is_map() {
            return false;
        }
        let items = if field.is_list() {
            let Some(items) = value.as_array() else {
                return false;
            };
            if !allow_lists || items.len() > 500 {
                return false;
            }
            items.as_slice()
        } else {
            std::slice::from_ref(value)
        };
        if items.len() > *budget {
            return false;
        }
        *budget -= items.len();
        items.iter().all(|v| match field.kind() {
            Kind::Message(child) => valid_message(&child, v, allow_lists, depth + 1, budget),
            Kind::Enum(e) => {
                v.as_str().is_some_and(|s| e.get_value_by_name(s).is_some())
                    || v.as_i64()
                        .and_then(|n| i32::try_from(n).ok())
                        .is_some_and(|n| e.get_value(n).is_some())
            }
            Kind::String => v.as_str().is_some_and(|s| s.len() <= 16_384),
            Kind::Bool => v.is_boolean(),
            Kind::Uint32 | Kind::Fixed32 => v.as_u64().is_some_and(|n| u32::try_from(n).is_ok()),
            Kind::Int32 | Kind::Sint32 | Kind::Sfixed32 => {
                v.as_i64().is_some_and(|n| i32::try_from(n).is_ok())
            }
            Kind::Uint64 | Kind::Fixed64 => {
                v.as_u64().is_some_and(|n| n <= 9_007_199_254_740_991)
                    || v.as_str()
                        .is_some_and(|s| !s.starts_with('+') && s.parse::<u64>().is_ok())
            }
            Kind::Int64 | Kind::Sint64 | Kind::Sfixed64 => {
                v.as_i64()
                    .is_some_and(|n| n.unsigned_abs() <= 9_007_199_254_740_991)
                    || v.as_str()
                        .is_some_and(|s| !s.starts_with('+') && s.parse::<i64>().is_ok())
            }
            _ => false,
        })
    })
}

fn valid_decision(name: &str, input: &Value) -> bool {
    if name == "logs" {
        return input["namespaces"].as_array().is_none_or(|items| {
            items.len() <= 50 && items.iter().all(|v| v.as_str().is_some_and(safe))
        });
    }
    let text = |key: &str, max: usize| {
        input[key]["value"].as_str().is_some_and(|s| {
            !s.trim().is_empty() && s.len() <= max && !s.chars().any(char::is_control)
        })
    };
    if !input["namespace"].as_str().is_some_and(safe)
        || !text("log", 256)
        || input["log"]["value"]
            .as_str()
            .is_some_and(|s| s.contains(['/', '\\']))
    {
        return false;
    }
    if name == "record" {
        return text("recordId", 128);
    }
    ["decidedFrom", "decidedTo"].iter().all(|key| {
        input.get(*key).is_none_or(|date| {
            date["value"].as_str().is_some_and(|s| {
                s.len() == 10
                    && s.bytes().enumerate().all(|(i, b)| {
                        if i == 4 || i == 7 {
                            b == b'-'
                        } else {
                            b.is_ascii_digit()
                        }
                    })
            })
        })
    }) && input["pageSize"]
        .as_u64()
        .is_none_or(|n| (1..=200).contains(&n))
        && input["pageToken"].as_str().is_none_or(|s| s.len() <= 4096)
}
