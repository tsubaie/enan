use rmcp::model::JsonObject;
use serde_json::{Map, Value, json};

pub const SCHEMA_2020_12: &str = "https://json-schema.org/draft/2020-12/schema";

pub fn object_schema(properties: Vec<(&str, Value)>, required: &[&str]) -> JsonObject {
    let mut props = Map::new();
    for (k, mut v) in properties {
        if k == "request_id" {
            v["pattern"] =
                json!("^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-4[0-9a-fA-F]{3}-[89aAbB][0-9a-fA-F]{3}-[0-9a-fA-F]{12}$");
        }
        props.insert(k.to_owned(), v);
    }

    let mut root = Map::new();
    root.insert("$schema".to_owned(), json!(SCHEMA_2020_12));
    root.insert("type".to_owned(), json!("object"));
    root.insert("additionalProperties".to_owned(), json!(false));
    root.insert("properties".to_owned(), Value::Object(props));
    if !required.is_empty() {
        root.insert("required".to_owned(), json!(required));
    }
    root
}

pub fn nested_object(properties: Vec<(&str, Value)>, required: &[&str]) -> Value {
    let mut props = Map::new();
    for (k, v) in properties {
        props.insert(k.to_owned(), v);
    }
    let mut map = Map::new();
    map.insert("type".to_owned(), json!("object"));
    map.insert("additionalProperties".to_owned(), json!(false));
    map.insert("properties".to_owned(), Value::Object(props));
    if !required.is_empty() {
        map.insert("required".to_owned(), json!(required));
    }
    Value::Object(map)
}

pub fn patch_object(properties: Vec<(&str, Value)>) -> Value {
    let mut props = Map::new();
    for (k, v) in properties {
        props.insert(k.to_owned(), v);
    }
    let mut map = Map::new();
    map.insert("type".to_owned(), json!("object"));
    map.insert("additionalProperties".to_owned(), json!(false));
    map.insert("minProperties".to_owned(), json!(1));
    map.insert("properties".to_owned(), Value::Object(props));
    Value::Object(map)
}

pub fn nullable(inner: Value) -> Value {
    json!({ "anyOf": [inner, { "type": "null" }] })
}

pub fn one_of(variants: Vec<Value>) -> JsonObject {
    let mut root = Map::new();
    root.insert("$schema".to_owned(), json!(SCHEMA_2020_12));
    root.insert("type".to_owned(), json!("object"));
    root.insert("oneOf".to_owned(), Value::Array(variants));
    root
}

pub fn uuid_s() -> Value {
    json!({ "type": "string", "format": "uuid" })
}

pub fn str_s(min: Option<usize>, max: Option<usize>) -> Value {
    let mut map = Map::new();
    map.insert("type".to_owned(), json!("string"));
    if let Some(m) = min {
        map.insert("minLength".to_owned(), json!(m));
    }
    if let Some(m) = max {
        map.insert("maxLength".to_owned(), json!(m));
    }
    Value::Object(map)
}

pub fn title_s() -> Value {
    str_s(Some(1), Some(500))
}

pub fn text_s() -> Value {
    str_s(None, Some(50_000))
}

pub fn date_s() -> Value {
    json!({ "type": "string", "format": "date", "pattern": "^\\d{4}-\\d{2}-\\d{2}$" })
}

pub fn time_s() -> Value {
    json!({ "type": "string", "format": "date-time" })
}

pub fn dec_s() -> Value {
    json!({ "type": "string", "pattern": "^-?\\d+(\\.\\d+)?$" })
}

pub fn int_s(min: Option<i64>, max: Option<i64>) -> Value {
    let mut map = Map::new();
    map.insert("type".to_owned(), json!("integer"));
    if let Some(m) = min {
        map.insert("minimum".to_owned(), json!(m));
    }
    if let Some(m) = max {
        map.insert("maximum".to_owned(), json!(m));
    }
    Value::Object(map)
}

pub fn num_s() -> Value {
    json!({ "type": "number" })
}

pub fn bool_s() -> Value {
    json!({ "type": "boolean" })
}

pub fn enum_s(values: &[&str]) -> Value {
    json!({ "type": "string", "enum": values })
}

pub fn array_s(item: Value, min: Option<usize>, max: Option<usize>) -> Value {
    let mut map = Map::new();
    map.insert("type".to_owned(), json!("array"));
    map.insert("items".to_owned(), item);
    if let Some(m) = min {
        map.insert("minItems".to_owned(), json!(m));
    }
    if let Some(m) = max {
        map.insert("maxItems".to_owned(), json!(m));
    }
    Value::Object(map)
}

pub fn tags_s(max_items: usize) -> Value {
    array_s(str_s(Some(1), Some(50)), None, Some(max_items))
}

pub fn ids_s(min: usize, max: usize) -> Value {
    let mut map = Map::new();
    map.insert("type".to_owned(), json!("array"));
    map.insert("items".to_owned(), uuid_s());
    map.insert("uniqueItems".to_owned(), json!(true));
    map.insert("minItems".to_owned(), json!(min));
    map.insert("maxItems".to_owned(), json!(max));
    Value::Object(map)
}

pub fn page_props() -> Vec<(&'static str, Value)> {
    vec![
        ("cursor", str_s(Some(1), Some(4096))),
        ("limit", int_s(Some(1), Some(50))),
    ]
}

pub fn choice_s() -> Value {
    nested_object(vec![("id", uuid_s()), ("name", str_s(None, None))], &["id", "name"])
}

pub fn link_s() -> Value {
    nested_object(vec![("id", uuid_s()), ("title", str_s(None, None))], &["id", "title"])
}

pub fn page_of_val(item: Value) -> Value {
    nested_object(
        vec![
            ("items", array_s(item, None, None)),
            ("next_cursor", nullable(str_s(None, None))),
        ],
        &["items", "next_cursor"],
    )
}

pub fn page_of_schema(item: Value) -> JsonObject {
    object_schema(
        vec![
            ("items", array_s(item, None, None)),
            ("next_cursor", nullable(str_s(None, None))),
        ],
        &["items", "next_cursor"],
    )
}

pub fn list_schema(item: Value, views: &[&str]) -> JsonObject {
    let count_props: Vec<(&str, Value)> = views.iter().map(|v| (*v, int_s(Some(0), None))).collect();
    object_schema(
        vec![
            ("items", array_s(item, None, None)),
            ("next_cursor", nullable(str_s(None, None))),
            ("counts", nested_object(count_props, views)),
        ],
        &["items", "next_cursor", "counts"],
    )
}

pub fn ack_schema() -> JsonObject {
    object_schema(
        vec![("request_id", uuid_s()), ("ok", json!({ "const": true }))],
        &["request_id", "ok"],
    )
}

pub fn saved_schema() -> JsonObject {
    object_schema(
        vec![
            ("request_id", uuid_s()),
            ("ok", json!({ "const": true })),
            ("id", uuid_s()),
            ("revision", int_s(Some(1), None)),
        ],
        &["request_id", "ok", "id", "revision"],
    )
}

pub fn removed_schema() -> JsonObject {
    object_schema(
        vec![
            ("request_id", uuid_s()),
            ("ok", json!({ "const": true })),
            ("id", uuid_s()),
            ("revision", int_s(Some(1), None)),
            ("op", uuid_s()),
        ],
        &["request_id", "ok", "id", "revision", "op"],
    )
}

pub fn counted_schema() -> JsonObject {
    object_schema(
        vec![
            ("request_id", uuid_s()),
            ("ok", json!({ "const": true })),
            ("affected", int_s(Some(0), None)),
        ],
        &["request_id", "ok", "affected"],
    )
}

pub fn batch_schema() -> JsonObject {
    object_schema(
        vec![
            ("request_id", uuid_s()),
            ("ok", json!({ "const": true })),
            ("affected", int_s(Some(0), None)),
            ("op", uuid_s()),
        ],
        &["request_id", "ok", "affected", "op"],
    )
}

pub fn queued_schema() -> JsonObject {
    object_schema(
        vec![
            ("request_id", uuid_s()),
            ("ok", json!({ "const": true })),
            ("accepted", json!({ "const": true })),
        ],
        &["request_id", "ok", "accepted"],
    )
}

pub fn empty_input_schema() -> JsonObject {
    object_schema(vec![], &[])
}

pub fn page_only_input_schema() -> JsonObject {
    object_schema(page_props(), &[])
}

pub fn mutation_only_input_schema() -> JsonObject {
    object_schema(vec![("request_id", uuid_s())], &["request_id"])
}
