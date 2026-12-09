//! Spillmotoren: en tilstandsmaskin som tar imot handlinger og gir tilbake
//! effekter. Den gjør aldri effektene selv, så en hel runde kan spilles i en test.

use serde::{Deserialize, Serialize};

use crate::names::{Match, matches};
use crate::pack::Pack;

/// Antall feil før riktig svar vises i «Finn på kartet».
pub const MAX_MISSES: u8 = 3;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mode {
    /// Du får et navn og trykker på området.
    #[default]
    Find,
    /// Du får et område og velger eller skriver navnet.
    Name,
}

/// Det spilleren får vite om forekomsten det spørres om.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Clue {
    /// Navnet i [`Mode::Find`], og området på kartet i [`Mode::Name`].
    #[default]
    Map,
    /// Flagget eller våpenet, i begge moduser. Kartet røper ikke hvor
    /// forekomsten ligger før svaret er gitt.
    Emblem,
}

#[derive(Clone, Debug)]
pub struct SessionConfig {
    pub board: usize,
    pub mode: Mode,
    pub clue: Clue,
    /// Antall spørsmål, eller `None` for alle på brettet.
    pub count: Option<usize>,
    pub seed: u64,
    /// Antall svaralternativer i [`Mode::Name`].
    pub choices: usize,
    /// Slår av toleransen for skrivefeil.
    pub strict_spelling: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Question {
    /// Forekomsten det spørres om, som indeks i brettets nivå.
    pub feature: u32,
    /// Svaralternativer i [`Mode::Name`], ellers tom.
    pub options: Vec<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Asking,
    /// Svaret er gitt eller vist. Venter på [`Action::Next`].
    Answered {
        correct: bool,
    },
    Finished,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Et trykk på kartet, alt oversatt til en forekomst på brettets nivå.
    Tap(Option<u32>),
    Choose(usize),
    SubmitText(String),
    Skip,
    Next,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    Correct {
        feature: u32,
        almost: bool,
    },
    /// Feil svar. `picked` er forekomsten spilleren traff eller valgte.
    Wrong {
        picked: Option<u32>,
    },
    /// Riktig svar vises fordi spilleren ga opp eller brukte opp forsøkene.
    Reveal {
        feature: u32,
    },
    /// Kameraet bør vise denne forekomsten.
    Focus {
        feature: u32,
    },
    SaveProgress,
    Finished,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Outcome {
    pub feature: u32,
    pub misses: u8,
    /// Riktig til slutt, uten at svaret måtte vises.
    pub solved: bool,
}

pub struct Session {
    pub config: SessionConfig,
    pub level: u32,
    pub questions: Vec<Question>,
    pub current: usize,
    pub phase: Phase,
    pub misses: u8,
    pub outcomes: Vec<Outcome>,
}

impl Session {
    pub fn new(pack: &Pack, config: SessionConfig) -> Option<Self> {
        let board = pack.boards.get(config.board)?;
        let anchors = pack
            .maps
            .get(board.map as usize)?
            .anchors
            .get(board.level as usize)?;
        let mut rng = Rng::new(config.seed);

        let mut order = board.features.clone();
        rng.shuffle(&mut order);
        order.truncate(config.count.unwrap_or(usize::MAX).max(1));

        let questions = order
            .into_iter()
            .map(|feature| {
                let options = match config.mode {
                    Mode::Find => Vec::new(),
                    Mode::Name => {
                        options(&board.features, anchors, feature, config.choices, &mut rng)
                    }
                };
                Question { feature, options }
            })
            .collect::<Vec<_>>();
        let phase = if questions.is_empty() {
            Phase::Finished
        } else {
            Phase::Asking
        };
        Some(Self {
            level: board.level,
            config,
            questions,
            current: 0,
            phase,
            misses: 0,
            outcomes: Vec::new(),
        })
    }

    pub fn question(&self) -> Option<&Question> {
        self.questions.get(self.current)
    }

    pub fn first_try_correct(&self) -> usize {
        self.outcomes
            .iter()
            .filter(|outcome| outcome.solved && outcome.misses == 0)
            .count()
    }

    pub fn handle(&mut self, pack: &Pack, action: Action) -> Vec<Effect> {
        let Some(question) = self.question().cloned() else {
            return Vec::new();
        };
        match (self.phase, action) {
            (Phase::Asking, Action::Tap(picked)) if self.config.mode == Mode::Find => {
                if picked == Some(question.feature) {
                    self.solve(false)
                } else {
                    self.miss(picked)
                }
            }
            (Phase::Asking, Action::Choose(index)) if self.config.mode == Mode::Name => {
                match question.options.get(index) {
                    Some(&picked) if picked == question.feature => self.solve(false),
                    Some(&picked) => self.fail(Some(picked)),
                    None => Vec::new(),
                }
            }
            (Phase::Asking, Action::SubmitText(text)) if self.config.mode == Mode::Name => {
                let names =
                    &pack.levels[self.level as usize].features[question.feature as usize].names;
                match matches(&text, names, self.config.strict_spelling) {
                    Match::Exact => self.solve(false),
                    Match::Almost => self.solve(true),
                    Match::No => self.miss(None),
                }
            }
            (Phase::Asking, Action::Skip) => self.fail(None),
            (Phase::Answered { .. }, Action::Next) => {
                self.current += 1;
                self.misses = 0;
                match self.question().map(|next| next.feature) {
                    Some(feature) => {
                        self.phase = Phase::Asking;
                        match (self.config.mode, self.config.clue) {
                            (Mode::Name, Clue::Map) => vec![Effect::Focus { feature }],
                            _ => Vec::new(),
                        }
                    }
                    None => {
                        self.phase = Phase::Finished;
                        vec![Effect::Finished]
                    }
                }
            }
            _ => Vec::new(),
        }
    }

    fn solve(&mut self, almost: bool) -> Vec<Effect> {
        let feature = self.questions[self.current].feature;
        self.outcomes.push(Outcome {
            feature,
            misses: self.misses,
            solved: true,
        });
        self.phase = Phase::Answered { correct: true };
        let mut effects = vec![Effect::Correct { feature, almost }];
        if (self.config.mode, self.config.clue) == (Mode::Name, Clue::Emblem) {
            // Kartet har ikke vist hvor forekomsten ligger. Nå kan det det.
            effects.push(Effect::Focus { feature });
        }
        effects.push(Effect::SaveProgress);
        effects
    }

    /// Et galt forsøk. Etter [`MAX_MISSES`] vises svaret.
    fn miss(&mut self, picked: Option<u32>) -> Vec<Effect> {
        self.misses += 1;
        if self.misses >= MAX_MISSES {
            self.fail(picked)
        } else {
            vec![Effect::Wrong { picked }]
        }
    }

    /// Spørsmålet er tapt: vis svaret.
    fn fail(&mut self, picked: Option<u32>) -> Vec<Effect> {
        let feature = self.questions[self.current].feature;
        self.outcomes.push(Outcome {
            feature,
            misses: self.misses.max(1),
            solved: false,
        });
        self.phase = Phase::Answered { correct: false };
        vec![
            Effect::Wrong { picked },
            Effect::Reveal { feature },
            Effect::Focus { feature },
            Effect::SaveProgress,
        ]
    }
}

/// Riktig svar og gale alternativer som ligger nær det på kartet, så de er troverdige.
fn options(
    pool: &[u32],
    anchors: &[[f32; 2]],
    correct: u32,
    count: usize,
    rng: &mut Rng,
) -> Vec<u32> {
    let here = anchors[correct as usize];
    let mut others: Vec<u32> = pool
        .iter()
        .copied()
        .filter(|&feature| feature != correct)
        .collect();
    others.sort_by(|&a, &b| {
        distance(anchors[a as usize], here).total_cmp(&distance(anchors[b as usize], here))
    });
    others.truncate((count * 2).max(6));
    rng.shuffle(&mut others);
    others.truncate(count.saturating_sub(1));
    others.push(correct);
    rng.shuffle(&mut others);
    others
}

fn distance(a: [f32; 2], b: [f32; 2]) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// Liten, forutsigbar tilfeldighetsgenerator (SplitMix64). Samme frø gir samme runde.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    pub fn shuffle<T>(&mut self, items: &mut [T]) {
        for i in (1..items.len()).rev() {
            items.swap(i, (self.next_u64() % (i as u64 + 1)) as usize);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pack::tests::tiny_pack;

    fn config(mode: Mode) -> SessionConfig {
        SessionConfig {
            board: 0,
            mode,
            clue: Clue::Map,
            count: None,
            seed: 7,
            choices: 2,
            strict_spelling: false,
        }
    }

    #[test]
    fn a_whole_find_round_can_be_played() {
        let pack = tiny_pack();
        let mut session = Session::new(&pack, config(Mode::Find)).unwrap();
        assert_eq!(session.questions.len(), 2);

        let first = session.question().unwrap().feature;
        let other = 1 - first;
        assert_eq!(
            session.handle(&pack, Action::Tap(Some(other))),
            vec![Effect::Wrong {
                picked: Some(other)
            }]
        );
        assert!(
            session
                .handle(&pack, Action::Tap(Some(first)))
                .contains(&Effect::Correct {
                    feature: first,
                    almost: false
                })
        );
        assert_eq!(session.phase, Phase::Answered { correct: true });
        assert!(session.handle(&pack, Action::Next).is_empty());

        let second = session.question().unwrap().feature;
        assert!(
            session
                .handle(&pack, Action::Tap(Some(second)))
                .contains(&Effect::SaveProgress)
        );
        assert_eq!(session.handle(&pack, Action::Next), vec![Effect::Finished]);
        assert_eq!(session.phase, Phase::Finished);
        assert_eq!(session.first_try_correct(), 1);
        assert_eq!(session.outcomes.len(), 2);
    }

    #[test]
    fn three_misses_reveal_the_answer() {
        let pack = tiny_pack();
        let mut session = Session::new(&pack, config(Mode::Find)).unwrap();
        let feature = session.question().unwrap().feature;
        session.handle(&pack, Action::Tap(None));
        session.handle(&pack, Action::Tap(None));
        let effects = session.handle(&pack, Action::Tap(None));
        assert!(effects.contains(&Effect::Reveal { feature }));
        assert_eq!(session.phase, Phase::Answered { correct: false });
        assert_eq!(
            session.outcomes[0],
            Outcome {
                feature,
                misses: 3,
                solved: false
            }
        );
    }

    #[test]
    fn name_mode_takes_choices_and_text() {
        let pack = tiny_pack();
        let mut session = Session::new(&pack, config(Mode::Name)).unwrap();
        let question = session.question().unwrap().clone();
        assert_eq!(question.options.len(), 2);
        assert!(question.options.contains(&question.feature));
        let right = question
            .options
            .iter()
            .position(|&o| o == question.feature)
            .unwrap();
        assert!(
            session
                .handle(&pack, Action::Choose(right))
                .contains(&Effect::Correct {
                    feature: question.feature,
                    almost: false
                })
        );
        let effects = session.handle(&pack, Action::Next);
        let next = session.question().unwrap().feature;
        assert_eq!(effects, vec![Effect::Focus { feature: next }]);
        let name = pack.levels[0].features[next as usize]
            .names
            .nb
            .to_uppercase();
        assert!(
            session
                .handle(&pack, Action::SubmitText(name))
                .contains(&Effect::Correct {
                    feature: next,
                    almost: false
                })
        );
    }

    #[test]
    fn a_wrong_choice_ends_the_question() {
        let pack = tiny_pack();
        let mut session = Session::new(&pack, config(Mode::Name)).unwrap();
        let question = session.question().unwrap().clone();
        let wrong = question
            .options
            .iter()
            .position(|&o| o != question.feature)
            .unwrap();
        let effects = session.handle(&pack, Action::Choose(wrong));
        assert!(effects.contains(&Effect::Reveal {
            feature: question.feature
        }));
        assert_eq!(session.first_try_correct(), 0);
    }

    #[test]
    fn an_emblem_round_shows_the_place_only_after_the_answer() {
        let pack = tiny_pack();
        let config = SessionConfig {
            clue: Clue::Emblem,
            ..config(Mode::Name)
        };
        let mut session = Session::new(&pack, config).unwrap();
        let question = session.question().unwrap().clone();
        let right = question
            .options
            .iter()
            .position(|&o| o == question.feature)
            .unwrap();
        let effects = session.handle(&pack, Action::Choose(right));
        assert!(effects.contains(&Effect::Focus {
            feature: question.feature
        }));
        // Neste spørsmål flytter ikke kameraet, for det ville røpet svaret.
        assert!(session.handle(&pack, Action::Next).is_empty());
    }

    #[test]
    fn the_same_seed_gives_the_same_round() {
        let pack = tiny_pack();
        let a = Session::new(&pack, config(Mode::Name)).unwrap();
        let b = Session::new(&pack, config(Mode::Name)).unwrap();
        assert_eq!(a.questions, b.questions);
    }
}
