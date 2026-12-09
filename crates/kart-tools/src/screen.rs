//! Tegner spillets skjermer til bilde, uten vindu. En agentøkt har ingen
//! skjerm, så dette er måten å se grensesnittet på. Trykk og rulling kan
//! spilles av før bildet tas, så alle skjermene kan nås.

use anyhow::{Context, Result};
use egui::{Event, Pos2, Rect, vec2};
use kart_core::emblem::Emblems;
use kart_core::pack::Pack;
use kart_core::terrain::Terrain;
use kart_ui::MapRenderer;

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
/// Kantutjevningen kartet tegnes med, som i web-versjonen.
const MAP_SAMPLES: u32 = 4;
/// Kartpakkene i samme rekkefølge som appen bygger dem inn.
const PACKS: [&str; 3] = ["verden-2026", "norge-2026", "norge-natur-2026"];
const TERRAIN: [&str; 2] = ["verden", "norge"];
const EMBLEMS: [&str; 2] = ["verden", "norge"];

/// Noe spilleren gjør før bildet tas.
pub enum Step {
    /// Et trykk, i punkter fra øverst til venstre.
    Tap(Pos2),
    /// Ruller innholdet under pekeren så mange punkter nedover.
    Scroll(f32),
}

pub struct Options {
    /// Skjermen i punkter.
    pub width: u32,
    pub height: u32,
    /// Piksler per punkt.
    pub scale: f32,
    pub dark: bool,
    pub english: bool,
    pub steps: Vec<Step>,
}

pub fn screen(out_path: &str, options: &Options) -> Result<()> {
    let packs = PACKS
        .iter()
        .map(|name| {
            let path = format!("assets/packs/{name}.kartpack");
            Pack::decode(&std::fs::read(&path).with_context(|| path.clone())?)
                .map_err(|error| anyhow::anyhow!("{path}: {error}"))
        })
        .collect::<Result<Vec<_>>>()?;
    let terrain = TERRAIN
        .iter()
        .map(|name| {
            let path = format!("assets/terrain/{name}.kartterreng");
            Terrain::decode(&std::fs::read(&path).with_context(|| path.clone())?)
                .map_err(|error| anyhow::anyhow!("{path}: {error}"))
        })
        .collect::<Result<Vec<_>>>()?;
    let emblems = EMBLEMS
        .iter()
        .map(|name| {
            let path = format!("assets/emblems/{name}.kartemblem");
            Emblems::decode(&std::fs::read(&path).with_context(|| path.clone())?)
                .map_err(|error| anyhow::anyhow!("{path}: {error}"))
        })
        .collect::<Result<Vec<_>>>()?;
    let saved = format!(
        r#"{{"lang":"{}","appearance":"{}","count":10}}"#,
        if options.english { "En" } else { "Nb" },
        if options.dark { "Dark" } else { "Light" },
    );
    let mut app = kart_ui::App::new(packs, terrain, emblems, Some(&saved));

    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        ..Default::default()
    }))
    .map_err(|error| anyhow::anyhow!("fant ingen GPU: {error}"))?;
    let (device, queue) =
        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))?;
    let mut renderer = egui_wgpu::Renderer::new(&device, FORMAT, Default::default());
    renderer
        .callback_resources
        .insert(MapRenderer::new_resolved(&device, FORMAT, MAP_SAMPLES));

    let size = vec2(options.width as f32, options.height as f32);
    let pixels = [
        (size.x * options.scale).round() as u32,
        (size.y * options.scale).round() as u32,
    ];
    let ctx = egui::Context::default();
    let mut time = 0.0;
    // Hver frame får tiden sin, så animasjoner og dobbelttrykk oppfører seg
    // som i appen.
    let mut frame = |events: Vec<Event>, renderer: &mut egui_wgpu::Renderer| {
        time += 0.1;
        let mut input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            time: Some(time),
            events,
            ..Default::default()
        };
        input
            .viewports
            .entry(egui::ViewportId::ROOT)
            .or_default()
            .native_pixels_per_point = Some(options.scale);
        let mut output = ctx.run_ui(input, |ui| app.ui(ui));
        for (id, deltas) in &output.textures_delta.set {
            for delta in deltas {
                renderer.update_texture(&device, &queue, *id, delta);
            }
        }
        output.textures_delta.clear();
        (output.shapes, output.pixels_per_point)
    };

    let settle = 3;
    let mut pointer = Pos2::new(size.x / 2.0, size.y / 2.0);
    let mut last = frame(Vec::new(), &mut renderer);
    for step in &options.steps {
        let modifiers = egui::Modifiers::NONE;
        match step {
            Step::Tap(pos) => {
                pointer = *pos;
                for pressed in [true, false] {
                    let button = Event::PointerButton {
                        pos: pointer,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers,
                    };
                    let moved = Event::PointerMoved(pointer);
                    frame(vec![moved, button], &mut renderer);
                }
            }
            Step::Scroll(down) => {
                let wheel = Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: vec2(0.0, -down),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Unknown,
                    modifiers,
                };
                frame(vec![Event::PointerMoved(pointer), wheel], &mut renderer);
            }
        }
        for _ in 0..settle {
            last = frame(Vec::new(), &mut renderer);
        }
    }
    // Pekeren tas bort, så bildet ikke viser noe som om den holdes over.
    frame(vec![Event::PointerGone], &mut renderer);
    for _ in 0..settle {
        last = frame(Vec::new(), &mut renderer);
    }
    let (shapes, pixels_per_point) = last;
    let jobs = ctx.tessellate(shapes, pixels_per_point);

    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width: pixels[0],
            height: pixels[1],
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = texture.create_view(&Default::default());
    let descriptor = egui_wgpu::ScreenDescriptor {
        size_in_pixels: pixels,
        pixels_per_point,
    };
    let mut encoder = device.create_command_encoder(&Default::default());
    let mut buffers = renderer.update_buffers(&device, &queue, &mut encoder, &jobs, &descriptor);
    let [r, g, b, a] = app.clear_color(options.dark).map(f64::from);
    {
        let mut pass = encoder
            .begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color { r, g, b, a }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            })
            .forget_lifetime();
        renderer.render(&mut pass, &jobs, &descriptor);
    }
    buffers.push(encoder.finish());
    queue.submit(buffers);
    crate::offscreen::save(&device, &queue, &texture, pixels[0], pixels[1], out_path)?;
    println!(
        "{out_path}: {}x{} punkter, {} trinn",
        options.width,
        options.height,
        options.steps.len()
    );
    Ok(())
}
