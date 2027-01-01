use laravel::prelude::Enum;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::support::search::normalize;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CommitteeView {
    All,
    #[default]
    Active,
    Archived,
    Trash,
    Overdue,
    Today,
    Open,
    Completed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CommitteeSort {
    Name,
    Status,
    OpenTasks,
    Manual,
}

/// The name first, so a match at the start of the text is a match on the name.
pub fn search_text(name: &str, description: Option<&str>, ownership: Option<&str>) -> String {
    let rest: Vec<String> = [description, ownership].into_iter().flatten().map(normalize).collect();

    format!("{}\n{}", normalize(name.trim()), rest.join(" "))
}
