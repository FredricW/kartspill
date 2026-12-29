//! Den halvferdige runden: det som skal til for å fortsette den etter at
//! spilleren gikk ut av den eller lukket appen.

use kart_core::game::SavedSession;
use kart_core::journey::Journey;
use kart_core::pack::{Names, Pack};
use serde::{Deserialize, Deserializer, Serialize};

use crate::route::Key;
use crate::sheet::Way;

/// Appen husker én halvferdig runde. En ny runde tar plassen når det første
/// svaret er gitt.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Unfinished {
    pub dataset: String,
    /// Utgaven av datasettet. En runde fortsetter bare på kartet den begynte
    /// på.
    pub valid_from: String,
    pub board: String,
    /// Navnet på brettet. Et veibrett finnes ikke før ruten er regnet ut, så
    /// forsiden kan ikke slå det opp.
    pub name: Names,
    /// Kodene til stedene ruten går mellom, når runden er på et veibrett.
    pub route: Option<(String, String)>,
    /// Navnet på den lagrede ruten, når runden går mellom adresser.
    #[serde(default)]
    pub saved_route: Option<String>,
    /// Spilleren skriver svarene.
    pub typing: bool,
    /// Den minste effekten på et kraftbrett, i kilowatt. 0 når brettet er
    /// helt. Spilleren kan ha flyttet grensen siden runden begynte.
    #[serde(default)]
    pub least_power: u32,
    /// Sekundene som er spilt.
    pub seconds: f64,
    /// Der nålene ble satt i «Plasser», med koden til stedet.
    pub placed: Vec<(String, [f32; 2])>,
    /// Kodene til stoppene på en reise med den virkelige posisjonen, i
    /// rekkefølge og med stoppet den begynte på. Tom i alle andre runder.
    #[serde(default)]
    pub live: Vec<String>,
    pub session: SavedSession,
}

impl Unfinished {
    /// Pakken runden spilles på, hvis appen fortsatt har utgaven.
    pub fn pack<'a>(&self, packs: impl IntoIterator<Item = &'a Pack>) -> Option<usize> {
        packs.into_iter().position(|pack| {
            pack.meta.dataset == self.dataset && pack.meta.valid_from == self.valid_from
        })
    }

    /// Brettet runden spilles på. Et veibrett finnes først når ruten er lagt.
    pub fn board(&self, pack: &Pack) -> Option<usize> {
        pack.boards.iter().position(|board| board.id == self.board)
    }

    /// Ruten runden går langs, når den er på et veibrett.
    pub(crate) fn key(&self) -> Option<Key> {
        Key::remembered(&self.route, &self.saved_route)
    }

    pub(crate) fn way(&self) -> Way {
        Way::of(self.session.mode, !self.live.is_empty())
    }

    /// Reisen runden går langs, når den følger den virkelige posisjonen.
    /// `whole` er reisen på hele brettet. Gir `None` når den ikke går innom
    /// de samme stoppene lenger.
    pub fn journey(&self, pack: &Pack, board: usize, whole: Journey) -> Option<Journey> {
        // Et spørsmål for hvert stopp etter det første.
        if self.live.len() != self.session.questions.len() + 1 {
            return None;
        }
        let board = &pack.boards[board];
        let features = &pack.levels[board.level as usize].features;
        let find = |code: &String| {
            let mut on_board = board.features.iter().copied();
            on_board.find(|&feature| features[feature as usize].code == *code)
        };
        let stops: Vec<u32> = self.live.iter().map(find).collect::<Option<_>>()?;
        whole.through(&stops)
    }

    /// Tar ut spørsmålene om stoppene spilleren passerte mens runden var
    /// lukket. De er verken riktige eller gale. `rest` er reisen som er igjen,
    /// se [`kart_core::journey::Locator::onward`].
    pub fn pass_to(&mut self, rest: &Journey) {
        let passed = self.live.len().saturating_sub(rest.stops.len());
        if passed == 0 {
            return;
        }
        let next = self.session.outcomes.len();
        self.live.drain(next..next + passed);
        self.session.questions.drain(next..next + passed);
        self.session.misses = 0;
        self.session.mistaken = None;
    }
}

/// Leser runden for seg. En runde fra en annen versjon av appen som ikke lar
/// seg lese, skal ikke ta med seg innstillingene og resultatene.
pub fn lenient<'de, D: Deserializer<'de>>(from: D) -> Result<Option<Unfinished>, D::Error> {
    let value = serde_json::Value::deserialize(from)?;
    Ok(serde_json::from_value(value).ok())
}
