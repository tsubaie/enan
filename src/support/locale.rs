use std::sync::LazyLock;

use laravel::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

static ENGLISH: LazyLock<Value> = LazyLock::new(|| catalog(include_str!("../../resources/lang/en.json")));
static ARABIC: LazyLock<Value> = LazyLock::new(|| catalog(include_str!("../../resources/lang/ar.json")));

/// A language the interface is offered in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Locale {
    #[default]
    En,
    Ar,
}

impl Locale {
    pub const COOKIE: &str = "locale";

    /// The reader's choice from the cookie, else the first supported language the browser asks for.
    pub fn of(request: &Request) -> Self {
        request
            .cookie(Self::COOKIE)
            .and_then(|code| Self::parse(&code))
            .or_else(|| request.header("accept-language").and_then(Self::negotiate))
            .unwrap_or_default()
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Ar => "ar",
        }
    }

    pub fn dir(self) -> &'static str {
        match self {
            Self::En => "ltr",
            Self::Ar => "rtl",
        }
    }

    /// The catalog sections a page needs, in this language.
    pub fn messages(self, sections: &[&str]) -> Value {
        let catalog = match self {
            Self::En => &*ENGLISH,
            Self::Ar => &*ARABIC,
        };

        let picked: Map<String, Value> = sections
            .iter()
            .filter_map(|section| Some(((*section).to_owned(), catalog.get(section)?.clone())))
            .collect();

        Value::Object(picked)
    }

    fn parse(code: &str) -> Option<Self> {
        match code {
            "en" => Some(Self::En),
            "ar" => Some(Self::Ar),
            _ => None,
        }
    }

    fn negotiate(header: &str) -> Option<Self> {
        header
            .split(',')
            .filter_map(|range| range.split(';').next())
            .filter_map(|tag| tag.trim().split('-').next())
            .find_map(|language| Self::parse(&language.to_ascii_lowercase()))
    }
}

fn catalog(json: &str) -> Value {
    serde_json::from_str(json).unwrap_or_default()
}
