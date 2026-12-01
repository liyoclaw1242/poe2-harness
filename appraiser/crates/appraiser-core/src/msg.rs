//! Messages as values (F1-4): a key of the tray's string tables and named parameters. The
//! tray renders them in the active interface language; the command line keeps its English
//! sentences. A parameter value starting with `@` is itself a key, rendered in the same language.

use serde::Serialize;

/// The keys a `mech.{group}` parameter can name (listed so every key is visibly used).
pub const MECH_KEYS: [&str; 4] = [
    "mech.explicit",
    "mech.fractured",
    "mech.desecrated",
    "mech.crafted",
];

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Msg {
    pub key: String,
    pub params: Vec<(String, String)>,
}

impl Msg {
    pub fn new(key: &str) -> Msg {
        Msg {
            key: key.to_string(),
            params: Vec::new(),
        }
    }

    /// A parameter shown as it is.
    pub fn p(mut self, name: &str, value: impl ToString) -> Msg {
        self.params.push((name.to_string(), value.to_string()));
        self
    }

    /// A parameter that is itself a key of the tables.
    pub fn k(mut self, name: &str, key: &str) -> Msg {
        self.params.push((name.to_string(), format!("@{key}")));
        self
    }
}
