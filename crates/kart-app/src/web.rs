//! Det som bare finnes på web: resten av datafilene hentes etter at appen
//! har startet, og lastesiden gir merket videre til åpningen.

use std::cell::RefCell;
use std::rc::Rc;

use eframe::egui;
use kart_core::emblem::Emblems;
use kart_core::pack::{Pack, fingerprint};
use kart_core::terrain::Terrain;
use kart_ui::{Data, File};
use wasm_bindgen::{JsCast as _, JsValue};
use wasm_bindgen_futures::JsFuture;

use crate::{Asset, EMBLEMS, PACKS, TERRAIN};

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

/// Alle filene: hvilken fil appen kjenner hver som, og hvor den ligger.
fn files() -> impl Iterator<Item = (File, &'static Asset)> {
    let of = |file: fn(usize) -> File, assets: &'static [Asset]| {
        assets
            .iter()
            .enumerate()
            .map(move |(index, asset)| (file(index), asset))
    };
    of(File::Pack, PACKS)
        .chain(of(File::Terrain, TERRAIN))
        .chain(of(File::Emblems, EMBLEMS))
}

/// Henter datafilene og gir dem til appen etter hvert som de kommer.
pub struct Loader {
    ctx: egui::Context,
    states: Vec<State>,
    inbox: Rc<RefCell<Vec<Arrival>>>,
    /// En fil som kom, var fra en nyere versjon enn appen.
    stale: bool,
    /// Tjenestearbeideren har fått vite at alle filene er hentet.
    kept: bool,
}

impl Loader {
    pub fn start(ctx: egui::Context) -> Self {
        let mut loader = Self {
            ctx,
            states: vec![State::Waiting; files().count()],
            inbox: Rc::default(),
            stale: false,
            kept: false,
        };
        loader.fetch_waiting();
        loader
    }

    fn fetch_waiting(&mut self) {
        for (number, (file, asset)) in files().enumerate() {
            if self.states[number] != State::Waiting {
                continue;
            }
            self.states[number] = State::Fetching;
            let (inbox, ctx) = (self.inbox.clone(), self.ctx.clone());
            wasm_bindgen_futures::spawn_local(async move {
                let result = fetch(file, asset).await;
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
            let Some((file, _)) = files().nth(number) else {
                continue;
            };
            match result {
                Ok(data) => {
                    self.states[number] = State::Done;
                    app.deliver(file, data);
                }
                Err(failure) => {
                    self.states[number] = State::Waiting;
                    self.stale |= failure == Failure::Stale;
                    app.data_failed(file);
                }
            }
        }
        // Tjenestearbeideren lagrer filene når alle har kommet, så appen
        // starter uten nett. Før det ville den hentet dem en gang til.
        if !self.kept && self.states.iter().all(|state| *state == State::Done) {
            self.kept = true;
            let urls: js_sys::Array = files().map(|(_, asset)| JsValue::from(asset.url)).collect();
            if let Some(keep) = function(&js_sys::global(), "kartKeep") {
                let _ = keep.call1(&JsValue::NULL, &urls);
            }
        }
        if app.take_retry() {
            // En nyere versjon ligger på nettet. Siden lastes på nytt én
            // gang. Hjelper ikke det, hentes filene som vanlig.
            let reloading = std::mem::take(&mut self.stale)
                && function(&js_sys::global(), "kartReload")
                    .and_then(|reload| reload.call0(&JsValue::NULL).ok())
                    .is_some_and(|reloading| reloading.is_truthy());
            if !reloading {
                self.fetch_waiting();
            }
        }
    }
}

async fn fetch(file: File, asset: &'static Asset) -> Result<Data, Failure> {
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
    match file {
        File::Pack(_) => Pack::decode(&bytes).map(Data::Pack).ok(),
        File::Terrain(_) => Terrain::decode(&bytes).map(Data::Terrain).ok(),
        File::Emblems(_) => Emblems::decode(&bytes).map(Data::Emblems).ok(),
    }
    .ok_or(Failure::Stale)
}

/// Et svar som kom, med nummeret til forespørselen. `None` når det ikke gjorde
/// det.
type Answer = (u64, Option<String>);

/// Henter adresser og ruter fra nettet når spilleren ber om det.
pub struct Online {
    ctx: egui::Context,
    inbox: Rc<RefCell<Vec<Answer>>>,
}

impl Online {
    pub fn new(ctx: egui::Context) -> Self {
        Self {
            ctx,
            inbox: Rc::default(),
        }
    }

    /// Gir appen svarene som har kommet, og sender det den ber om.
    pub fn pump(&mut self, app: &mut kart_ui::App) {
        let answers = std::mem::take(&mut *self.inbox.borrow_mut());
        for (id, text) in answers {
            app.answer(id, text.as_deref());
        }
        let Some(request) = app.take_request() else {
            return;
        };
        let (inbox, ctx) = (self.inbox.clone(), self.ctx.clone());
        wasm_bindgen_futures::spawn_local(async move {
            let text = text(&request.url).await;
            inbox.borrow_mut().push((request.id, text));
            ctx.request_repaint();
        });
    }
}

/// Teksten på en nettadresse, også når den kommer med en feilstatus. Der står
/// det hva som var galt.
async fn text(url: &str) -> Option<String> {
    let response = JsFuture::from(web_sys::window()?.fetch_with_str(url)).await;
    let response = response.ok()?.dyn_into::<web_sys::Response>().ok()?;
    JsFuture::from(response.text().ok()?)
        .await
        .ok()?
        .as_string()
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

/// Det nettleseren sier om posisjonen.
enum Fix {
    At {
        lon: f64,
        lat: f64,
        accuracy: f32,
    },
    /// Spilleren sa nei, eller nettleseren fant den ikke.
    Failed,
}

/// Følger posisjonen med nettleserens geolocation, men bare mens appen vil
/// ha den. Nettleseren spør spilleren første gang.
pub struct Gps {
    ctx: egui::Context,
    inbox: Rc<RefCell<Vec<Fix>>>,
    /// Nummeret nettleseren ga følgingen, og funksjonene den kaller.
    watch: Option<(i32, Callbacks)>,
}

/// Posisjonene og feilene kommer som vanlige JavaScript-objekter. Typene
/// for dem er ustabile i web-sys.
type Callbacks = (
    wasm_bindgen::closure::Closure<dyn FnMut(JsValue)>,
    wasm_bindgen::closure::Closure<dyn FnMut(JsValue)>,
);

/// Feilkoden nettleseren gir når spilleren sier nei.
const PERMISSION_DENIED: f64 = 1.0;

/// Tallet `name` på `object`.
fn number(object: &JsValue, name: &str) -> Option<f64> {
    js_sys::Reflect::get(object, &name.into()).ok()?.as_f64()
}

impl Gps {
    /// `None` når nettleseren ikke kan gi posisjonen.
    pub fn new(ctx: egui::Context) -> Option<Self> {
        geolocation()?;
        Some(Self {
            ctx,
            inbox: Rc::default(),
            watch: None,
        })
    }

    pub fn pump(&mut self, app: &mut kart_ui::App) {
        for fix in self.inbox.borrow_mut().drain(..) {
            match fix {
                Fix::At { lon, lat, accuracy } => app.set_position(lon, lat, accuracy),
                Fix::Failed => app.position_failed(),
            }
        }
        match (app.wants_position(), self.watch.is_some()) {
            (true, false) => self.start(),
            (false, true) => {
                if let (Some((id, _)), Some(geolocation)) = (self.watch.take(), geolocation()) {
                    geolocation.clear_watch(id);
                }
            }
            _ => {}
        }
    }

    fn start(&mut self) {
        use wasm_bindgen::closure::Closure;
        let Some(geolocation) = geolocation() else {
            return;
        };
        let (inbox, ctx) = (self.inbox.clone(), self.ctx.clone());
        let found = Closure::<dyn FnMut(JsValue)>::new(move |position: JsValue| {
            let Ok(coords) = js_sys::Reflect::get(&position, &"coords".into()) else {
                return;
            };
            let (Some(lon), Some(lat), Some(accuracy)) = (
                number(&coords, "longitude"),
                number(&coords, "latitude"),
                number(&coords, "accuracy"),
            ) else {
                return;
            };
            inbox.borrow_mut().push(Fix::At {
                lon,
                lat,
                accuracy: accuracy as f32,
            });
            ctx.request_repaint();
        });
        let (inbox, ctx) = (self.inbox.clone(), self.ctx.clone());
        let failed = Closure::<dyn FnMut(JsValue)>::new(move |error: JsValue| {
            // En posisjon som ikke kom i tide, kommer kanskje neste gang. Et
            // nei er et nei.
            if number(&error, "code") == Some(PERMISSION_DENIED) {
                inbox.borrow_mut().push(Fix::Failed);
                ctx.request_repaint();
            }
        });
        let options = web_sys::PositionOptions::new();
        options.set_enable_high_accuracy(true);
        options.set_maximum_age(2000);
        let id = geolocation.watch_position_with_error_callback_and_options(
            found.as_ref().unchecked_ref(),
            Some(failed.as_ref().unchecked_ref()),
            &options,
        );
        match id {
            Ok(id) => self.watch = Some((id, (found, failed))),
            Err(_) => self.inbox.borrow_mut().push(Fix::Failed),
        }
    }
}

fn geolocation() -> Option<web_sys::Geolocation> {
    web_sys::window()?.navigator().geolocation().ok()
}

/// Holder skjermen våken med Screen Wake Lock, men bare mens appen vil det.
/// Nettleseren slipper låsen når siden skjules, så den bes om på nytt når
/// siden synes igjen. Typene for den er ustabile i web-sys.
pub struct Awake {
    lock: Rc<RefCell<Lock>>,
    /// Ber om et nytt bilde når siden skjules eller synes igjen.
    _visibility: wasm_bindgen::closure::Closure<dyn FnMut()>,
}

#[derive(Default)]
struct Lock {
    wanted: bool,
    /// En forespørsel er sendt og ikke besvart.
    asking: bool,
    /// Nettleseren sa nei. Appen spør ikke igjen før den har sluppet låsen.
    refused: bool,
    /// Låsen nettleseren ga, en `WakeLockSentinel`.
    sentinel: Option<JsValue>,
}

impl Awake {
    /// `None` når nettleseren ikke kan holde skjermen våken.
    pub fn new(ctx: egui::Context) -> Option<Self> {
        wake_lock()?;
        let visibility = wasm_bindgen::closure::Closure::<dyn FnMut()>::new(move || {
            ctx.request_repaint();
        });
        web_sys::window()?
            .document()?
            .add_event_listener_with_callback(
                "visibilitychange",
                visibility.as_ref().unchecked_ref(),
            )
            .ok()?;
        Some(Self {
            lock: Rc::default(),
            _visibility: visibility,
        })
    }

    pub fn pump(&mut self, wanted: bool) {
        let mut lock = self.lock.borrow_mut();
        lock.wanted = wanted;
        // Nettleseren slipper låsen selv når siden skjules.
        if lock.sentinel.as_ref().is_some_and(|sentinel| {
            js_sys::Reflect::get(sentinel, &"released".into())
                .ok()
                .and_then(|r| r.as_bool())
                != Some(false)
        }) {
            lock.sentinel = None;
        }
        if !wanted {
            lock.refused = false;
            if let Some(sentinel) = lock.sentinel.take() {
                release(&sentinel);
            }
            return;
        }
        if lock.sentinel.is_some() || lock.asking || lock.refused || hidden() {
            return;
        }
        let Some(promise) = request_screen_lock() else {
            lock.refused = true;
            return;
        };
        lock.asking = true;
        drop(lock);
        let state = self.lock.clone();
        wasm_bindgen_futures::spawn_local(async move {
            let result = JsFuture::from(promise).await;
            let mut lock = state.borrow_mut();
            lock.asking = false;
            match result {
                // Appen kan ha sluppet låsen mens den ble bedt om.
                Ok(sentinel) if lock.wanted => lock.sentinel = Some(sentinel),
                Ok(sentinel) => release(&sentinel),
                Err(_) => lock.refused = true,
            }
        });
    }
}

fn wake_lock() -> Option<JsValue> {
    let navigator = web_sys::window()?.navigator();
    let wake_lock = js_sys::Reflect::get(&navigator, &"wakeLock".into()).ok()?;
    (!wake_lock.is_undefined() && !wake_lock.is_null()).then_some(wake_lock)
}

/// `navigator.wakeLock.request("screen")`.
fn request_screen_lock() -> Option<js_sys::Promise> {
    let wake_lock = wake_lock()?;
    let request: js_sys::Function = js_sys::Reflect::get(&wake_lock, &"request".into())
        .ok()?
        .dyn_into()
        .ok()?;
    request
        .call1(&wake_lock, &"screen".into())
        .ok()?
        .dyn_into()
        .ok()
}

fn release(sentinel: &JsValue) {
    let release = js_sys::Reflect::get(sentinel, &"release".into())
        .ok()
        .and_then(|release| release.dyn_into::<js_sys::Function>().ok());
    if let Some(release) = release {
        // Svaret er et løfte som ingen trenger å vente på.
        let _ = release.call0(sentinel);
    }
}

fn hidden() -> bool {
    web_sys::window()
        .and_then(|window| window.document())
        .is_none_or(|document| document.hidden())
}
