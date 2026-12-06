//! Appen: eframe-skallet rundt grensesnittet i `kart-ui`.

use eframe::egui;
use kart_core::pack::Pack;
use kart_ui::MapRenderer;

/// Kantutjevning. På skrivebord og iOS ligger den i eguis renderpass. På web
/// har ikke eframe valget, så der tegner kartet til sitt eget flerpunktsmål.
pub const MSAA: u32 = 4;

/// Kartpakkene bygges inn, så appen aldri trenger nett.
static PACKS: &[&[u8]] = &[
    include_bytes!("../../../assets/packs/verden-2026.kartpack"),
    include_bytes!("../../../assets/packs/norge-2026.kartpack"),
    include_bytes!("../../../assets/packs/norge-natur-2026.kartpack"),
];

const SETTINGS_KEY: &str = "settings";

pub struct KartApp {
    app: kart_ui::App,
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
            .filter_map(|bytes| match Pack::decode(bytes) {
                Ok(pack) => Some(pack),
                Err(error) => {
                    log::error!("hopper over kartpakke: {error}");
                    None
                }
            })
            .collect();
        let saved = cc
            .storage
            .and_then(|storage| storage.get_string(SETTINGS_KEY));
        Self {
            app: kart_ui::App::new(packs, saved.as_deref()),
        }
    }
}

impl eframe::App for KartApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.app.ui(ui);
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
        label: Some("kartspill"),
        required_limits: wgpu::Limits::downlevel_webgl2_defaults()
            .using_resolution(adapter.limits()),
        ..Default::default()
    }
}
