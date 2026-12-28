use prost_reflect::{DynamicMessage, Kind, ReflectMessage, SerializeOptions, Value as Proto};
use serde_json::{json, Map, Value};
use tonic::Status;

pub(super) fn json(message: &DynamicMessage, vocabulary: bool) -> Result<Value, Status> {
    if vocabulary {
        return message
            .serialize_with_options(
                serde_json::value::Serializer,
                &SerializeOptions::new().skip_default_fields(false),
            )
            .map_err(|_| Status::internal("invalid vocabulary response"));
    }
    Ok(object(message, 0))
}

// Studio's wire shape predates canonical proto JSON. Preserve byte buffers, nested
// durations and unknown Any payloads, including on otherwise readable entities.
fn object(message: &DynamicMessage, depth: u8) -> Value {
    let descriptor = message.descriptor();
    if descriptor.full_name() == "trogonatlas.decision.v1alpha1.RetainedContent" {
        // Studio validates the canonical base64 encoding before offering a download.
        return serde_json::to_value(message).unwrap_or(Value::Null);
    }
    if depth < 20 && descriptor.full_name() == "google.protobuf.Any" {
        if let Some(decoded) = annotation(message, depth) {
            return decoded;
        }
    }
    let mut result = Map::new();
    for (field, value) in message.fields() {
        result.insert(
            field.json_name().to_owned(),
            field_json(&field.kind(), value, depth),
        );
    }
    Value::Object(result)
}

fn field_json(kind: &Kind, value: &Proto, depth: u8) -> Value {
    match value {
        Proto::Bool(v) => Value::Bool(*v),
        Proto::I32(v) => Value::from(*v),
        Proto::U32(v) => Value::from(*v),
        Proto::I64(v) => Value::String(v.to_string()),
        Proto::U64(v) => Value::String(v.to_string()),
        Proto::F32(v) => Value::from(*v),
        Proto::F64(v) => Value::from(*v),
        Proto::String(v) => Value::String(v.clone()),
        Proto::EnumNumber(n) => kind
            .as_enum()
            .and_then(|e| e.get_value(*n))
            .map_or_else(|| Value::from(*n), |e| Value::String(e.name().to_owned())),
        Proto::Bytes(v) => json!({"type":"Buffer", "data":v.as_ref()}),
        Proto::Message(v) => object(v, depth),
        Proto::List(items) => items.iter().map(|v| field_json(kind, v, depth)).collect(),
        Proto::Map(entries) => {
            let Some(entry) = kind.as_message() else {
                return Value::Null;
            };
            let ty = entry.map_entry_value_field().kind();
            Value::Object(
                entries
                    .iter()
                    .filter_map(|(k, v)| Some((k.as_str()?.to_owned(), field_json(&ty, v, depth))))
                    .collect(),
            )
        }
    }
}

fn annotation(message: &DynamicMessage, depth: u8) -> Option<Value> {
    let type_url = message.get_field_by_name("type_url")?;
    let url = type_url.as_str()?;
    let name = url.strip_prefix("type.googleapis.com/")?;
    let descriptor = message
        .descriptor()
        .parent_pool()
        .get_message_by_name(name)?;
    let bytes = message.get_field_by_name("value")?;
    let Ok(payload) = DynamicMessage::decode(descriptor, bytes.as_bytes()?.as_ref()) else {
        return matches!(
            name,
            "trogonatlas.architecture.v1alpha1.AgentAnnotation"
                | "trogonatlas.annotation.v1alpha1.LifecycleAnnotation"
                | "trogonatlas.annotation.v1alpha1.BadgesAnnotation"
                | "trogonatlas.annotation.v1alpha1.ResourceGroupsAnnotation"
                | "trogonatlas.adr.v1alpha1.RecordAnnotation"
        )
        .then(|| json!({"@type":url, "@decodeError":"Malformed native annotation"}));
    };
    if name == "google.protobuf.Struct" {
        return Some(json!({"@type":url, "value":serde_json::to_value(payload).ok()?}));
    }
    let mut result = object(&payload, depth + 1);
    result["@type"] = Value::String(url.to_owned());
    Some(result)
}
