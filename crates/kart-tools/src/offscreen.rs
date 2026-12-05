//! Tegner kartet til en tekstur uten vindu. Brukes til å kontrollere at
//! rendereren tegner riktig, og til å måle GPU-tid.

use anyhow::{Context, Result};
use kart_core::camera::Camera;
use kart_render::{MapRenderer, MeshData};
use std::time::Instant;

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const SAMPLES: u32 = 4;

pub fn render(mesh_path: &str, out_path: &str, width: u32, height: u32) -> Result<()> {
    let bytes = std::fs::read(mesh_path)?;
    let mesh = MeshData::parse(&bytes).context("ugyldig mesh")?;
    let (min, max) = mesh.bounds();

    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        ..Default::default()
    }))
    .map_err(|error| anyhow::anyhow!("fant ingen GPU: {error}"))?;
    let (device, queue) =
        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))?;
    println!(
        "adapter: {} ({:?})",
        adapter.get_info().name,
        adapter.get_info().backend
    );

    let size = wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    let texture = |sample_count: u32, usage: wgpu::TextureUsages| {
        device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size,
            mip_level_count: 1,
            sample_count,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage,
            view_formats: &[],
        })
    };
    let msaa = texture(SAMPLES, wgpu::TextureUsages::RENDER_ATTACHMENT);
    let resolved = texture(
        1,
        wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
    );
    let msaa_view = msaa.create_view(&Default::default());
    let resolved_view = resolved.create_view(&Default::default());

    let started = Instant::now();
    let renderer = MapRenderer::new(&device, &queue, FORMAT, SAMPLES, &mesh);
    wait(&device);
    println!(
        "opplasting av geometri: {:.1} ms",
        started.elapsed().as_secs_f64() * 1000.0
    );

    let viewport = [width as f32, height as f32];
    let fit = Camera::fit(min, max, viewport);
    let draw = |camera: &Camera, lines: bool| {
        renderer.set_camera(&queue, camera, 1.0, 2.0);
        let mut encoder = device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &msaa_view,
                    depth_slice: None,
                    resolve_target: Some(&resolved_view),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.62,
                            g: 0.76,
                            b: 0.86,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Discard,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            renderer.paint(&mut pass, lines);
        }
        queue.submit([encoder.finish()]);
    };

    // Mål: samme kamerabevegelse som i appen, og vent på GPU-en etter hver frame.
    for (label, lines) in [("flater og grenser", true), ("bare flater", false)] {
        let mut times = Vec::new();
        let frames = 240;
        for frame in 0..frames {
            let phase = frame as f32 / frames as f32 * std::f32::consts::TAU;
            let mut camera = fit;
            camera.scale = fit.scale * ((0.5 - 0.5 * (phase * 2.0).cos()) * 4.0).exp();
            camera.center = [
                fit.center[0] + (max[0] - min[0]) * 0.2 * phase.cos(),
                fit.center[1] + (max[1] - min[1]) * 0.2 * phase.sin(),
            ];
            let started = Instant::now();
            draw(&camera, lines);
            wait(&device);
            times.push(started.elapsed().as_secs_f64() * 1000.0);
        }
        times.sort_by(f64::total_cmp);
        println!(
            "{label}, {width}x{height}, MSAA {SAMPLES}x: median {:.2} ms, p99 {:.2} ms, verst {:.2} ms",
            times[times.len() / 2],
            times[times.len() * 99 / 100],
            times[times.len() - 1]
        );
    }

    // Bilde: hele landet, og et utsnitt zoomet inn.
    for (suffix, camera) in [
        ("", fit),
        ("-zoom", {
            let mut camera = fit;
            camera.zoom_about(
                [viewport[0] * 0.29, viewport[1] * 0.70],
                12.0,
                0.0,
                f32::MAX,
            );
            camera
        }),
    ] {
        draw(&camera, true);
        let path = out_path.replace(".png", &format!("{suffix}.png"));
        save(&device, &queue, &resolved, width, height, &path)?;
        println!("skrev {path}");
    }
    Ok(())
}

fn wait(device: &wgpu::Device) {
    device.poll(wgpu::PollType::wait_indefinitely()).ok();
}

fn save(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    width: u32,
    height: u32,
    path: &str,
) -> Result<()> {
    let row = (width * 4).div_ceil(256) * 256;
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: (row * height) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(row),
                rows_per_image: None,
            },
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
    queue.submit([encoder.finish()]);
    buffer.slice(..).map_async(wgpu::MapMode::Read, |_| {});
    wait(device);
    let data = buffer
        .slice(..)
        .get_mapped_range()
        .map_err(|error| anyhow::anyhow!("kunne ikke lese tilbake: {error:?}"))?;
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    for line in data.chunks(row as usize) {
        pixels.extend_from_slice(&line[..(width * 4) as usize]);
    }
    let mut encoder = png::Encoder::new(
        std::io::BufWriter::new(std::fs::File::create(path)?),
        width,
        height,
    );
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header()?.write_image_data(&pixels)?;
    Ok(())
}
