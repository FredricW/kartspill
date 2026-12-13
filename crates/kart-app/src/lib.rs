//! Appen: eframe-skallet rundt grensesnittet i `kart-ui`.

use eframe::egui;
use kart_core::emblem::Emblems;
use kart_core::pack::Pack;
use kart_core::terrain::Terrain;
use kart_ui::MapRenderer;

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
        Self {
            app,
            #[cfg(target_arch = "wasm32")]
            loader: web::Loader::start(cc.egui_ctx.clone()),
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
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        #[cfg(target_arch = "wasm32")]
        {
            self.loader.pump(&mut self.app);
            self.take_over_from_loading_page();
        }
        self.app.ui(ui);
        #[cfg(target_arch = "wasm32")]
        {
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

    /// Stasjonene ligger i kartpakken og sporene i terrenglagene. De kommer
    /// fra samme kilde, og en stasjon som ikke ligger på et spor som tegnes,
    /// betyr at de to er bygd av ulike utgaver.
    #[test]
    fn every_station_lies_on_the_railway_that_is_drawn() {
        use kart_core::terrain::RoadClass;
        // Sporene er forenklet til 100 meter og lagt på et rutenett.
        const REACH: f32 = 250.0;
        let terrain: Vec<Terrain> = TERRAIN
            .iter()
            .map(|asset| Terrain::decode(asset.bytes).unwrap())
            .collect();
        let mut stations = 0;
        for pack in PACKS.iter().map(|asset| Pack::decode(asset.bytes).unwrap()) {
            let Some(level) = pack.levels.iter().position(|level| level.id == "stasjon") else {
                continue;
            };
            for board in pack
                .boards
                .iter()
                .filter(|board| board.level == level as u32)
            {
                let map = &pack.maps[board.map as usize];
                let region = terrain
                    .iter()
                    .find_map(|terrain| terrain.region_for(&pack.meta.dataset, &map.id))
                    .unwrap();
                let loaded = LoadedTerrain::from_region(region).unwrap();
                let rails: Vec<[f32; 4]> = loaded
                    .roads
                    .iter()
                    .filter(|(class, _)| *class == RoadClass::Rail)
                    .flat_map(|(_, range)| {
                        &loaded.road_segments[range.start as usize..range.end as usize]
                    })
                    .copied()
                    .collect();
                assert!(!rails.is_empty(), "{} har ingen jernbane", map.id);
                for &feature in &board.features {
                    let at = map.anchors[level][feature as usize];
                    let away = rails
                        .iter()
                        .map(|&[ax, ay, bx, by]| {
                            let (dx, dy) = (bx - ax, by - ay);
                            let along = ((at[0] - ax) * dx + (at[1] - ay) * dy)
                                / (dx * dx + dy * dy).max(f32::MIN_POSITIVE);
                            let along = along.clamp(0.0, 1.0);
                            (at[0] - ax - along * dx).hypot(at[1] - ay - along * dy)
                        })
                        .fold(f32::MAX, f32::min);
                    let name = &pack.levels[level].features[feature as usize].names.nb;
                    assert!(away <= REACH, "{name} ligger {away:.0} m fra sporet");
                    stations += 1;
                }
            }
        }
        assert!(stations > 0, "ingen brett spør om stasjoner");
    }
}
