//! Øvingen: hva spilleren kan, og hva som bør spørres om igjen.
//!
//! Hver ferdighet er et sted spurt om på én måte. Å finne Tsjad på kartet og å
//! kjenne igjen omrisset er to ferdigheter. En ferdighet ligger i en av fem
//! bokser, og jo høyere boks, jo lenger er det til den spørres om igjen.
//!
//! Dagen sendes inn som et løpenummer, for kjernen har ingen klokke.

use std::borrow::Borrow;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::game::{Clue, Mode};
use crate::pack::{Pack, Section};

/// Dagene til neste gang, per boks.
pub const DAYS: [u32; 5] = [1, 3, 7, 21, 60];
/// Boksen en ferdighet begynner i når det første svaret er riktig. Den hopper
/// over den første, så det spilleren kan fra før ikke kommer igjen i morgen.
const KNEW_IT: u8 = 1;
/// Fra denne boksen sitter det.
const SOLID: u8 = 3;

/// Hvor godt en ferdighet sitter.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Card {
    /// Boksen, som indeks i [`DAYS`].
    #[serde(rename = "b")]
    pub step: u8,
    /// Dagen den skal spørres om igjen.
    #[serde(rename = "d")]
    pub due: u32,
    /// Stedet spilleren sist tok det for, til det svares riktig.
    #[serde(rename = "m", default, skip_serializing_if = "Option::is_none")]
    pub mistaken: Option<String>,
}

/// Alt spilleren har svart på, per ferdighet.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Progress {
    cards: BTreeMap<String, Card>,
}

/// Forekomstene en øvingsrunde spør om, som indekser i nivået til brettet.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Drill {
    pub features: Vec<u32>,
    /// En forekomst og den spilleren sist tok den for. Den andre er alltid
    /// blant svaralternativene.
    pub rivals: Vec<(u32, u32)>,
}

/// En øvingsrunde som er klar til å spilles.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Set {
    pub pack: usize,
    pub board: usize,
    pub mode: Mode,
    pub clue: Clue,
    pub drill: Arc<Drill>,
}

/// Måtene det kan øves på. En reise spør om rekkefølgen langs en strekning og
/// ikke om stedet for seg, så den er ikke med.
const KINDS: [(Mode, Clue, &str); 5] = [
    (Mode::Find, Clue::Map, "find"),
    (Mode::Name, Clue::Map, "name"),
    (Mode::Pin, Clue::Map, "pin"),
    (Mode::Find, Clue::Emblem, "find-emblem"),
    (Mode::Name, Clue::Emblem, "name-emblem"),
];

fn key(entity: &str, mode: Mode, clue: Clue) -> Option<String> {
    let (.., kind) = KINDS.iter().find(|kind| (kind.0, kind.1) == (mode, clue))?;
    Some(format!("{entity}/{kind}"))
}

impl Progress {
    pub fn is_empty(&self) -> bool {
        self.cards.is_empty()
    }

    pub fn card(&self, entity: &str, mode: Mode, clue: Clue) -> Option<&Card> {
        self.cards.get(&key(entity, mode, clue)?)
    }

    /// Noterer et svar. `right` er riktig på første forsøk, og `mistaken` er
    /// stedet spilleren tok det for.
    ///
    /// Et riktig svar flytter bare ferdigheten opp når den skulle spørres om.
    /// Ellers ville det samme brettet fem ganger på en kveld sett ut som
    /// noe som sitter i to måneder.
    pub fn record(
        &mut self,
        entity: &str,
        (mode, clue): (Mode, Clue),
        right: bool,
        mistaken: Option<&str>,
        today: u32,
    ) {
        let Some(key) = key(entity, mode, clue) else {
            return;
        };
        let old = self.cards.get(&key);
        let step = match old {
            _ if !right => 0,
            None => KNEW_IT,
            Some(card) if card.due <= today => (card.step + 1).min(DAYS.len() as u8 - 1),
            Some(_) => return,
        };
        let mistaken = if right {
            None
        } else {
            mistaken
                .map(str::to_string)
                .or_else(|| old.and_then(|card| card.mistaken.clone()))
        };
        let due = today + DAYS[usize::from(step)];
        self.cards.insert(
            key,
            Card {
                step,
                due,
                mistaken,
            },
        );
    }

    /// Hvor mange ferdigheter som sitter, og hvor mange som fortsatt øves inn.
    pub fn tally(&self) -> (usize, usize) {
        let solid = self
            .cards
            .values()
            .filter(|card| card.step >= SOLID)
            .count();
        (solid, self.cards.len() - solid)
    }

    /// Dagene til neste ferdighet skal spørres om, når ingen skal det i dag.
    pub fn next_in(&self, today: u32) -> Option<u32> {
        self.cards
            .values()
            .filter_map(|card| card.due.checked_sub(today))
            .filter(|days| *days > 0)
            .min()
    }

    /// Rundene som dekker alt som skal spørres om i dag, den største først.
    ///
    /// Et sted kan stå på mange brett. Brettet som dekker mest velges først,
    /// og av to som dekker like mye det minste, for der er kartet nærmest og
    /// svaralternativene vanskeligst. `playable` sier om et brett kan spilles
    /// slik. Ruter lages for hver tur og er aldri med.
    pub fn sets<P: Borrow<Pack>>(
        &self,
        packs: &[P],
        today: u32,
        playable: impl Fn(&Pack, usize, Mode, Clue) -> bool,
    ) -> Vec<Set> {
        let mut sets = Vec::new();
        for (mode, clue, kind) in KINDS {
            let mut due: HashMap<&str, &Card> = self
                .cards
                .iter()
                .filter(|(_, card)| card.due <= today)
                .filter_map(|(key, card)| {
                    let (entity, of) = key.rsplit_once('/')?;
                    (of == kind).then_some((entity, card))
                })
                .collect();
            if due.is_empty() {
                continue;
            }
            // Forekomstene på hvert brett som skal spørres om.
            let mut boards: Vec<(usize, usize, Vec<u32>)> = Vec::new();
            for (pack_index, pack) in packs.iter().enumerate() {
                let pack = pack.borrow();
                for (board_index, board) in pack.boards.iter().enumerate() {
                    let level = &pack.levels[board.level as usize];
                    let features: Vec<u32> = board
                        .features
                        .iter()
                        .copied()
                        .filter(|&f| due.contains_key(level.features[f as usize].entity.as_str()))
                        .collect();
                    if !features.is_empty()
                        && board.section != Section::Route
                        && playable(pack, board_index, mode, clue)
                    {
                        boards.push((pack_index, board_index, features));
                    }
                }
            }
            loop {
                let best = boards.iter().max_by_key(|(pack, board, features)| {
                    let size = packs[*pack].borrow().boards[*board].features.len();
                    (features.len(), std::cmp::Reverse(size))
                });
                let Some((pack_index, board_index, features)) = best.cloned() else {
                    break;
                };
                let pack = packs[pack_index].borrow();
                let board = &pack.boards[board_index];
                let level = &pack.levels[board.level as usize].features;
                let entity = |feature: u32| level[feature as usize].entity.as_str();
                let rivals = features
                    .iter()
                    .filter_map(|&feature| {
                        let rival = due[entity(feature)].mistaken.as_deref()?;
                        let rival = board.features.iter().find(|&&f| entity(f) == rival)?;
                        Some((feature, *rival))
                    })
                    .collect();
                let taken: BTreeSet<&str> = features.iter().map(|&f| entity(f)).collect();
                due.retain(|entity, _| !taken.contains(entity));
                for (pack, board, features) in &mut boards {
                    let pack = packs[*pack].borrow();
                    let level = &pack.levels[pack.boards[*board].level as usize].features;
                    features.retain(|&f| !taken.contains(level[f as usize].entity.as_str()));
                }
                boards.retain(|(.., features)| !features.is_empty());
                sets.push(Set {
                    pack: pack_index,
                    board: board_index,
                    mode,
                    clue,
                    drill: Arc::new(Drill { features, rivals }),
                });
            }
        }
        sets.sort_by_key(|set| std::cmp::Reverse(set.drill.features.len()));
        sets
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pack::tests::tiny_pack;

    const FIND: (Mode, Clue) = (Mode::Find, Clue::Map);

    fn step(progress: &Progress) -> (u8, u32) {
        let card = progress.card("a", Mode::Find, Clue::Map).unwrap();
        (card.step, card.due)
    }

    #[test]
    fn right_answers_climb_only_when_due_and_a_wrong_one_starts_over() {
        let mut progress = Progress::default();
        progress.record("a", FIND, false, Some("b"), 100);
        assert_eq!(step(&progress), (0, 101));
        // Riktig med en gang etterpå viser ikke at det sitter.
        progress.record("a", FIND, true, None, 100);
        assert_eq!(step(&progress), (0, 101));
        let mut today = 101;
        for days in [3, 7, 21, 60, 60] {
            progress.record("a", FIND, true, None, today);
            today += days;
            assert_eq!(step(&progress).1, today);
        }
        assert_eq!(progress.tally(), (1, 0));
        progress.record("a", FIND, false, None, today - 5);
        assert_eq!(step(&progress), (0, today - 4));
    }

    #[test]
    fn what_was_known_from_the_start_skips_the_first_box() {
        let mut progress = Progress::default();
        progress.record("a", FIND, true, None, 100);
        assert_eq!(step(&progress), (1, 103));
        assert_eq!(progress.next_in(100), Some(3));
        // Den andre veien er en annen ferdighet, og en reise er ingen.
        assert!(progress.card("a", Mode::Name, Clue::Map).is_none());
        progress.record("a", (Mode::Journey, Clue::Map), true, None, 100);
        assert_eq!(progress.tally(), (0, 1));
    }

    #[test]
    fn the_mistake_is_remembered_until_the_answer_is_right() {
        let mut progress = Progress::default();
        let mistaken = |progress: &Progress| {
            let card = progress.card("a", Mode::Find, Clue::Map).unwrap();
            card.mistaken.clone()
        };
        progress.record("a", FIND, false, Some("b"), 1);
        progress.record("a", FIND, false, None, 2);
        assert_eq!(mistaken(&progress).as_deref(), Some("b"));
        progress.record("a", FIND, true, None, 3);
        assert_eq!(mistaken(&progress), None);
    }

    #[test]
    fn sets_cover_what_is_due_once_on_the_smallest_board_that_fits() {
        let mut pack = tiny_pack();
        let mut small = pack.boards[0].clone();
        small.features.truncate(1);
        pack.boards.push(small);
        let level = &pack.levels[pack.boards[0].level as usize];
        let entity = |board: usize, n: usize| {
            let feature = pack.boards[board].features[n];
            level.features[feature as usize].entity.clone()
        };
        let mut progress = Progress::default();
        let (first, second) = (entity(0, 0), entity(0, 1));
        progress.record(&first, FIND, false, Some(&second), 1);
        let packs = [pack.clone()];
        let sets = |progress: &Progress, today| progress.sets(&packs, today, |_, _, _, _| true);

        assert!(sets(&progress, 1).is_empty());
        let one = sets(&progress, 2);
        assert_eq!((one.len(), one[0].board), (1, 1));

        // Med begge to er det bare det store brettet som dekker alt.
        progress.record(&second, FIND, false, Some(&first), 1);
        let both = sets(&progress, 2);
        assert_eq!((both.len(), both[0].board), (1, 0));
        assert_eq!(both[0].drill.features.len(), 2);
        assert_eq!(both[0].drill.rivals.len(), 2);
        assert!(progress.sets(&packs, 2, |_, _, _, _| false).is_empty());
    }
}
