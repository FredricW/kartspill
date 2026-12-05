//! Spike-appen fra Fase 0: tegner Kartverkets kommuneflater med grenser,
//! med panorering, zoom, trykk og en måler for frametid.

use std::collections::VecDeque;
use std::sync::Arc;

use eframe::egui;
use kart_core::camera::Camera;
use kart_render::{MapRenderer, MeshData, default_color};

/// Kantutjevning i eguis renderpass på skrivebord og iOS. Web har ikke valget.
pub const NATIVE_MSAA: u32 = 4;

static MESH: &[u8] = include_bytes!("../../../assets/spike/kommuner.mesh");

const BENCH_SECONDS: f64 = 8.0;
const SELECTED: [u8; 4] = [235, 94, 40, 255];

pub struct SpikeApp {
    mesh: Arc<MeshData>,
    bounds: ([f32; 2], [f32; 2]),
    camera: Option<Camera>,
    draw_lines: bool,
    selected: Option<u32>,
    pending_colors: Vec<(u32, [u8; 4])>,
    frame_times: VecDeque<f32>,
    frames_drawn: u64,
    bench: Option<Bench>,
    last_bench: Option<String>,
    exit_after_bench: bool,
}

struct Bench {
    started: f64,
    samples: Vec<f32>,
}

impl SpikeApp {
    /// `sample_count` må være det samme som renderpasset egui tegner i.
    pub fn new(cc: &eframe::CreationContext<'_>, sample_count: u32, autobench: bool) -> Self {
        let mesh = Arc::new(MeshData::parse(MESH).expect("ugyldig spike-mesh"));
        let state = cc.wgpu_render_state.as_ref().expect("appen krever wgpu");
        let renderer = MapRenderer::new(
            &state.device,
            &state.queue,
            state.target_format,
            sample_count,
            &mesh,
        );
        state.renderer.write().callback_resources.insert(renderer);
        log::info!(
            "adapter: {:?}, format: {:?}, msaa: {sample_count}",
            state.adapter.get_info(),
            state.target_format
        );

        Self {
            bounds: mesh.bounds(),
            mesh,
            camera: None,
            draw_lines: true,
            selected: None,
            pending_colors: Vec::new(),
            frame_times: VecDeque::new(),
            frames_drawn: 0,
            bench: autobench.then(|| Bench {
                started: -1.0,
                samples: Vec::new(),
            }),
            last_bench: None,
            exit_after_bench: autobench,
        }
    }

    fn handle_input(&mut self, ui: &egui::Ui, response: &egui::Response, rect: egui::Rect) {
        let Some(camera) = self.camera.as_mut() else {
            return;
        };
        let min_scale = Camera::fit(self.bounds.0, self.bounds.1, camera.viewport).scale * 0.5;
        let max_scale = min_scale * 2000.0;
        let local = |pos: egui::Pos2| [pos.x - rect.min.x, pos.y - rect.min.y];
        let middle = [camera.viewport[0] / 2.0, camera.viewport[1] / 2.0];

        let (touch, zoom, hover, wheel, keys) = ui.input(|i| {
            let mut wheel = Vec::new();
            for event in &i.events {
                if let egui::Event::MouseWheel { unit, delta, .. } = event {
                    wheel.push((*unit, *delta));
                }
            }
            let keys = (
                i.key_pressed(egui::Key::Plus) || i.key_pressed(egui::Key::Equals),
                i.key_pressed(egui::Key::Minus),
                i.key_pressed(egui::Key::L),
                i.key_pressed(egui::Key::B),
            );
            (
                i.multi_touch(),
                i.zoom_delta(),
                i.pointer.hover_pos(),
                wheel,
                keys,
            )
        });

        if let Some(touch) = touch {
            // To fingre: egui gir både forflytning og zoom rundt midtpunktet.
            camera.pan([touch.translation_delta.x, touch.translation_delta.y]);
            camera.zoom_about(
                local(touch.center_pos),
                touch.zoom_delta,
                min_scale,
                max_scale,
            );
        } else {
            if response.dragged() {
                let delta = response.drag_delta();
                camera.pan([delta.x, delta.y]);
            }
            if zoom != 1.0 {
                camera.zoom_about(
                    hover.map(local).unwrap_or(middle),
                    zoom,
                    min_scale,
                    max_scale,
                );
            }
        }

        if response.hovered() {
            for (unit, delta) in wheel {
                match unit {
                    // Styreflate: to fingre panorerer.
                    egui::MouseWheelUnit::Point => camera.pan([delta.x, delta.y]),
                    // Rullehjul: zoomer rundt pekeren.
                    _ => camera.zoom_about(
                        hover.map(local).unwrap_or(middle),
                        (delta.y * 0.25).exp(),
                        min_scale,
                        max_scale,
                    ),
                }
            }
        }

        let (zoom_in, zoom_out, toggle_lines, toggle_bench) = keys;
        if zoom_in {
            camera.zoom_about(middle, 1.5, min_scale, max_scale);
        }
        if zoom_out {
            camera.zoom_about(middle, 1.0 / 1.5, min_scale, max_scale);
        }
        if toggle_lines {
            self.draw_lines = !self.draw_lines;
        }
        if toggle_bench && self.bench.is_none() {
            self.bench = Some(Bench {
                started: -1.0,
                samples: Vec::new(),
            });
        }

        if response.clicked()
            && let Some(pos) = response.interact_pointer_pos()
        {
            let hit = self.mesh.feature_at(camera.screen_to_map(local(pos)));
            if let Some(previous) = self.selected.take() {
                self.pending_colors
                    .push((previous, default_color(previous)));
            }
            if let Some(feature) = hit {
                self.pending_colors.push((feature, SELECTED));
                self.selected = Some(feature);
            }
        }
    }

    /// Kjører en fast kamerabevegelse og samler frametider.
    fn run_bench(&mut self, ctx: &egui::Context, now: f64, dt: f32) {
        let Some(bench) = self.bench.as_mut() else {
            return;
        };
        let Some(camera) = self.camera.as_mut() else {
            return;
        };
        if bench.started < 0.0 {
            bench.started = now;
        } else {
            bench.samples.push(dt * 1000.0);
        }
        let t = ((now - bench.started) / BENCH_SECONDS) as f32;
        if t >= 1.0 {
            let mut samples = std::mem::take(&mut bench.samples);
            samples.sort_by(f32::total_cmp);
            let pick = |q: f32| samples[((samples.len() - 1) as f32 * q) as usize];
            let summary = format!(
                "{} frames på {BENCH_SECONDS} s: median {:.2} ms, p99 {:.2} ms, verst {:.2} ms",
                samples.len(),
                pick(0.5),
                pick(0.99),
                pick(1.0)
            );
            log::info!("bench: {summary}");
            println!("bench: {summary}");
            self.last_bench = Some(summary);
            self.bench = None;
            *camera = Camera::fit(self.bounds.0, self.bounds.1, camera.viewport);
            if self.exit_after_bench {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            return;
        }
        // Zoomer inn og ut mens kameraet går i en sirkel over landet.
        let fit = Camera::fit(self.bounds.0, self.bounds.1, camera.viewport);
        let phase = t * std::f32::consts::TAU;
        let zoom = (0.5 - 0.5 * (phase * 2.0).cos()) * 4.0;
        camera.scale = fit.scale * zoom.exp();
        let radius = [
            (self.bounds.1[0] - self.bounds.0[0]) * 0.2,
            (self.bounds.1[1] - self.bounds.0[1]) * 0.2,
        ];
        camera.center = [
            fit.center[0] + radius[0] * phase.cos(),
            fit.center[1] + radius[1] * phase.sin(),
        ];
        ctx.request_repaint();
    }

    fn hud(&self, ui: &egui::Ui, rect: egui::Rect) {
        let mut sorted: Vec<f32> = self.frame_times.iter().copied().collect();
        sorted.sort_by(f32::total_cmp);
        let pick = |q: f32| {
            sorted
                .get(((sorted.len().max(1) - 1) as f32 * q) as usize)
                .copied()
                .unwrap_or(0.0)
        };
        let mut text = format!(
            "{} trekanter, {} linjestykker\nframes tegnet: {}\nsiste {}: median {:.1} ms, p99 {:.1} ms",
            self.mesh.indices.len() / 3,
            if self.draw_lines {
                self.mesh.segments.len()
            } else {
                0
            },
            self.frames_drawn,
            sorted.len(),
            pick(0.5),
            pick(0.99),
        );
        if let Some(feature) = self.selected {
            text += &format!("\nvalgt flate: {feature}");
        }
        if let Some(summary) = &self.last_bench {
            text += &format!("\nbench: {summary}");
        }
        text += "\nB: bench   L: linjer   +/-: zoom";
        let safe = ui.ctx().content_rect();
        let pos = egui::pos2(
            rect.min.x.max(safe.min.x) + 10.0,
            rect.min.y.max(safe.min.y) + 10.0,
        );
        let galley =
            ui.painter()
                .layout_no_wrap(text, egui::FontId::monospace(12.0), egui::Color32::WHITE);
        let background = egui::Rect::from_min_size(pos, galley.size()).expand(6.0);
        ui.painter()
            .rect_filled(background, 6.0, egui::Color32::from_black_alpha(170));
        ui.painter().galley(pos, galley, egui::Color32::WHITE);
    }
}

impl eframe::App for SpikeApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let rect = ui.max_rect();
        let response = ui.allocate_rect(rect, egui::Sense::click_and_drag());
        let viewport = [rect.width().max(1.0), rect.height().max(1.0)];

        match self.camera.as_mut() {
            Some(camera) => camera.viewport = viewport,
            None => self.camera = Some(Camera::fit(self.bounds.0, self.bounds.1, viewport)),
        }

        let (now, dt) = ctx.input(|i| (i.time, i.unstable_dt));
        self.frames_drawn += 1;
        self.frame_times.push_back(dt * 1000.0);
        if self.frame_times.len() > 240 {
            self.frame_times.pop_front();
        }

        self.handle_input(ui, &response, rect);
        self.run_bench(&ctx, now, dt);

        if let Some(camera) = self.camera {
            ui.painter().add(egui_wgpu::Callback::new_paint_callback(
                rect,
                MapCallback {
                    camera,
                    draw_lines: self.draw_lines,
                    colors: std::mem::take(&mut self.pending_colors),
                },
            ));
        }
        self.hud(ui, rect);
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.62, 0.76, 0.86, 1.0]
    }
}

struct MapCallback {
    camera: Camera,
    draw_lines: bool,
    colors: Vec<(u32, [u8; 4])>,
}

impl egui_wgpu::CallbackTrait for MapCallback {
    fn prepare(
        &self,
        _device: &egui_wgpu::wgpu::Device,
        queue: &egui_wgpu::wgpu::Queue,
        screen: &egui_wgpu::ScreenDescriptor,
        _encoder: &mut egui_wgpu::wgpu::CommandEncoder,
        resources: &mut egui_wgpu::CallbackResources,
    ) -> Vec<egui_wgpu::wgpu::CommandBuffer> {
        if let Some(renderer) = resources.get::<MapRenderer>() {
            renderer.set_camera(
                queue,
                &self.camera,
                screen.pixels_per_point,
                1.25 * screen.pixels_per_point,
            );
            for (feature, color) in &self.colors {
                renderer.write_colors(queue, *feature, &[*color]);
            }
        }
        Vec::new()
    }

    fn paint(
        &self,
        _info: egui::PaintCallbackInfo,
        pass: &mut egui_wgpu::wgpu::RenderPass<'static>,
        resources: &egui_wgpu::CallbackResources,
    ) {
        if let Some(renderer) = resources.get::<MapRenderer>() {
            renderer.paint(pass, self.draw_lines);
        }
    }
}
