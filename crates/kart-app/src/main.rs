#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result {
    use kart_app::{NATIVE_MSAA, SpikeApp};

    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    let autobench = std::env::var_os("KART_BENCH").is_some();

    let mut options = eframe::NativeOptions {
        multisampling: NATIVE_MSAA as u16,
        viewport: eframe::egui::ViewportBuilder::default()
            .with_app_id("no.fredricw.kartspill")
            .with_inner_size([1100.0, 800.0]),
        ..Default::default()
    };
    // Be bare om det rendereren trenger. Standardgrensene i wgpu er høyere enn
    // det iOS-simulatoren tilbyr, og da nekter den å lage en enhet.
    if let eframe::egui_wgpu::WgpuSetup::CreateNew(setup) = &mut options.wgpu_options.wgpu_setup {
        setup.device_descriptor = std::sync::Arc::new(|adapter| {
            use eframe::egui_wgpu::wgpu;
            wgpu::DeviceDescriptor {
                label: Some("kartspill"),
                required_limits: wgpu::Limits::downlevel_webgl2_defaults()
                    .using_resolution(adapter.limits()),
                ..Default::default()
            }
        });
    }
    // Uten vsync viser målingen hvor mye det er å gå på.
    if std::env::var_os("KART_NOVSYNC").is_some() {
        options.wgpu_options.surface.present_mode =
            eframe::egui_wgpu::wgpu::PresentMode::AutoNoVsync;
    }

    eframe::run_native(
        "Kartspill",
        options,
        Box::new(move |cc| Ok(Box::new(SpikeApp::new(cc, NATIVE_MSAA, autobench)))),
    )
}

#[cfg(target_arch = "wasm32")]
fn main() {
    use eframe::wasm_bindgen::JsCast as _;
    use kart_app::SpikeApp;

    eframe::WebLogger::init(log::LevelFilter::Info).ok();
    wasm_bindgen_futures::spawn_local(async {
        let canvas = web_sys::window()
            .and_then(|window| window.document())
            .and_then(|document| document.get_element_by_id("kart"))
            .and_then(|element| element.dyn_into::<web_sys::HtmlCanvasElement>().ok())
            .expect("fant ikke lerretet #kart");
        // eframe på web har ikke MSAA i sitt eget renderpass.
        let result = eframe::WebRunner::new()
            .start(
                canvas,
                eframe::WebOptions::default(),
                Box::new(|cc| Ok(Box::new(SpikeApp::new(cc, 1, false)))),
            )
            .await;
        if let Err(error) = result {
            log::error!("kunne ikke starte: {error:?}");
        }
    });
}
