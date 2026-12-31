//! Tegner spillets skjermer til bilde, uten vindu. En agentøkt har ingen
//! skjerm, så dette er måten å se grensesnittet på. Trykk og rulling kan
//! spilles av før bildet tas, så alle skjermene kan nås.
//!
//! Tiden går bare når et trinn flytter den. Etter hvert trinn får skjermen
//! falle til ro, så bildet viser den slik den blir stående. Med ro på null
//! og en ventetid kan bildet tas midt i en bevegelse, og en film viser hele.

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
const PACKS: [&str; 7] = [
    "verden-2026",
    "usa-2026",
    "norge-2026",
    "norge-bydeler-2026",
    "norge-natur-2026",
    "verden-natur-2026",
    "svalbard-2026",
];
const TERRAIN: [&str; 6] = [
    "verden",
    "usa",
    "norge",
    "norge-bydeler",
    "verden-natur",
    "svalbard",
];
const EMBLEMS: [&str; 2] = ["verden", "norge"];

/// Noe spilleren gjør før bildet tas.
pub enum Step {
    /// Et trykk, i punkter fra øverst til venstre.
    Tap(Pos2),
    /// En finger som drar fra ett punkt til et annet og slipper i fart.
    Drag(Pos2, Pos2),
    /// Skriver en tekst i feltet som sist ble trykket på.
    Type(String),
    /// Ruller innholdet under pekeren så mange punkter nedover.
    Scroll(f32),
    /// Zoomer kartet så mange ganger rundt midten av skjermen.
    Zoom(f32),
    /// Lar så mange sekunder gå.
    Wait(f32),
    /// Setter hvor lenge skjermen får falle til ro etter trinnene som følger.
    Settle(f32),
    /// Enheten er her, som lengde- og breddegrad. Appen får vite at den kan
    /// få posisjonen.
    Position([f64; 2]),
    /// Enheten flytter seg i rett linje hit på så mange sekunder, med en ny
    /// posisjon hvert sekund, mens tiden går.
    Travel([f64; 2], f32),
    /// Så mange dager går, så det som skal øves på kommer.
    Days(u32),
}

/// Der enheten er på vei, mens tiden går.
struct Gps {
    from: [f64; 2],
    to: [f64; 2],
    start: f64,
    seconds: f64,
    /// Tiden den siste posisjonen ble gitt.
    fixed: f64,
}

/// Sekundene mellom posisjonene, som fra en mobil.
const FIX_EVERY: f64 = 1.0;

/// Sekundene skjermen får falle til ro om ikke annet er valgt. Åpningen og
/// begynnelsen av en runde rekker å bli ferdige.
const SETTLE: f32 = 2.5;
/// Sekundene mellom bildene når tiden går.
const TICK: f32 = 1.0 / 60.0;
/// Bildene en finger bruker på å dra.
const DRAG_FRAMES: usize = 9;
/// Bildene per sekund i en film.
const FILM_RATE: u16 = 30;

pub struct Options {
    /// Skjermen i punkter.
    pub width: u32,
    pub height: u32,
    /// Piksler per punkt.
    pub scale: f32,
    pub dark: bool,
    pub english: bool,
    /// Vis kartet i 2D i stedet for 3D.
    pub flat: bool,
    /// Appen kan hente adresser og ruter fra nettet, som på web.
    pub online: bool,
    pub steps: Vec<Step>,
    /// Lag en film av så mange sekunder etter trinnene, i stedet for ett bilde.
    pub film: Option<f32>,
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
        r#"{{"lang":"{}","appearance":"{}","view":"{}","count":10}}"#,
        if options.english { "En" } else { "Nb" },
        if options.dark { "Dark" } else { "Light" },
        if options.flat { "Flat" } else { "Raised" },
    );
    let mut app = kart_ui::App::new(packs, terrain, emblems, Some(&saved));
    let located = options
        .steps
        .iter()
        .any(|step| matches!(step, Step::Position(_) | Step::Travel(..)));
    if located {
        app.offer_position();
    }
    if options.online {
        app.offer_online();
    }
    let gps: std::cell::RefCell<Option<Gps>> = std::cell::RefCell::new(None);
    let app_clear = app.clear_color(options.dark).map(f64::from);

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
    let clock = std::cell::Cell::new(0.0f64);
    let day = std::cell::Cell::new(0u32);
    // Hvert bilde flytter tiden, så bevegelser og dobbelttrykk oppfører seg
    // som i appen.
    let mut frame = |seconds: f32, events: Vec<Event>, renderer: &mut egui_wgpu::Renderer| {
        clock.set(clock.get() + f64::from(seconds));
        let time = clock.get();
        app.set_day(day.get());
        // Tiden på skjermen står mens svaret hentes.
        if let Some(request) = app.take_request() {
            app.answer(request.id, download(&request.url).as_deref());
        }
        if let Some(gps) = gps.borrow_mut().as_mut()
            && time - gps.fixed >= FIX_EVERY
        {
            gps.fixed = time;
            let t = ((time - gps.start) / gps.seconds.max(1e-6)).clamp(0.0, 1.0);
            let at = [0, 1].map(|axis| gps.from[axis] + (gps.to[axis] - gps.from[axis]) * t);
            app.set_position(at[0], at[1], 10.0);
        }
        let mut input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            time: Some(time),
            predicted_dt: seconds,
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
    let mut settle = SETTLE;
    let mut pointer = Pos2::new(size.x / 2.0, size.y / 2.0);
    let mut last = frame(TICK, Vec::new(), &mut renderer);
    // Ro som settes før første trinn, gjelder også åpningen.
    if let Some(Step::Settle(seconds)) = options.steps.first() {
        settle = *seconds;
    }
    last = pass(&mut frame, settle, &mut renderer).unwrap_or(last);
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
                    last = frame(TICK, vec![moved, button], &mut renderer);
                }
                last = pass(&mut frame, settle, &mut renderer).unwrap_or(last);
            }
            Step::Drag(from, to) => {
                // Som på en telefon: berøringen og pekeren den gir.
                let touch = |phase, pos| Event::Touch {
                    device_id: egui::TouchDeviceId(0),
                    id: egui::TouchId(0),
                    phase,
                    pos,
                    force: None,
                };
                let button = |pressed, pos| Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers,
                };
                let down = vec![
                    touch(egui::TouchPhase::Start, *from),
                    Event::PointerMoved(*from),
                    button(true, *from),
                ];
                frame(TICK, down, &mut renderer);
                for step in 1..=DRAG_FRAMES {
                    let at = from.lerp(*to, step as f32 / DRAG_FRAMES as f32);
                    let moved = vec![touch(egui::TouchPhase::Move, at), Event::PointerMoved(at)];
                    frame(TICK, moved, &mut renderer);
                }
                pointer = *to;
                let up = vec![
                    touch(egui::TouchPhase::End, *to),
                    button(false, *to),
                    Event::PointerGone,
                ];
                last = frame(TICK, up, &mut renderer);
                last = pass(&mut frame, settle, &mut renderer).unwrap_or(last);
            }
            Step::Type(text) => {
                last = frame(TICK, vec![Event::Text(text.clone())], &mut renderer);
                last = pass(&mut frame, settle, &mut renderer).unwrap_or(last);
            }
            Step::Scroll(down) => {
                let wheel = Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: vec2(0.0, -down),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Unknown,
                    modifiers,
                };
                last = frame(
                    TICK,
                    vec![Event::PointerMoved(pointer), wheel],
                    &mut renderer,
                );
                last = pass(&mut frame, settle, &mut renderer).unwrap_or(last);
            }
            Step::Zoom(factor) => {
                pointer = Pos2::new(options.width as f32, options.height as f32) / 2.0;
                last = frame(
                    TICK,
                    vec![Event::PointerMoved(pointer), Event::Zoom(*factor)],
                    &mut renderer,
                );
                last = pass(&mut frame, settle, &mut renderer).unwrap_or(last);
            }
            Step::Wait(seconds) => last = pass(&mut frame, *seconds, &mut renderer).unwrap_or(last),
            Step::Settle(seconds) => settle = *seconds,
            Step::Days(days) => {
                day.set(day.get() + days);
                last = frame(TICK, Vec::new(), &mut renderer);
            }
            Step::Position(at) => {
                *gps.borrow_mut() = Some(Gps {
                    from: *at,
                    to: *at,
                    start: 0.0,
                    seconds: 0.0,
                    fixed: f64::MIN,
                });
                last = frame(TICK, Vec::new(), &mut renderer);
            }
            Step::Travel(to, seconds) => {
                let now = clock.get();
                if let Some(gps) = gps.borrow_mut().as_mut() {
                    let from = gps.to;
                    *gps = Gps {
                        from,
                        to: *to,
                        start: now,
                        seconds: f64::from(*seconds),
                        fixed: f64::MIN,
                    };
                }
                last = pass(&mut frame, *seconds, &mut renderer).unwrap_or(last);
            }
        }
    }
    // Pekeren tas bort, så bildet ikke viser noe som om den holdes over.
    if settle > 0.0 {
        frame(TICK, vec![Event::PointerGone], &mut renderer);
        last = pass(&mut frame, settle, &mut renderer).unwrap_or(last);
    }

    let texture = target(&device, pixels);
    let draw = |drawn: Drawn, renderer: &mut egui_wgpu::Renderer| {
        let to = (&texture, pixels, app_clear);
        paint(&device, &queue, renderer, &ctx, to, drawn)
    };

    match options.film {
        None => {
            let image = draw(last, &mut renderer)?;
            crate::offscreen::write(out_path, pixels[0], pixels[1], &[image], FILM_RATE)?;
            println!(
                "{out_path}: {}x{} punkter, {} trinn",
                options.width,
                options.height,
                options.steps.len()
            );
        }
        Some(seconds) => {
            let count = (seconds * f32::from(FILM_RATE)).round().max(1.0) as usize;
            let mut images = vec![draw(last, &mut renderer)?];
            for _ in 1..count {
                let shapes = frame(1.0 / f32::from(FILM_RATE), Vec::new(), &mut renderer);
                images.push(draw(shapes, &mut renderer)?);
            }
            crate::offscreen::write(out_path, pixels[0], pixels[1], &images, FILM_RATE)?;
            println!(
                "{out_path}: film på {} bilder, {}x{} punkter",
                images.len(),
                options.width,
                options.height
            );
        }
    }
    Ok(())
}

/// Teksten på en nettadresse, hentet med `curl`.
fn download(url: &str) -> Option<String> {
    let mut curl = std::process::Command::new("curl");
    curl.args(["--silent", "--compressed", "--max-time", "60", url]);
    let answer = curl
        .output()
        .ok()
        .filter(|answer| answer.status.success())?;
    String::from_utf8(answer.stdout).ok()
}

/// Det ett bilde tegner, og pikslene per punkt.
type Drawn = (Vec<egui::epaint::ClippedShape>, f32);

/// Sidene i ikonet, i punkter. Merket er like stort som på forsiden, så
/// strekene får samme tykkelse mot kloden.
const ICON_POINTS: f32 = 44.0;
/// Bildefilene med ikonet, og sidene deres i piksler.
const ICONS: [(&str, u32); 3] = [
    ("icon-180.png", 180),
    ("icon-192.png", 192),
    ("icon-512.png", 512),
];

/// Tegner ikonet til appen, merket fra forsiden, til bildefilene i `dir`.
pub fn icons(dir: &str) -> Result<()> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter = pollster::block_on(instance.request_adapter(&Default::default()))
        .map_err(|error| anyhow::anyhow!("fant ingen GPU: {error}"))?;
    let (device, queue) =
        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))?;
    let mut renderer = egui_wgpu::Renderer::new(&device, FORMAT, Default::default());
    let palette = &kart_ui::theme::LIGHT;
    let size = vec2(ICON_POINTS, ICON_POINTS);
    for (name, side) in ICONS {
        let ctx = egui::Context::default();
        let rect = Rect::from_min_size(Pos2::ZERO, size);
        let mut input = egui::RawInput {
            screen_rect: Some(rect),
            ..Default::default()
        };
        input
            .viewports
            .entry(egui::ViewportId::ROOT)
            .or_default()
            .native_pixels_per_point = Some(side as f32 / ICON_POINTS);
        let mut output = ctx.run_ui(input, |ui| kart_ui::app_icon(ui.painter(), rect, palette));
        for (id, deltas) in &output.textures_delta.set {
            for delta in deltas {
                renderer.update_texture(&device, &queue, *id, delta);
            }
        }
        output.textures_delta.clear();
        let pixels = [side, side];
        let texture = target(&device, pixels);
        let clear = palette.bg.to_normalized_gamma_f32().map(f64::from);
        let drawn = (output.shapes, output.pixels_per_point);
        let to = (&texture, pixels, clear);
        let image = paint(&device, &queue, &mut renderer, &ctx, to, drawn)?;
        let path = format!("{dir}/{name}");
        crate::offscreen::write(&path, side, side, &[image], FILM_RATE)?;
        println!("{path}: {side}x{side} piksler");
    }
    Ok(())
}

/// Flaten et bilde tegnes til.
fn target(device: &wgpu::Device, pixels: [u32; 2]) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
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
    })
}

/// Tegner ett bilde til flaten `to`, som er teksturen, størrelsen i piksler
/// og bakgrunnsfargen, og gir pikslene.
fn paint(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    renderer: &mut egui_wgpu::Renderer,
    ctx: &egui::Context,
    (texture, pixels, [r, g, b, a]): (&wgpu::Texture, [u32; 2], [f64; 4]),
    (shapes, pixels_per_point): Drawn,
) -> Result<Vec<u8>> {
    let view = texture.create_view(&Default::default());
    let jobs = ctx.tessellate(shapes, pixels_per_point);
    let descriptor = egui_wgpu::ScreenDescriptor {
        size_in_pixels: pixels,
        pixels_per_point,
    };
    let mut encoder = device.create_command_encoder(&Default::default());
    let mut buffers = renderer.update_buffers(device, queue, &mut encoder, &jobs, &descriptor);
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
    crate::offscreen::read(device, queue, texture, pixels[0], pixels[1])
}

/// Lar tiden gå i små steg, og gir det siste bildet.
fn pass(
    frame: &mut impl FnMut(f32, Vec<Event>, &mut egui_wgpu::Renderer) -> Drawn,
    seconds: f32,
    renderer: &mut egui_wgpu::Renderer,
) -> Option<Drawn> {
    let mut last = None;
    for _ in 0..(seconds / TICK).round() as usize {
        last = Some(frame(TICK, Vec::new(), renderer));
    }
    last
}
