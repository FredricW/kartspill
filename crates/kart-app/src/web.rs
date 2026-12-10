//! Det som bare finnes på web: resten av datafilene hentes etter at appen
//! har startet, og lastesiden gir merket videre til åpningen.

use std::cell::RefCell;
use std::rc::Rc;

use eframe::egui;
use kart_core::emblem::Emblems;
use kart_core::pack::{Pack, fingerprint};
use kart_core::terrain::Terrain;
use kart_ui::Data;
use wasm_bindgen::{JsCast as _, JsValue};
use wasm_bindgen_futures::JsFuture;

use crate::{Asset, EMBLEMS, PACKS, TERRAIN};

#[derive(Clone, Copy)]
enum Kind {
    Pack,
    Terrain,
    Emblems,
}

/// Hvorfor en fil ikke kom.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Failure {
    /// Nettet svarte ikke. Det kan gå neste gang.
    Network,
    /// Filen som kom er ikke den katalogen ble laget av. Da er appen eldre
    /// enn det som ligger på nettet, og siden må lastes på nytt.
    Stale,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Waiting,
    Fetching,
    Done,
}

/// En fil som har kommet, eller ikke: nummeret i [`files`] og utfallet.
type Arrival = (usize, Result<Data, Failure>);

/// Alle filene, og nummeret hver har blant dem av samme slag.
fn files() -> impl Iterator<Item = (Kind, usize, &'static Asset)> {
    let of = |kind: Kind, assets: &'static [Asset]| {
        assets
            .iter()
            .enumerate()
            .map(move |(index, asset)| (kind, index, asset))
    };
    of(Kind::Pack, PACKS)
        .chain(of(Kind::Terrain, TERRAIN))
        .chain(of(Kind::Emblems, EMBLEMS))
}

/// Henter datafilene og gir dem til appen etter hvert som de kommer.
pub struct Loader {
    ctx: egui::Context,
    states: Vec<State>,
    inbox: Rc<RefCell<Vec<Arrival>>>,
    stale: bool,
}

impl Loader {
    pub fn start(ctx: egui::Context) -> Self {
        // Tjenestearbeideren lagrer filene, så appen starter uten nett.
        let urls: js_sys::Array = files()
            .map(|(.., asset)| JsValue::from(asset.url))
            .collect();
        if let Some(keep) = function(&js_sys::global(), "kartKeep") {
            let _ = keep.call1(&JsValue::NULL, &urls);
        }
        let mut loader = Self {
            ctx,
            states: vec![State::Waiting; files().count()],
            inbox: Rc::default(),
            stale: false,
        };
        loader.fetch_waiting();
        loader
    }

    fn fetch_waiting(&mut self) {
        for (number, (kind, _, asset)) in files().enumerate() {
            if self.states[number] != State::Waiting {
                continue;
            }
            self.states[number] = State::Fetching;
            let (inbox, ctx) = (self.inbox.clone(), self.ctx.clone());
            wasm_bindgen_futures::spawn_local(async move {
                let result = fetch(kind, asset).await;
                inbox.borrow_mut().push((number, result));
                ctx.request_repaint();
            });
        }
    }

    /// Gir appen det som har kommet siden sist, og prøver på nytt når
    /// spilleren ber om det.
    pub fn pump(&mut self, app: &mut kart_ui::App) {
        let arrived = std::mem::take(&mut *self.inbox.borrow_mut());
        for (number, result) in arrived {
            let index = files().nth(number).map_or(0, |(_, index, _)| index);
            match result {
                Ok(data) => {
                    self.states[number] = State::Done;
                    app.deliver(index, data);
                }
                Err(failure) => {
                    self.states[number] = State::Waiting;
                    self.stale |= failure == Failure::Stale;
                    app.data_failed();
                }
            }
        }
        if app.take_retry() {
            if self.stale {
                if let Some(window) = web_sys::window() {
                    let _ = window.location().reload();
                }
            } else {
                self.fetch_waiting();
            }
        }
    }
}

async fn fetch(kind: Kind, asset: &'static Asset) -> Result<Data, Failure> {
    let window = web_sys::window().ok_or(Failure::Network)?;
    let response = JsFuture::from(window.fetch_with_str(asset.url))
        .await
        .map_err(|_| Failure::Network)?
        .dyn_into::<web_sys::Response>()
        .map_err(|_| Failure::Network)?;
    if !response.ok() {
        // En fil som ikke finnes lenger er borte for godt. Alt annet kan
        // være forbigående.
        return Err(match response.status() {
            404 | 410 => Failure::Stale,
            _ => Failure::Network,
        });
    }
    let buffer = JsFuture::from(response.array_buffer().map_err(|_| Failure::Network)?)
        .await
        .map_err(|_| Failure::Network)?;
    let bytes = js_sys::Uint8Array::new(&buffer).to_vec();
    if fingerprint(&bytes) != asset.fingerprint {
        log::error!("{} er en annen utgave enn appen venter", asset.url);
        return Err(Failure::Stale);
    }
    match kind {
        Kind::Pack => Pack::decode(&bytes).map(Data::Pack).ok(),
        Kind::Terrain => Terrain::decode(&bytes).map(Data::Terrain).ok(),
        Kind::Emblems => Emblems::decode(&bytes).map(Data::Emblems).ok(),
    }
    .ok_or(Failure::Stale)
}

/// En funksjon nettsiden har lagt på `object`.
pub fn function(object: &JsValue, name: &str) -> Option<js_sys::Function> {
    js_sys::Reflect::get(object, &name.into())
        .ok()?
        .dyn_into()
        .ok()
}

/// Fjerner lastesiden. Gir hvor lenge den har vist merket, i sekunder, og
/// hvor langt kloden er dreid, i radianer. `None` når siden ikke har noen.
pub fn stop_loading_page() -> Option<(f32, f32)> {
    let page = js_sys::Reflect::get(&js_sys::global(), &"kartLoader".into()).ok()?;
    let state = function(&page, "stop")?.call0(&page).ok()?;
    let state = js_sys::Array::from(&state);
    Some((state.get(0).as_f64()? as f32, state.get(1).as_f64()? as f32))
}
