#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result {
    use kart_app::{KartApp, NATIVE_MSAA};

    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    let mut options = eframe::NativeOptions {
        multisampling: NATIVE_MSAA as u16,
        viewport: eframe::egui::ViewportBuilder::default()
            .with_app_id("no.fredricw.kartspill")
            .with_inner_size([1000.0, 760.0])
            .with_min_inner_size([340.0, 480.0]),
        ..Default::default()
    };
    if let eframe::egui_wgpu::WgpuSetup::CreateNew(setup) = &mut options.wgpu_options.wgpu_setup {
        setup.device_descriptor = std::sync::Arc::new(kart_app::device_descriptor);
    }

    eframe::run_native(
        "Kartspill",
        options,
        Box::new(|cc| Ok(Box::new(KartApp::new(cc, NATIVE_MSAA)))),
    )
}

#[cfg(target_arch = "wasm32")]
fn main() {
    use eframe::wasm_bindgen::JsCast as _;
    use kart_app::KartApp;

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
                Box::new(|cc| Ok(Box::new(KartApp::new(cc, 1)))),
            )
            .await;
        if let Err(error) = result {
            log::error!("kunne ikke starte: {error:?}");
        }
    });
}
