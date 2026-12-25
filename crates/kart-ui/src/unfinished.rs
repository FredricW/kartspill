//! Den halvferdige runden: det som skal til for å fortsette den etter at
//! spilleren gikk ut av den eller lukket appen.

use kart_core::game::SavedSession;
use kart_core::pack::{Names, Pack};
use serde::{Deserialize, Deserializer, Serialize};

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
}

/// Leser runden for seg. En runde fra en annen versjon av appen som ikke lar
/// seg lese, skal ikke ta med seg innstillingene og resultatene.
pub fn lenient<'de, D: Deserializer<'de>>(from: D) -> Result<Option<Unfinished>, D::Error> {
    let value = serde_json::Value::deserialize(from)?;
    Ok(serde_json::from_value(value).ok())
}
