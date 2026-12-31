//! Appen: eframe-skallet rundt grensesnittet i `kart-ui`.

use eframe::egui;
use kart_core::emblem::Emblems;
use kart_core::pack::Pack;
use kart_core::terrain::Terrain;
use kart_ui::MapRenderer;

#[cfg(target_os = "ios")]
mod ios;
#[cfg(target_arch = "wasm32")]
mod web;

/// Kantutjevning. På skrivebord og iOS ligger den i eguis renderpass. På web
/// har ikke eframe valget, så der tegner kartet til sitt eget flerpunktsmål.
pub const MSAA: u32 = 4;

/// En datafil appen har med seg.
pub struct Asset {
    /// Hele filen på skrivebord og iOS, så appen aldri trenger nett. På web
    /// er det bare katalogen, altså filen uten geometri og bilder.
    bytes: &'static [u8],
    /// Hvor hele filen ligger, sett fra nettsiden.
    #[cfg(target_arch = "wasm32")]
    url: &'static str,
    /// Fingeravtrykket til hele filen.
    #[cfg(target_arch = "wasm32")]
    fingerprint: u64,
}

// `PACKS`, `TERRAIN` og `EMBLEMS`, laget av `build.rs`. Kartene finner sine
// egne terrenglag og emblemer i dem.
include!(concat!(env!("OUT_DIR"), "/assets.rs"));

const SETTINGS_KEY: &str = "settings";

pub struct KartApp {
    app: kart_ui::App,
    /// Henter resten av datafilene.
    #[cfg(target_arch = "wasm32")]
    loader: web::Loader,
    /// Henter adresser og ruter når spilleren ber om det.
    #[cfg(target_arch = "wasm32")]
    online: web::Online,
    /// Følger posisjonen, når nettleseren kan gi den.
    #[cfg(target_arch = "wasm32")]
    gps: Option<web::Gps>,
    #[cfg(target_os = "ios")]
    gps: ios::Gps,
    /// Holder skjermen våken under en reise, når nettleseren kan.
    #[cfg(target_arch = "wasm32")]
    awake: Option<web::Awake>,
    #[cfg(target_os = "ios")]
    awake: ios::Awake,
    /// Lastesiden har gitt merket videre til åpningen.
    #[cfg(target_arch = "wasm32")]
    handed_over: bool,
    /// Det som sist ble lagt i `window.kartTextFields`.
    #[cfg(target_arch = "wasm32")]
    text_fields: Vec<f32>,
    /// Om nettsiden sist fikk mørk bakgrunn. `None` før første frame.
    #[cfg(target_arch = "wasm32")]
    page_dark: Option<bool>,
}

impl KartApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let state = cc.wgpu_render_state.as_ref().expect("appen krever wgpu");
        let renderer = if cfg!(target_arch = "wasm32") {
            MapRenderer::new_resolved(&state.device, state.target_format, MSAA)
        } else {
            MapRenderer::new(&state.device, state.target_format, MSAA)
        };
        state.renderer.write().callback_resources.insert(renderer);
        log::info!("adapter: {}", state.adapter.get_info().name);

        let packs = PACKS
            .iter()
            .filter_map(|asset| match Pack::decode(asset.bytes) {
                Ok(pack) => Some(pack),
                Err(error) => {
                    log::error!("hopper over kartpakke: {error}");
                    None
                }
            })
            .collect();
        let terrain = TERRAIN
            .iter()
            .filter_map(|asset| match Terrain::decode(asset.bytes) {
                Ok(terrain) => Some(terrain),
                Err(error) => {
                    log::error!("hopper over terrenglag: {error}");
                    None
                }
            })
            .collect();
        let emblems = EMBLEMS
            .iter()
            .filter_map(|asset| match Emblems::decode(asset.bytes) {
                Ok(emblems) => Some(emblems),
                Err(error) => {
                    log::error!("hopper over emblemer: {error}");
                    None
                }
            })
            .collect();
        let saved = cc
            .storage
            .and_then(|storage| storage.get_string(SETTINGS_KEY));
        #[allow(unused_mut)]
        let mut app = kart_ui::App::new(packs, terrain, emblems, saved.as_deref());
        #[cfg(target_arch = "wasm32")]
        app.await_data();
        #[cfg(target_arch = "wasm32")]
        app.offer_online();
        #[cfg(target_arch = "wasm32")]
        let gps = web::Gps::new(cc.egui_ctx.clone());
        #[cfg(target_arch = "wasm32")]
        if gps.is_some() {
            app.offer_position();
        }
        #[cfg(target_os = "ios")]
        app.offer_position();
        Self {
            app,
            #[cfg(target_arch = "wasm32")]
            loader: web::Loader::start(cc.egui_ctx.clone()),
            #[cfg(target_arch = "wasm32")]
            online: web::Online::new(cc.egui_ctx.clone()),
            #[cfg(target_arch = "wasm32")]
            gps,
            #[cfg(target_os = "ios")]
            gps: ios::Gps::new(),
            #[cfg(target_arch = "wasm32")]
            awake: web::Awake::new(cc.egui_ctx.clone()),
            #[cfg(target_os = "ios")]
            awake: ios::Awake::new(),
            #[cfg(target_arch = "wasm32")]
            handed_over: false,
            #[cfg(target_arch = "wasm32")]
            text_fields: Vec::new(),
            #[cfg(target_arch = "wasm32")]
            page_dark: None,
        }
    }
}

#[cfg(target_arch = "wasm32")]
impl KartApp {
    /// Legger tekstfeltenes rektangler i `window.kartTextFields`, som
    /// `[venstre, topp, høyre, bunn, …]` i CSS-piksler fra lerretets hjørne.
    /// Nettsiden bruker dem til å åpne tastaturet på iOS.
    fn publish_text_fields(&mut self, ctx: &egui::Context) {
        let fields: Vec<f32> = ctx
            .data(|data| data.get_temp::<kart_ui::TextFields>(egui::Id::NULL))
            .unwrap_or_default()
            .0
            .iter()
            .flat_map(|rect| [rect.min.x, rect.min.y, rect.max.x, rect.max.y])
            .collect();
        if fields == self.text_fields {
            return;
        }
        let array = js_sys::Float32Array::from(fields.as_slice());
        let _ = js_sys::Reflect::set(&js_sys::global(), &"kartTextFields".into(), &array);
        self.text_fields = fields;
    }

    /// Gir nettsiden spillets bakgrunnsfarge når utseendet skifter, så feltene
    /// nettleseren tegner rundt siden får samme farge.
    fn publish_background(&mut self, ctx: &egui::Context) {
        let dark = ctx.global_style().visuals.dark_mode;
        if self.page_dark == Some(dark) {
            return;
        }
        self.page_dark = Some(dark);
        let [r, g, b, _] = self
            .app
            .clear_color(dark)
            .map(|part| (part * 255.0).round() as u8);
        let color = format!("#{r:02x}{g:02x}{b:02x}");
        if let Some(set) = web::function(&js_sys::global(), "kartSetBackground") {
            let _ = set.call2(&wasm_bindgen::JsValue::NULL, &color.into(), &dark.into());
        }
    }

    /// Lastesiden tegner merket mens appen hentes. Når åpningen begynner,
    /// tar den over merket der lastesiden slapp det.
    fn take_over_from_loading_page(&mut self) {
        if self.handed_over || self.app.warming() {
            return;
        }
        self.handed_over = true;
        if let Some((shown, turn)) = web::stop_loading_page() {
            self.app.carry_opening(shown, turn);
        }
    }
}

impl eframe::App for KartApp {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        #[cfg(target_arch = "wasm32")]
        {
            self.loader.pump(&mut self.app);
            self.online.pump(&mut self.app);
            if let Some(gps) = &mut self.gps {
                gps.pump(&mut self.app);
            }
            self.take_over_from_loading_page();
        }
        #[cfg(target_os = "ios")]
        self.gps.pump(&mut self.app, ui.ctx());
        self.app.set_day(today());
        self.app.ui(ui);
        // eframe lagrer hvert halve minutt. Et svar lagres med en gang, så
        // runden kan fortsette selv om appen blir lukket rett etterpå.
        if self.app.take_unsaved()
            && let Some(storage) = frame.storage_mut()
        {
            storage.set_string(SETTINGS_KEY, self.app.save());
            storage.flush();
        }
        #[cfg(target_os = "ios")]
        self.awake.pump(self.app.wants_awake());
        #[cfg(target_arch = "wasm32")]
        {
            if let Some(awake) = &mut self.awake {
                awake.pump(self.app.wants_awake());
            }
            self.publish_text_fields(ui.ctx());
            self.publish_background(ui.ctx());
        }
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        storage.set_string(SETTINGS_KEY, self.app.save());
    }

    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        self.app.clear_color(visuals.dark_mode)
    }
}

/// Dagene siden 1970. Dagen skifter ved midnatt i UTC, som er klokken ett
/// eller to om natten i Norge, så en sen kveld er fortsatt samme dag.
fn today() -> u32 {
    #[cfg(target_arch = "wasm32")]
    let seconds = js_sys::Date::now() / 1000.0;
    #[cfg(not(target_arch = "wasm32"))]
    let seconds = std::time::SystemTime::UNIX_EPOCH
        .elapsed()
        .map_or(0.0, |since| since.as_secs_f64());
    (seconds / 86_400.0) as u32
}

/// Ber bare om det rendereren trenger. Standardgrensene i wgpu er høyere enn
/// det iOS-simulatoren tilbyr, og da nekter den å lage en enhet.
pub fn device_descriptor(
    adapter: &eframe::egui_wgpu::wgpu::Adapter,
) -> eframe::egui_wgpu::wgpu::DeviceDescriptor<'static> {
    use eframe::egui_wgpu::wgpu;
    wgpu::DeviceDescriptor {
        label: Some("stedsans"),
        required_limits: wgpu::Limits::downlevel_webgl2_defaults()
            .using_resolution(adapter.limits()),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kart_core::heights::Heights;
    use kart_core::terrain::LoadedTerrain;

    /// Et kart finner lagene sine på navnet. Et navn som er skrevet feil gir
    /// et kart uten terreng og veier, og ingen feilmelding.
    #[test]
    fn every_map_has_terrain_that_fits_it() {
        let packs: Vec<Pack> = PACKS
            .iter()
            .map(|asset| Pack::decode(asset.bytes).unwrap())
            .collect();
        let terrain: Vec<Terrain> = TERRAIN
            .iter()
            .map(|asset| Terrain::decode(asset.bytes).unwrap())
            .collect();
        for pack in &packs {
            for map in &pack.maps {
                let regions: Vec<_> = terrain
                    .iter()
                    .filter_map(|terrain| terrain.region_for(&pack.meta.dataset, &map.id))
                    .collect();
                let name = format!("{}/{}", pack.meta.dataset, map.id);
                assert_eq!(regions.len(), 1, "{name} skal ha ett sett terrenglag");
                let loaded = LoadedTerrain::from_region(regions[0]).unwrap();
                // Uten høyder kan ikke kartet vises i 3D. De må dekke det.
                let heights = (regions[0].heights.as_ref())
                    .and_then(Heights::from_map)
                    .unwrap_or_else(|| panic!("{} mangler høyder", map.id));
                assert!(heights.highest > 100.0, "{} er flatt", map.id);
                assert!(!loaded.indices.is_empty(), "{name} har tomme terrenglag");
                // Lagene er klippet mot landet på kartet, så de ligger innenfor
                // det. Veiene i Norge går over bruer, men ikke ut av kartet.
                let slack = regions[0].unit;
                let [min_x, min_y, max_x, max_y] = map.bounds;
                let inside = |point: [f32; 2]| {
                    point[0] >= min_x - slack
                        && point[0] <= max_x + slack
                        && point[1] >= min_y - slack
                        && point[1] <= max_y + slack
                };
                for &point in &loaded.positions {
                    assert!(
                        inside(point),
                        "{name} har terreng utenfor kartet ved {point:?}"
                    );
                }
                assert!(!loaded.roads.is_empty(), "{name} har ingen veier");
                for &[from_x, from_y, to_x, to_y] in &loaded.road_segments {
                    for point in [[from_x, from_y], [to_x, to_y]] {
                        assert!(
                            inside(point),
                            "{name} har en vei utenfor kartet ved {point:?}"
                        );
                    }
                }
            }
        }
        for name in terrain
            .iter()
            .flat_map(|terrain| &terrain.regions)
            .flat_map(|region| &region.maps)
        {
            let known = packs.iter().any(|pack| {
                pack.maps
                    .iter()
                    .any(|map| *name == format!("{}/{}", pack.meta.dataset, map.id))
            });
            assert!(known, "terrenglagene viser til {name}, som ikke finnes");
        }
    }

    /// Sporene som tegnes på kartene i en pakke, per kart: jernbanen i
    /// terrenglagene.
    fn rails(pack: &Pack) -> Vec<Vec<[f32; 4]>> {
        use kart_core::terrain::RoadClass;
        let terrain: Vec<Terrain> = TERRAIN
            .iter()
            .map(|asset| Terrain::decode(asset.bytes).unwrap())
            .collect();
        pack.maps
            .iter()
            .map(|map| {
                let region = terrain
                    .iter()
                    .find_map(|terrain| terrain.region_for(&pack.meta.dataset, &map.id))
                    .unwrap();
                let loaded = LoadedTerrain::from_region(region).unwrap();
                loaded
                    .roads
                    .iter()
                    .filter(|(class, _)| *class == RoadClass::Rail)
                    .flat_map(|(_, range)| {
                        &loaded.road_segments[range.start as usize..range.end as usize]
                    })
                    .copied()
                    .collect()
            })
            .collect()
    }

    /// Avstanden fra et punkt til det nærmeste sporet.
    fn off_the_rails(rails: &[[f32; 4]], at: [f32; 2]) -> f32 {
        rails
            .iter()
            .map(|&[ax, ay, bx, by]| kart_core::geo::segment_distance(at, [ax, ay], [bx, by]))
            .fold(f32::MAX, f32::min)
    }

    /// Sporene er forenklet til 100 meter og lagt på et rutenett.
    const ON_THE_RAILS: f32 = 250.0;

    /// Stasjonene ligger i kartpakken og sporene i terrenglagene. De kommer
    /// fra samme kilde, og en stasjon som ikke ligger på et spor som tegnes,
    /// betyr at de to er bygd av ulike utgaver.
    #[test]
    fn every_station_lies_on_the_railway_that_is_drawn() {
        let mut stations = 0;
        for pack in PACKS.iter().map(|asset| Pack::decode(asset.bytes).unwrap()) {
            let Some(level) = pack.levels.iter().position(|level| level.id == "stasjon") else {
                continue;
            };
            let rails = rails(&pack);
            for board in pack
                .boards
                .iter()
                .filter(|board| board.level == level as u32)
            {
                let map = &pack.maps[board.map as usize];
                let rails = &rails[board.map as usize];
                assert!(!rails.is_empty(), "{} har ingen jernbane", map.id);
                for &feature in &board.features {
                    let away = off_the_rails(rails, map.anchors[level][feature as usize]);
                    let name = &pack.levels[level].features[feature as usize].names.nb;
                    assert!(away <= ON_THE_RAILS, "{name} ligger {away:.0} m fra sporet");
                    stations += 1;
                }
            }
        }
        assert!(stations > 0, "ingen brett spør om stasjoner");
    }

    /// Banene det spørres om er de samme sporene som terrenglagene tegner,
    /// så en bane ligger oppå sporet sitt når begge vises.
    #[test]
    fn every_railway_line_follows_the_railway_that_is_drawn() {
        use kart_core::map::LoadedLines;
        let mut lines = 0;
        for pack in PACKS.iter().map(|asset| Pack::decode(asset.bytes).unwrap()) {
            let Some(level) = pack.levels.iter().position(|level| level.id == "bane") else {
                continue;
            };
            assert!(pack.levels[level].lines, "banene er ikke streker");
            let rails = rails(&pack);
            for (map, rails) in rails.iter().enumerate() {
                let loaded = LoadedLines::from_pack(&pack, map, level as u32).unwrap();
                for (feature, parts) in loaded.features.iter().enumerate() {
                    let name = &pack.levels[level].features[feature].names.nb;
                    assert!(!parts.is_empty(), "{name} har ingen strek");
                    // Hvert fjerde punkt er nok til å se at de følger hverandre.
                    for &at in parts.iter().flatten().step_by(4) {
                        let away = off_the_rails(rails, at);
                        assert!(away <= ON_THE_RAILS, "{name} går {away:.0} m fra sporet");
                    }
                    // Etikettpunktet står på streken.
                    let anchor = pack.maps[map].anchors[level][feature];
                    assert!(off_the_rails(rails, anchor) <= ON_THE_RAILS);
                    lines += 1;
                }
            }
        }
        assert!(lines > 0, "ingen pakke har baner");
    }
}
