//! Tekstene i grensesnittet, på bokmål og engelsk.

use kart_core::pack::{Names, Text};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Lang {
    #[default]
    Nb,
    En,
}

impl Lang {
    /// Navnet som vises. Flerspråklige offisielle navn kortes til det første.
    pub fn name(self, names: &Names) -> &str {
        let full = match self {
            Self::Nb => &names.nb,
            Self::En => &names.en,
        };
        full.split(" - ").next().unwrap_or(full)
    }

    pub fn text(self, text: &Text) -> &str {
        match self {
            Self::Nb => &text.nb,
            Self::En => &text.en,
        }
    }

    pub fn pick<'a>(self, nb: &'a str, en: &'a str) -> &'a str {
        match self {
            Self::Nb => nb,
            Self::En => en,
        }
    }
}
