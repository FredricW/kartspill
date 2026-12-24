#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result {
    use kart_app::{KartApp, MSAA};

    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    // Ikonet er merket fra forsiden. `just icons` tegner det.
    let icon = include_bytes!("../../../platforms/web/icon-512.png");
    let icon = eframe::icon_data::from_png_bytes(icon).expect("ikonet er en gyldig png");
    let mut options = eframe::NativeOptions {
        multisampling: MSAA as u16,
        viewport: eframe::egui::ViewportBuilder::default()
            .with_app_id("no.fredricw.stedsans")
            .with_icon(icon)
            .with_inner_size([1000.0, 760.0])
            .with_min_inner_size([340.0, 480.0]),
        ..Default::default()
    };
    if let eframe::egui_wgpu::WgpuSetup::CreateNew(setup) = &mut options.wgpu_options.wgpu_setup {
        setup.device_descriptor = std::sync::Arc::new(kart_app::device_descriptor);
    }

    // eframe vet ikke hvor filene til en app ligger på iOS, og lagrer
    // ingenting uten en sti.
    #[cfg(target_os = "ios")]
    {
        options.persistence_path = std::env::home_dir()
            .map(|home| home.join("Library/Application Support/no.fredricw.stedsans/app.ron"));
        options.persist_window = false;
    }

    eframe::run_native(
        "Stedsans",
        options,
        Box::new(|cc| Ok(Box::new(KartApp::new(cc)))),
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
        let result = eframe::WebRunner::new()
            .start(
                canvas,
                eframe::WebOptions::default(),
                Box::new(|cc| Ok(Box::new(KartApp::new(cc)))),
            )
            .await;
        if let Err(error) = result {
            log::error!("kunne ikke starte: {error:?}");
            // Lastesiden skal ikke stå og dreie når ingenting kommer.
            let failed = js_sys::Reflect::get(&js_sys::global(), &"kartFailed".into());
            if let Ok(Ok(failed)) = failed.map(|failed| failed.dyn_into::<js_sys::Function>()) {
                let _ = failed.call0(&eframe::wasm_bindgen::JsValue::NULL);
            }
        }
    });
}
