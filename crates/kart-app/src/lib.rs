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
        if let Ok(set) = js_sys::Reflect::get(&js_sys::global(), &"kartSetBackground".into()) {
            if let Ok(set) = wasm_bindgen::JsCast::dyn_into::<js_sys::Function>(set) {
                let _ = set.call1(&wasm_bindgen::JsValue::NULL, &color.into());
            }
        }
    }
}

impl eframe::App for KartApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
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
        label: Some("kartspill"),
        required_limits: wgpu::Limits::downlevel_webgl2_defaults()
            .using_resolution(adapter.limits()),
        ..Default::default()
    }
}
