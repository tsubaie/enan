use std::borrow::Cow;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};

/// A calendar day as JSON has it. `schemars` does not know the framework's own types.
pub struct Day;

impl JsonSchema for Day {
    fn inline_schema() -> bool {
        true
    }

    fn schema_name() -> Cow<'static, str> {
        "Day".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({ "type": "string", "format": "date" })
    }
}

/// A moment in UTC as JSON has it.
pub struct Moment;

impl JsonSchema for Moment {
    fn inline_schema() -> bool {
        true
    }

    fn schema_name() -> Cow<'static, str> {
        "Moment".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({ "type": "string", "format": "date-time" })
    }
}

/// A page of a list, as the framework's `Paginator` writes it.
#[derive(JsonSchema)]
#[schemars(rename = "PageOf{T}")]
#[expect(dead_code, reason = "names the shape for the API's document")]
pub struct Page<T> {
    current_page: u64,
    data: Vec<T>,
    first_page_url: String,
    /// The position of the page's first row, from 1. Nothing on an empty page.
    from: Option<u64>,
    last_page: u64,
    last_page_url: String,
    links: Vec<PageLink>,
    next_page_url: Option<String>,
    path: String,
    per_page: u64,
    prev_page_url: Option<String>,
    to: Option<u64>,
    total: u64,
}

#[derive(JsonSchema)]
#[expect(dead_code, reason = "names the shape for the API's document")]
struct PageLink {
    url: Option<String>,
    label: String,
    page: Option<u64>,
    active: bool,
}
