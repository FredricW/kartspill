//! Spillmotoren: en tilstandsmaskin som tar imot handlinger og gir tilbake
//! effekter. Den gjør aldri effektene selv, så en hel runde kan spilles i en test.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::names::{Match, matches};
use crate::pack::Pack;
use crate::practice::Drill;

/// Antall feil før riktig svar vises i «Finn på kartet».
pub const MAX_MISSES: u8 = 3;
/// Poengene en nål midt i blinken gir i «Plasser».
pub const FULL_POINTS: u8 = 100;
/// En nål som gir minst så mange poeng, teller som riktig.
pub const CLOSE_POINTS: u8 = 50;
/// Avstanden som gir full uttelling, og avstanden poengene faller til en
/// e-del over, begge som andel av utstrekningen til brettet.
const BULLSEYE: f64 = 0.005;
const FALLOFF: f64 = 0.08;
/// Brett med ett sted, eller steder tett i tett, regnes som minst så store
/// i meter.
const SMALLEST_REACH: f64 = 20_000.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mode {
    /// Du får et navn og trykker på området.
    #[default]
    Find,
    /// Du får et område og velger eller skriver navnet.
    Name,
    /// Du får et navn og setter en nål så nær stedet du kan. Stedene vises
    /// ikke på kartet, og avstanden til det riktige gir poengene.
    Pin,
    /// Du reiser langs en vei eller en bane og står på ett stopp. Du skal si
    /// hvilket som kommer etter, før du er der. Stoppene spørres i den
    /// rekkefølgen de kommer, se [`crate::journey`].
    Journey,
}

/// Det spilleren får vite om forekomsten det spørres om.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Clue {
    /// Navnet i [`Mode::Find`] og [`Mode::Pin`], og området på kartet i
    /// [`Mode::Name`].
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
    /// Spør bare om disse på brettet. `None` spør om alle.
    pub drill: Option<Arc<Drill>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Question {
    /// Forekomsten det spørres om, som indeks i brettets nivå.
    pub feature: u32,
    /// Svaralternativer i [`Mode::Name`] og [`Mode::Journey`], ellers tom.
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

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// Et trykk på kartet, alt oversatt til en forekomst på brettets nivå.
    Tap(Option<u32>),
    /// Nålen er satt på dette stedet på kartet, i [`Mode::Pin`].
    Pin([f32; 2]),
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
    /// Nålen er satt, og svaret vises. `pin` sier hvor nær den kom.
    Pinned {
        feature: u32,
        pin: Pin,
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

/// Hvor nær en nål kom stedet det ble spurt om.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pin {
    /// Avstanden på kloden, i meter.
    pub meters: u32,
    /// Fra 0 til [`FULL_POINTS`].
    pub points: u8,
}

impl Pin {
    /// Poengene for en nål `meters` unna på et brett som strekker seg
    /// `reach` meter. De første meterne koster ingenting, for så nøyaktig
    /// er ikke en finger. Deretter faller poengene jevnt mot null.
    pub fn score(meters: f64, reach: f64) -> Self {
        let reach = reach.max(SMALLEST_REACH);
        let beyond = (meters - BULLSEYE * reach).max(0.0);
        let points = f64::from(FULL_POINTS) * (-beyond / (FALLOFF * reach)).exp();
        Self {
            meters: meters.round() as u32,
            points: points.round() as u8,
        }
    }

    /// Nær nok til å telle som riktig.
    pub fn close(self) -> bool {
        self.points >= CLOSE_POINTS
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Outcome {
    pub feature: u32,
    pub misses: u8,
    /// Riktig til slutt, uten at svaret måtte vises. I [`Mode::Pin`] er det
    /// en nål som kom nær nok.
    pub solved: bool,
    /// Hvor nær nålen kom i [`Mode::Pin`]. `None` når svaret ble vist uten
    /// at nålen var satt.
    pub pin: Option<Pin>,
    /// Den første forekomsten spilleren tok den for.
    pub mistaken: Option<u32>,
}

/// En halvferdig runde slik den lagres. Forekomstene står med koden sin, for
/// indeksene kan endre seg når kartpakken bygges på nytt. Brettet står ikke
/// her, for det er kartpakken som vet hva det heter.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedSession {
    pub mode: Mode,
    pub clue: Clue,
    pub count: Option<usize>,
    pub seed: u64,
    pub choices: usize,
    pub strict_spelling: bool,
    pub questions: Vec<SavedQuestion>,
    /// Svarene så langt, i samme rekkefølge som spørsmålene.
    pub outcomes: Vec<SavedOutcome>,
    /// Gale forsøk på spørsmålet som står for tur.
    pub misses: u8,
    /// Koden til stedet spilleren tok svaret for i et av dem.
    #[serde(default)]
    pub mistaken: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedQuestion {
    pub feature: String,
    pub options: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedOutcome {
    pub misses: u8,
    pub solved: bool,
    pub pin: Option<Pin>,
    /// Koden til stedet spilleren tok svaret for.
    #[serde(default)]
    pub mistaken: Option<String>,
}

impl SavedSession {
    /// Oppsettet runden ble spilt med, på brettet med denne indeksen.
    pub fn config(&self, board: usize) -> SessionConfig {
        SessionConfig {
            board,
            mode: self.mode,
            clue: self.clue,
            count: self.count,
            seed: self.seed,
            choices: self.choices,
            strict_spelling: self.strict_spelling,
            // En øving lagres ikke halvferdig.
            drill: None,
        }
    }
}

pub struct Session {
    pub config: SessionConfig,
    pub level: u32,
    pub questions: Vec<Question>,
    pub current: usize,
    pub phase: Phase,
    pub misses: u8,
    /// Det første gale svaret på spørsmålet, når det var en forekomst.
    mistaken: Option<u32>,
    pub outcomes: Vec<Outcome>,
    /// Hvor langt brettet strekker seg på kloden, i meter. Poengene i
    /// [`Mode::Pin`] måles mot det, så et brett over en by og et over en
    /// verdensdel er like vanskelige å få full uttelling på.
    pub reach: f64,
}

impl Session {
    /// En runde på brettet i `config`. I [`Mode::Journey`] er stoppene
    /// forekomstene på brettet i den rekkefølgen de står. Se [`Self::journey`].
    pub fn new(pack: &Pack, config: SessionConfig) -> Option<Self> {
        if config.mode == Mode::Journey {
            let stops = pack.boards.get(config.board)?.features.clone();
            return Self::journey(pack, config, &stops, &[]);
        }
        let board = pack.boards.get(config.board)?;
        let map = pack.maps.get(board.map as usize)?;
        let anchors = map.anchors.get(board.level as usize)?;
        let mut corners = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        // Bare «Plasser» måler mot stedene, så de andre modusene starter
        // også på et brett der en forekomst mangler sted.
        for &feature in &board.features {
            let Some(&[x, y]) = anchors.get(feature as usize) else {
                continue;
            };
            corners = [
                corners[0].min(x),
                corners[1].min(y),
                corners[2].max(x),
                corners[3].max(y),
            ];
        }
        let reach = if corners[0] > corners[2] {
            0.0
        } else {
            map.projection
                .distance([corners[0], corners[1]], [corners[2], corners[3]])
        };
        let mut rng = Rng::new(config.seed);

        let mut order = board.features.clone();
        if let Some(drill) = &config.drill {
            order.retain(|feature| drill.features.contains(feature));
        }
        rng.shuffle(&mut order);
        order.truncate(config.count.unwrap_or(usize::MAX).max(1));

        let questions = order
            .into_iter()
            .map(|feature| {
                let options = match config.mode {
                    Mode::Find | Mode::Pin | Mode::Journey => Vec::new(),
                    Mode::Name => {
                        let drill = config.drill.as_deref();
                        let rival = drill.and_then(|drill| {
                            let mut rivals = drill.rivals.iter();
                            rivals.find(|(of, _)| *of == feature)
                        });
                        options(
                            &board.features,
                            anchors,
                            feature,
                            rival.map(|(_, rival)| *rival),
                            config.choices,
                            &mut rng,
                        )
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
            mistaken: None,
            outcomes: Vec::new(),
            reach,
        })
    }

    /// En reise innom `stops` i rekkefølge. Spilleren står på det første,
    /// og spørsmålene er resten. De gale alternativene er stopp på brettet
    /// nær det riktige som ikke er passert, så de som kommer litt senere er
    /// med. `behind` er stoppene reisen passerte før runden begynte.
    pub fn journey(
        pack: &Pack,
        config: SessionConfig,
        stops: &[u32],
        behind: &[u32],
    ) -> Option<Self> {
        let board = pack.boards.get(config.board)?;
        let map = pack.maps.get(board.map as usize)?;
        let anchors = map.anchors.get(board.level as usize)?;
        if stops.len() < 2 || stops.iter().any(|&stop| stop as usize >= anchors.len()) {
            return None;
        }
        let mut rng = Rng::new(config.seed);
        let questions = (1..stops.len())
            .map(|next| {
                let passed = &stops[..next];
                let pool: Vec<u32> = board
                    .features
                    .iter()
                    .copied()
                    .filter(|feature| !passed.contains(feature) && !behind.contains(feature))
                    .collect();
                Question {
                    feature: stops[next],
                    options: options(&pool, anchors, stops[next], None, config.choices, &mut rng),
                }
            })
            .collect();
        Some(Self {
            level: board.level,
            config,
            questions,
            current: 0,
            phase: Phase::Asking,
            misses: 0,
            mistaken: None,
            outcomes: Vec::new(),
            reach: 0.0,
        })
    }

    /// Runden slik den lagres, så den kan fortsette med [`Self::restore`].
    pub fn save(&self, pack: &Pack) -> SavedSession {
        let features = &pack.levels[self.level as usize].features;
        let code = |&feature: &u32| features[feature as usize].code.clone();
        SavedSession {
            mode: self.config.mode,
            clue: self.config.clue,
            count: self.config.count,
            seed: self.config.seed,
            choices: self.config.choices,
            strict_spelling: self.config.strict_spelling,
            questions: self
                .questions
                .iter()
                .map(|question| SavedQuestion {
                    feature: code(&question.feature),
                    options: question.options.iter().map(code).collect(),
                })
                .collect(),
            outcomes: self
                .outcomes
                .iter()
                .map(|outcome| SavedOutcome {
                    misses: outcome.misses,
                    solved: outcome.solved,
                    pin: outcome.pin,
                    mistaken: outcome.mistaken.as_ref().map(code),
                })
                .collect(),
            // Når svaret er gitt, er det neste spørsmål som står for tur.
            misses: match self.phase {
                Phase::Asking => self.misses,
                _ => 0,
            },
            mistaken: match self.phase {
                Phase::Asking => self.mistaken.as_ref().map(code),
                _ => None,
            },
        }
    }

    /// Setter en ny runde, laget med [`SavedSession::config`], dit en lagret
    /// runde var kommet: til det første spørsmålet uten svar. Gir `None` når
    /// den lagrede runden ikke passer til brettet lenger, eller er ferdig.
    pub fn restore(mut self, pack: &Pack, saved: &SavedSession) -> Option<Self> {
        // En reise som ikke lot seg lage, er blitt til en annen modus.
        if self.config.mode != saved.mode
            || saved.outcomes.len() >= saved.questions.len()
            || saved.misses >= MAX_MISSES
        {
            return None;
        }
        let board = pack.boards.get(self.config.board)?;
        let features = &pack.levels.get(self.level as usize)?.features;
        let find = |code: &String| {
            let mut on_board = board.features.iter().copied();
            on_board.find(|&feature| features[feature as usize].code == *code)
        };
        let questions = saved
            .questions
            .iter()
            .map(|question| {
                Some(Question {
                    feature: find(&question.feature)?,
                    options: question.options.iter().map(find).collect::<Option<_>>()?,
                })
            })
            .collect::<Option<Vec<_>>>()?;
        let answerable = |question: &Question| question.options.contains(&question.feature);
        if self.naming() && !questions.iter().all(answerable) {
            return None;
        }
        // Stoppene på en reise følger av streken, så de som er igjen, må være
        // de samme. Spilleren kan ha kommet lenger enn til det siste svaret.
        let asked = |questions: &[Question]| -> Vec<u32> {
            let left = questions.iter().skip(saved.outcomes.len());
            left.map(|question| question.feature).collect()
        };
        if self.config.mode == Mode::Journey && asked(&questions) != asked(&self.questions) {
            return None;
        }
        self.outcomes = questions
            .iter()
            .zip(&saved.outcomes)
            .map(|(question, outcome)| Outcome {
                feature: question.feature,
                misses: outcome.misses,
                solved: outcome.solved,
                pin: outcome.pin,
                mistaken: outcome.mistaken.as_ref().and_then(find),
            })
            .collect();
        self.current = self.outcomes.len();
        self.questions = questions;
        self.misses = saved.misses;
        self.mistaken = saved.mistaken.as_ref().and_then(find);
        self.phase = Phase::Asking;
        Some(self)
    }

    /// Alle spørsmålene er besvart.
    pub fn complete(&self) -> bool {
        self.outcomes.len() == self.questions.len()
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

    /// Poengene så langt i [`Mode::Pin`], og det meste de kunne vært.
    pub fn points(&self) -> (u32, u32) {
        let points = self
            .outcomes
            .iter()
            .filter_map(|outcome| outcome.pin)
            .map(|pin| u32::from(pin.points));
        (
            points.sum(),
            self.outcomes.len() as u32 * u32::from(FULL_POINTS),
        )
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
            (Phase::Asking, Action::Pin(at)) if self.config.mode == Mode::Pin => {
                let board = &pack.boards[self.config.board];
                let map = &pack.maps[board.map as usize];
                let place = map.anchors[self.level as usize][question.feature as usize];
                let pin = Pin::score(map.projection.distance(at, place), self.reach);
                self.outcomes.push(Outcome {
                    feature: question.feature,
                    misses: u8::from(!pin.close()),
                    solved: pin.close(),
                    pin: Some(pin),
                    mistaken: None,
                });
                self.phase = Phase::Answered {
                    correct: pin.close(),
                };
                vec![
                    Effect::Pinned {
                        feature: question.feature,
                        pin,
                    },
                    Effect::SaveProgress,
                ]
            }
            (Phase::Asking, Action::Choose(index)) if self.naming() => {
                match question.options.get(index) {
                    Some(&picked) if picked == question.feature => self.solve(false),
                    Some(&picked) => self.fail(Some(picked)),
                    None => Vec::new(),
                }
            }
            (Phase::Asking, Action::SubmitText(text)) if self.naming() => {
                let names =
                    &pack.levels[self.level as usize].features[question.feature as usize].names;
                match matches(&text, names, self.config.strict_spelling) {
                    Match::Exact => self.solve(false),
                    // Navnet på et annet sted på brettet er ingen skrivefeil.
                    Match::Almost if self.names_another(pack, &text) => self.miss(None),
                    Match::Almost => self.solve(true),
                    Match::No => self.miss(None),
                }
            }
            (Phase::Asking, Action::Skip) => self.fail(None),
            (Phase::Answered { .. }, Action::Next) => {
                self.current += 1;
                self.misses = 0;
                self.mistaken = None;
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

    /// Om svaret er navnet på en forekomst på brettet.
    fn names_another(&self, pack: &Pack, text: &str) -> bool {
        let features = &pack.levels[self.level as usize].features;
        let mut on_board = pack.boards[self.config.board].features.iter();
        on_board
            .any(|&feature| matches(text, &features[feature as usize].names, true) == Match::Exact)
    }

    /// Spilleren svarer med et navn, valgt eller skrevet.
    fn naming(&self) -> bool {
        matches!(self.config.mode, Mode::Name | Mode::Journey)
    }

    fn solve(&mut self, almost: bool) -> Vec<Effect> {
        let feature = self.questions[self.current].feature;
        self.outcomes.push(Outcome {
            feature,
            misses: self.misses,
            solved: true,
            pin: None,
            mistaken: self.mistaken,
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
        self.mistaken = self.mistaken.or(picked);
        if self.misses >= MAX_MISSES {
            self.fail(picked)
        } else {
            vec![Effect::Wrong { picked }, Effect::SaveProgress]
        }
    }

    /// Spørsmålet er tapt: vis svaret.
    fn fail(&mut self, picked: Option<u32>) -> Vec<Effect> {
        self.mistaken = self.mistaken.or(picked);
        let feature = self.questions[self.current].feature;
        self.outcomes.push(Outcome {
            feature,
            misses: self.misses.max(1),
            solved: false,
            pin: None,
            mistaken: self.mistaken,
        });
        self.phase = Phase::Answered { correct: false };
        let mut effects = vec![Effect::Wrong { picked }, Effect::Reveal { feature }];
        // På en reise følger kameraet toget, som er på vei dit uansett.
        if self.config.mode != Mode::Journey {
            effects.push(Effect::Focus { feature });
        }
        effects.push(Effect::SaveProgress);
        effects
    }
}

/// Riktig svar og gale alternativer som ligger nær det på kartet, så de er
/// troverdige. `rival` er alltid med når det er plass til gale alternativer.
fn options(
    pool: &[u32],
    anchors: &[[f32; 2]],
    correct: u32,
    rival: Option<u32>,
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
    if let Some(rival) = rival.filter(|rival| *rival != correct && pool.contains(rival))
        && !others.contains(&rival)
        && let Some(last) = others.last_mut()
    {
        *last = rival;
    }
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
            drill: None,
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
            vec![
                Effect::Wrong {
                    picked: Some(other)
                },
                Effect::SaveProgress
            ]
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
    fn a_saved_round_goes_on_where_it_was() {
        let pack = tiny_pack();
        let fresh = |saved: &SavedSession| Session::new(&pack, saved.config(0)).unwrap();
        let mut session = Session::new(&pack, config(Mode::Find)).unwrap();
        let first = session.question().unwrap().feature;
        session.handle(&pack, Action::Tap(None));

        // Midt i et spørsmål huskes de gale forsøkene.
        let saved = session.save(&pack);
        let resumed = fresh(&saved).restore(&pack, &saved).unwrap();
        assert_eq!((resumed.current, resumed.misses), (0, 1));

        // Når svaret er gitt, fortsetter runden på neste spørsmål.
        session.handle(&pack, Action::Tap(Some(first)));
        let saved = session.save(&pack);
        let mut resumed = fresh(&saved).restore(&pack, &saved).unwrap();
        assert_eq!((resumed.current, resumed.misses), (1, 0));
        assert_eq!(resumed.phase, Phase::Asking);
        assert_eq!(resumed.questions, session.questions);
        assert_eq!(resumed.outcomes, session.outcomes);
        let second = resumed.question().unwrap().feature;
        resumed.handle(&pack, Action::Tap(Some(second)));
        assert!(resumed.complete());

        // En ferdig runde har ingenting å fortsette på.
        let done = resumed.save(&pack);
        assert!(fresh(&done).restore(&pack, &done).is_none());
        // Det har heller ikke en runde om noe som ikke er på brettet.
        let mut unknown = saved.clone();
        unknown.questions[1].feature = "finnes ikke".into();
        assert!(fresh(&unknown).restore(&pack, &unknown).is_none());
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
                solved: false,
                pin: None,
                mistaken: None,
            }
        );
    }

    #[test]
    fn a_drill_asks_only_for_its_own_and_offers_the_old_mistake() {
        let pack = tiny_pack();
        let drill = Drill {
            features: vec![1],
            rivals: vec![(1, 0)],
        };
        let mut session = Session::new(
            &pack,
            SessionConfig {
                drill: Some(Arc::new(drill)),
                ..config(Mode::Name)
            },
        )
        .unwrap();
        assert_eq!(session.questions.len(), 1);
        let question = session.question().unwrap().clone();
        assert_eq!(question.feature, 1);
        let wrong = question.options.iter().position(|&o| o == 0).unwrap();
        session.handle(&pack, Action::Choose(wrong));
        assert_eq!(session.outcomes[0].mistaken, Some(0));
    }

    #[test]
    fn a_rival_far_away_takes_the_place_of_a_neighbour() {
        let anchors: Vec<[f32; 2]> = (0..40).map(|x| [x as f32, 0.0]).collect();
        let pool: Vec<u32> = (0..40).collect();
        for seed in 0..20 {
            let options = options(&pool, &anchors, 0, Some(39), 4, &mut Rng::new(seed));
            assert_eq!(options.len(), 4);
            assert!(options.contains(&0) && options.contains(&39));
        }
    }

    #[test]
    fn a_journey_asks_for_the_stops_in_order_and_never_offers_a_passed_one() {
        let pack = tiny_pack();
        let mut session = Session::journey(&pack, config(Mode::Journey), &[1, 0], &[]).unwrap();
        assert_eq!(session.questions.len(), 1);
        let question = session.question().unwrap().clone();
        assert_eq!(question.feature, 0);
        // Stoppet spilleren står på, er ikke et svar.
        assert_eq!(question.options, vec![0]);
        assert!(
            session
                .handle(&pack, Action::Choose(0))
                .contains(&Effect::Correct {
                    feature: 0,
                    almost: false
                })
        );
        assert_eq!(session.handle(&pack, Action::Next), vec![Effect::Finished]);

        // Toget kom fram før svaret. Kameraet blir ved toget.
        let mut late = Session::journey(&pack, config(Mode::Journey), &[0, 1], &[]).unwrap();
        let effects = late.handle(&pack, Action::Skip);
        assert!(effects.contains(&Effect::Reveal { feature: 1 }));
        assert!(
            !effects
                .iter()
                .any(|effect| matches!(effect, Effect::Focus { .. }))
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
    fn the_name_of_another_place_is_no_typo() {
        let mut pack = tiny_pack();
        let mut session = Session::new(&pack, config(Mode::Name)).unwrap();
        let asked = session.question().unwrap().feature;
        let features = &mut pack.levels[session.level as usize].features;
        for (index, feature) in features.iter_mut().enumerate() {
            let name = if index as u32 == asked {
                "Lysebotn II"
            } else {
                "Lysebotn I"
            };
            feature.names.nb = name.into();
            feature.names.en = name.into();
            feature.names.alt.clear();
        }
        let mut answer = |text: &str| session.handle(&pack, Action::SubmitText(text.into()));
        assert!(answer("Lysebotn I").contains(&Effect::Wrong { picked: None }));
        assert!(answer("Lysebotnn II").contains(&Effect::Correct {
            feature: asked,
            almost: true
        }));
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
    fn a_pin_scores_by_how_close_it_lands() {
        let pack = tiny_pack();
        let mut session = Session::new(&pack, config(Mode::Pin)).unwrap();
        let board = &pack.boards[0];
        let anchors = &pack.maps[board.map as usize].anchors[board.level as usize];

        // Rett på stedet gir full uttelling.
        let first = session.question().unwrap().feature;
        let effects = session.handle(&pack, Action::Pin(anchors[first as usize]));
        assert_eq!(
            effects[0],
            Effect::Pinned {
                feature: first,
                pin: Pin {
                    meters: 0,
                    points: FULL_POINTS
                }
            }
        );
        assert_eq!(session.phase, Phase::Answered { correct: true });
        // Et trykk til flytter ikke svaret.
        assert!(session.handle(&pack, Action::Pin([0.0, 0.0])).is_empty());
        session.handle(&pack, Action::Next);

        // Langt unna gir ingenting, og teller som feil.
        let second = session.question().unwrap().feature;
        let [x, y] = anchors[second as usize];
        session.handle(&pack, Action::Pin([x + 400_000.0, y]));
        let outcome = session.outcomes[1];
        let pin = outcome.pin.unwrap();
        assert!((pin.meters as f64 - 400_000.0).abs() < 2_000.0, "{pin:?}");
        assert_eq!((pin.points, outcome.solved), (0, false));
        assert_eq!(session.handle(&pack, Action::Next), vec![Effect::Finished]);
        assert_eq!(session.points(), (100, 200));
        assert_eq!(session.first_try_correct(), 1);
    }

    #[test]
    fn points_fall_with_the_distance_and_follow_the_size_of_the_board() {
        let norway = 2_000_000.0;
        assert_eq!(Pin::score(0.0, norway).points, FULL_POINTS);
        assert_eq!(Pin::score(9_000.0, norway).points, FULL_POINTS);
        let mut last = FULL_POINTS;
        for km in [25.0, 50.0, 100.0, 200.0, 400.0, 1_500.0] {
            let points = Pin::score(km * 1000.0, norway).points;
            assert!(points < last, "{km} km ga {points}");
            last = points;
        }
        assert_eq!(last, 0);
        assert!(Pin::score(100_000.0, norway).close());
        assert!(!Pin::score(200_000.0, norway).close());
        // Den samme bommen er verre på et lite brett.
        assert!(Pin::score(50_000.0, 300_000.0).points < Pin::score(50_000.0, norway).points);
        // Et brett uten utstrekning gir ikke null poeng for alt.
        assert!(Pin::score(1_000.0, 0.0).points > 0);
    }

    #[test]
    fn showing_the_answer_gives_no_points() {
        let pack = tiny_pack();
        let mut session = Session::new(&pack, config(Mode::Pin)).unwrap();
        let feature = session.question().unwrap().feature;
        let effects = session.handle(&pack, Action::Skip);
        assert!(effects.contains(&Effect::Reveal { feature }));
        assert_eq!(session.outcomes[0].pin, None);
        assert_eq!(session.points(), (0, 100));
    }

    #[test]
    fn the_same_seed_gives_the_same_round() {
        let pack = tiny_pack();
        let a = Session::new(&pack, config(Mode::Name)).unwrap();
        let b = Session::new(&pack, config(Mode::Name)).unwrap();
        assert_eq!(a.questions, b.questions);
    }
}
