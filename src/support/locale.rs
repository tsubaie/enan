use std::sync::LazyLock;

use laravel::context;
use laravel::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::support::settings::AI_ENABLED;

static ENGLISH: LazyLock<Value> = LazyLock::new(|| load(include_str!("../../resources/lang/en.json")));
static ARABIC: LazyLock<Value> = LazyLock::new(|| load(include_str!("../../resources/lang/ar.json")));

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Locale {
    #[default]
    En,
    Ar,
}

impl Locale {
    pub const COOKIE: &str = "locale";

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

    pub fn messages(self, sections: &[&str]) -> Value {
        let live = self.live_catalog();
        let catalog = live.as_ref().unwrap_or_else(|| self.catalog());

        let mut picked: Map<String, Value> = sections
            .iter()
            .filter_map(|section| Some(((*section).to_owned(), catalog.get(section)?.clone())))
            .collect();

        // VOICE-B01, AI-B01: the voice capture sheet lives in AppShell across every page,
        // so include its messages whenever `common` is requested and AI is enabled.
        if sections.contains(&"common")
            && !picked.contains_key("voice")
            && context::get_hidden::<bool>(AI_ENABLED).unwrap_or(false)
            && let Some(voice) = catalog.get("voice")
        {
            picked.insert("voice".to_owned(), voice.clone());
        }

        Value::Object(picked)
    }

    #[cfg(debug_assertions)]
    fn live_catalog(self) -> Option<Value> {
        let path = match self {
            Self::En => "resources/lang/en.json",
            Self::Ar => "resources/lang/ar.json",
        };
        let raw = std::fs::read_to_string(path).ok()?;

        serde_json::from_str(&raw).ok()
    }

    #[cfg(not(debug_assertions))]
    fn live_catalog(self) -> Option<Value> {
        None
    }

    pub fn message(self, section: &str, key: &str) -> &'static str {
        self.catalog()
            .get(section)
            .and_then(|messages| messages.get(key))
            .and_then(Value::as_str)
            .unwrap_or_default()
    }

    fn catalog(self) -> &'static Value {
        match self {
            Self::En => &ENGLISH,
            Self::Ar => &ARABIC,
        }
    }

    pub fn parse(code: &str) -> Option<Self> {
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

pub fn sign_in_messages(request: &Request) -> Value {
    Locale::of(request).messages(&["common", "auth", "errors"])
}

fn load(json: &str) -> Value {
    serde_json::from_str(json).unwrap_or_default()
}
