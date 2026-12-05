use laravel::prelude::Enum;
use serde::{Deserialize, Serialize};

use crate::support::search::normalize;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum PersonView {
    #[default]
    All,
    Assignable,
    Internal,
    External,
    Trash,
}

/// The name first, so a match at the start of the text is a match on the name.
pub fn search_text(name: &str, rest: [Option<&str>; 4]) -> String {
    let rest: Vec<String> = rest.into_iter().flatten().map(normalize).collect();

    format!("{}\n{}", normalize(name.trim()), rest.join(" "))
}
