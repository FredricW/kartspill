//! Appen: eframe-skallet rundt grensesnittet i `kart-ui`.

use eframe::egui;
use kart_core::pack::Pack;
use kart_ui::MapRenderer;

/// Kantutjevning i eguis renderpass på skrivebord og iOS. Web har ikke valget.
pub const NATIVE_MSAA: u32 = 4;

/// Kartpakkene bygges inn, så appen aldri trenger nett.
static PACKS: &[&[u8]] = &[
    include_bytes!("../../../assets/packs/europa-2026.kartpack"),
    include_bytes!("../../../assets/packs/norge-2026.kartpack"),
];

const SETTINGS_KEY: &str = "settings";

pub struct KartApp {
    app: kart_ui::App,
}

impl KartApp {
    /// `sample_count` må være det samme som renderpasset egui tegner i.
    pub fn new(cc: &eframe::CreationContext<'_>, sample_count: u32) -> Self {
        let state = cc.wgpu_render_state.as_ref().expect("appen krever wgpu");
        let renderer = MapRenderer::new(&state.device, state.target_format, sample_count);
        state.renderer.write().callback_resources.insert(renderer);
        log::info!(
            "adapter: {}, msaa: {sample_count}",
            state.adapter.get_info().name
        );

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

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        self.app.clear_color()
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
