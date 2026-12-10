//! Emblemer: flagget til et land og våpenet til et fylke eller en kommune.
//!
//! Bildene ligger i egne filer og ikke i kartpakkene. Et våpen følger enheten
//! og ikke utgaven, så alle utgaver av et datasett deler dem. Filen er et hode
//! fulgt av en [`Emblems`] serialisert med postcard, som en kartpakke.

use serde::{Deserialize, Serialize};

use crate::pack::Source;

pub const MAGIC: &[u8; 8] = b"KARTEMBL";
pub const FORMAT_VERSION: u16 = 1;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Emblems {
    pub sources: Vec<Source>,
    pub sets: Vec<Set>,
}

/// Emblemene til ett nivå i ett datasett.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Set {
    /// Datasettet nivået hører til, som `norge`.
    pub dataset: String,
    /// Id-en til nivået, som `kommune`.
    pub level: String,
    pub kind: Kind,
    pub images: Vec<Image>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    Flag,
    /// Et våpenskjold.
    Arms,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Image {
    /// Enheten bildet hører til, som i [`crate::pack::Feature::entity`].
    pub entity: String,
    /// Størrelsen i piksler.
    pub width: u16,
    pub height: u16,
    /// Bildet som PNG. Kjernen pakker det ikke ut.
    pub png: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EmblemError {
    NotEmblems,
    UnsupportedFormat(u16),
    Corrupt,
}

impl core::fmt::Display for EmblemError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::NotEmblems => write!(f, "filen er ikke emblemer"),
            Self::UnsupportedFormat(version) => {
                write!(
                    f,
                    "emblemene har formatversjon {version}, appen leser {FORMAT_VERSION}"
                )
            }
            Self::Corrupt => write!(f, "emblemene er skadet"),
        }
    }
}

impl Emblems {
    pub fn encode(&self) -> Vec<u8> {
        let mut bytes = MAGIC.to_vec();
        bytes.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
        bytes.extend(postcard::to_allocvec(self).expect("Emblems kan alltid serialiseres"));
        bytes
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, EmblemError> {
        let (magic, rest) = bytes
            .split_at_checked(MAGIC.len())
            .ok_or(EmblemError::NotEmblems)?;
        if magic != MAGIC {
            return Err(EmblemError::NotEmblems);
        }
        let (version, payload) = rest.split_at_checked(2).ok_or(EmblemError::Corrupt)?;
        let version = u16::from_le_bytes([version[0], version[1]]);
        if version != FORMAT_VERSION {
            return Err(EmblemError::UnsupportedFormat(version));
        }
        postcard::from_bytes(payload).map_err(|_| EmblemError::Corrupt)
    }

    /// Emblemene uten bilder: hvilke nivåer som har flagg eller våpen, og
    /// for hvilke enheter. Se [`crate::pack::Pack::catalog`].
    pub fn catalog(&self) -> Self {
        Self {
            sources: self.sources.clone(),
            sets: self
                .sets
                .iter()
                .map(|set| Set {
                    dataset: set.dataset.clone(),
                    level: set.level.clone(),
                    kind: set.kind,
                    images: set
                        .images
                        .iter()
                        .map(|image| Image {
                            entity: image.entity.clone(),
                            width: image.width,
                            height: image.height,
                            png: Vec::new(),
                        })
                        .collect(),
                })
                .collect(),
        }
    }

    /// Emblemene til nivået `level` i datasettet `dataset`.
    pub fn set_for(&self, dataset: &str, level: &str) -> Option<&Set> {
        self.sets
            .iter()
            .find(|set| set.dataset == dataset && set.level == level)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tiny() -> Emblems {
        Emblems {
            sources: vec![],
            sets: vec![Set {
                dataset: "test".into(),
                level: "rute".into(),
                kind: Kind::Flag,
                images: vec![Image {
                    entity: "t1".into(),
                    width: 3,
                    height: 2,
                    png: vec![1, 2, 3],
                }],
            }],
        }
    }

    #[test]
    fn emblems_survive_a_round_trip() {
        let emblems = tiny();
        assert_eq!(Emblems::decode(&emblems.encode()), Ok(emblems));
    }

    #[test]
    fn foreign_and_newer_files_are_rejected() {
        assert_eq!(
            Emblems::decode(b"ikke emblemer"),
            Err(EmblemError::NotEmblems)
        );
        let mut bytes = tiny().encode();
        bytes[8] = 99;
        assert_eq!(
            Emblems::decode(&bytes),
            Err(EmblemError::UnsupportedFormat(99))
        );
    }

    #[test]
    fn a_set_is_found_by_dataset_and_level() {
        let emblems = tiny();
        assert!(emblems.set_for("test", "rute").is_some());
        assert!(emblems.set_for("test", "annet").is_none());
        assert!(emblems.set_for("annet", "rute").is_none());
    }
}
