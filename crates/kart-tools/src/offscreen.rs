//! Tegner et brett fra en kartpakke til bilde, uten vindu. Brukes til å se
//! over dataene og til å måle GPU-tid.

use anyhow::{Context, Result};
use kart_core::camera::Camera;
use kart_core::heights::{Heights, Near};
use kart_core::map::LoadedMap;
use kart_core::pack::{Pack, Section, Side};
use kart_core::sea::Sea;
use kart_core::terrain::{LoadedTerrain, Terrain};
use kart_render::{LineStyle, MapRenderer};
use kart_ui::theme::{self, Palette};
use std::time::Instant;

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const SAMPLES: u32 = 4;

/// Det som kan velges i tillegg til kartpakke, brett og bildefil.
pub struct Options {
    pub width: u32,
    pub height: u32,
    /// Tegn med spillets farger i dette utseendet. Uten tegnes brettet med
    /// faste farger som skiller flatene godt.
    pub palette: Option<&'static Palette>,
    /// Terrengfiler. Lagene til kartet tegnes hvis en av dem har dem.
    pub terrain: Vec<String>,
    pub layers: kart_ui::Layers,
    /// Hvor mye nærmere enn hele brettet.
    pub zoom: f32,
    /// Midten av bildet som andel av brettet, fra øverst til venstre.
    pub at: [f32; 2],
    /// Legg brettet på en klode med samme radius som i spillet, så det
    /// krummer mot kantene. Spillet gir brettet litt mindre plass, så
    /// krumningen er ikke helt den samme. Tidsmålingen bruker et flatt kart.
    pub globe: bool,
    /// Vis kartet i 3D, som i spillet: fjellene får skygger, og kartet lener
    /// seg bakover når utsnittet er nært nok.
    pub raised: bool,
}

pub fn preview(pack_path: &str, board_id: &str, out_path: &str, options: &Options) -> Result<()> {
    let (width, height) = (options.width, options.height);
    let pack =
        Pack::decode(&std::fs::read(pack_path)?).map_err(|error| anyhow::anyhow!("{error}"))?;
    let board = pack
        .boards
        .iter()
        .find(|board| board.id == board_id)
        .with_context(|| format!("fant ikke brettet {board_id}. Brett: {}", ids(&pack)))?;
    let map =
        LoadedMap::from_pack(&pack, board.map as usize).context("kunne ikke pakke ut kartet")?;
    // Et punktbrett tegnes med flatene bak punktene.
    let area_level = pack.area_level(board.level);
    let group: Vec<Option<u32>> = (0..map.unit_count)
        .map(|unit| pack.feature_of(area_level, unit))
        .collect();

    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        ..Default::default()
    }))
    .map_err(|error| anyhow::anyhow!("fant ingen GPU: {error}"))?;
    let (device, queue) =
        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))?;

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

    // Terrenglagene tegnes med spillets farger, så de gir et utseende.
    let mut terrain = None;
    let mut heights = None;
    let mut sea = None;
    for path in &options.terrain {
        let file = Terrain::decode(&std::fs::read(path).with_context(|| path.clone())?)
            .map_err(|error| anyhow::anyhow!("{path}: {error}"))?;
        let map_id = &pack.maps[board.map as usize].id;
        if let Some(region) = file.region_for(&pack.meta.dataset, map_id) {
            terrain = Some(
                LoadedTerrain::from_region(region)
                    .with_context(|| format!("{path} kan ikke pakkes ut"))?,
            );
            let map = region.heights.as_ref().filter(|_| options.raised);
            heights = map.and_then(Heights::from_map);
            let map = region.depths.as_ref().filter(|_| options.raised);
            sea = map.and_then(Sea::from_map);
        }
    }
    let palette = options
        .palette
        .or(terrain.is_some().then_some(&theme::LIGHT));

    let in_board: Vec<bool> = {
        let is_points = area_level != board.level;
        let mut flags = vec![is_points; pack.levels[area_level as usize].features.len()];
        if !is_points {
            board
                .features
                .iter()
                .for_each(|&feature| flags[feature as usize] = true);
        }
        flags
    };
    let started = Instant::now();
    let mut renderer = MapRenderer::new(&device, FORMAT, SAMPLES);
    let raised = if heights.is_some() { 1.0 } else { 0.0 };
    if let Some(heights) = &heights {
        renderer.set_heights(&device, &queue, Some((heights, &map.projection)));
        let palette = palette.unwrap_or(&theme::LIGHT);
        renderer.set_shading(theme::shading(palette, raised));
        renderer.set_sea(&device, &queue, sea.as_ref());
        renderer.set_sea_style(theme::sea(palette, raised, theme::has_oceans(&pack)));
    }
    // Et stillbilde har ingen brikker å samle.
    let still = |_| None;
    renderer.set_map(&device, &queue, &map, still, |sides| {
        match (palette, sides) {
            (Some(palette), sides) => theme::line_style(
                palette,
                sides,
                |unit| group[unit as usize],
                |unit| group[unit as usize].is_some_and(|feature| in_board[feature as usize]),
                board.section == Section::Nature,
            ),
            (None, [Side::Unit(a), Side::Unit(b)]) => (group[a as usize] != group[b as usize])
                .then_some(LineStyle {
                    width: 1.0,
                    color: [70, 78, 92, 255],
                }),
            (None, [Side::Unit(_), Side::Sea] | [Side::Sea, Side::Unit(_)]) => Some(LineStyle {
                width: 0.9,
                color: [58, 78, 104, 255],
            }),
            (None, [Side::Unit(_), Side::Context] | [Side::Context, Side::Unit(_)]) => {
                Some(LineStyle {
                    width: 1.3,
                    color: [70, 78, 92, 255],
                })
            }
            (None, _) => Some(LineStyle {
                width: 0.6,
                color: [150, 156, 160, 255],
            }),
        }
    });
    renderer.set_terrain(&device, &queue, terrain.as_ref());
    if let (Some(terrain), Some(palette)) = (&terrain, palette) {
        let colors = theme::terrain_colors(palette, options.layers, terrain, 1.0 - raised);
        renderer.set_terrain_colors(&queue, &colors);
        renderer.set_roads(
            &device,
            Some(terrain),
            |class| theme::road_style(palette, options.layers, class),
            theme::road_thinning(&map),
            theme::RAIL_TIES,
        );
    }
    // Omgivelsene svinner hen slik de gjør i spillet.
    let fade = theme::fade(&map, board.section == Section::Nature, |unit| {
        group[unit as usize].is_some_and(|feature| in_board[feature as usize])
    });
    renderer.set_fade(&device, &queue, Some(&fade));
    let tints = [
        [168, 213, 162, 255],
        [201, 214, 163, 255],
        [185, 199, 216, 255],
        [216, 195, 165, 255],
        [197, 179, 211, 255],
    ];
    let mut colors: Vec<[u8; 4]> = match palette {
        // Som en runde der ingenting er besvart: naboer har ulik tone, og
        // vann utenfor brettet er gjennomsiktig.
        Some(palette) => {
            let areas = &pack.levels[area_level as usize].features;
            let neighbors = map.arcs.iter().filter_map(|arc| match arc.sides {
                [Side::Unit(a), Side::Unit(b)] => Some((group[a as usize]?, group[b as usize]?)),
                _ => None,
            });
            let tones = kart_core::tint::color_graph(areas.len(), neighbors, 4);
            group
                .iter()
                .map(|feature| match feature {
                    Some(feature) if in_board[*feature as usize] => {
                        palette.tints[tones[*feature as usize] as usize % palette.tints.len()]
                    }
                    Some(feature) if areas[*feature as usize].water => [0; 4],
                    _ => palette.outside_board,
                })
                .chain([palette.context])
                .collect()
        }
        None => group
            .iter()
            .map(|feature| match feature {
                Some(feature) if in_board[*feature as usize] => {
                    tints[*feature as usize % tints.len()]
                }
                _ => [205, 208, 200, 255],
            })
            .chain([[226, 226, 220, 255]])
            .collect(),
    };
    colors.truncate(map.unit_count as usize + 1);
    renderer.set_colors(&queue, &colors);
    let clear = match palette {
        Some(palette) => {
            let [r, g, b, _] = palette.bg.to_array();
            [r, g, b].map(|part| part as f64 / 255.0)
        }
        None => [0.79, 0.87, 0.93],
    };
    wait(&device);
    let upload_ms = started.elapsed().as_secs_f64() * 1000.0;

    let mut bounds = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for (unit, feature) in group.iter().enumerate() {
        if feature.is_some_and(|feature| in_board[feature as usize]) {
            let b = map.unit_bounds[unit];
            bounds = [
                bounds[0].min(b[0]),
                bounds[1].min(b[1]),
                bounds[2].max(b[2]),
                bounds[3].max(b[3]),
            ];
        }
    }
    let mut fit = Camera::fit(
        [bounds[0], bounds[1]],
        [bounds[2], bounds[3]],
        [width as f32, height as f32],
    );
    fit.lean = theme::lean(&map, fit.viewport, raised);
    let mut near = Near::default();
    let mut draw = |camera: &Camera| {
        if let Some(heights) = &heights {
            near.follow(heights, camera, usize::MAX);
            renderer.set_near(&device, &queue, &near);
        }
        renderer.set_camera(&queue, camera, 2.0);
        let mut encoder = device.create_command_encoder(&Default::default());
        renderer.render_resolved(&device, &mut encoder, [width, height], [0.0; 4]);
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &msaa_view,
                    depth_slice: None,
                    resolve_target: Some(&resolved_view),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: clear[0],
                            g: clear[1],
                            b: clear[2],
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
            renderer.paint(&mut pass);
        }
        queue.submit([encoder.finish()]);
    };

    // Mål en fast kamerabevegelse: zoom inn og ut mens kameraet går i en sirkel.
    let mut times = Vec::new();
    let frames = 240;
    for frame in 0..frames {
        let phase = frame as f32 / frames as f32 * std::f32::consts::TAU;
        let mut camera = fit;
        camera.scale = fit.scale * ((0.5 - 0.5 * (phase * 2.0).cos()) * 3.0).exp();
        camera.center = [
            fit.center[0] + (bounds[2] - bounds[0]) * 0.2 * phase.cos(),
            fit.center[1] + (bounds[3] - bounds[1]) * 0.2 * phase.sin(),
        ];
        let started = Instant::now();
        draw(&camera);
        wait(&device);
        times.push(started.elapsed().as_secs_f64() * 1000.0);
    }
    times.sort_by(f64::total_cmp);

    let mut shown = fit;
    if options.globe {
        let half_diagonal = (width as f32 / 2.0).hypot(height as f32 / 2.0);
        shown = shown.on_globe(kart_ui::theme::GLOBE * half_diagonal);
    }
    shown.scale = fit.scale * options.zoom;
    shown.center = [
        bounds[0] + (bounds[2] - bounds[0]) * options.at[0],
        bounds[1] + (bounds[3] - bounds[1]) * options.at[1],
    ];
    draw(&shown);
    save(&device, &queue, &resolved, width, height, out_path)?;
    println!(
        "{out_path}: {} ({}x{}), opplasting {upload_ms:.0} ms, frametid median {:.2} ms, p99 {:.2} ms",
        board.id,
        width,
        height,
        times[times.len() / 2],
        times[times.len() * 99 / 100]
    );
    Ok(())
}

fn ids(pack: &Pack) -> String {
    pack.boards
        .iter()
        .map(|board| board.id.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

fn wait(device: &wgpu::Device) {
    device.poll(wgpu::PollType::wait_indefinitely()).ok();
}

pub fn save(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    width: u32,
    height: u32,
    path: &str,
) -> Result<()> {
    let pixels = read(device, queue, texture, width, height)?;
    write(path, width, height, &[pixels], 1)
}

/// Leser en tekstur tilbake fra skjermkortet, som RGBA rad for rad.
pub fn read(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    width: u32,
    height: u32,
) -> Result<Vec<u8>> {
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
    Ok(pixels)
}

/// Skriver bilder til en PNG-fil. Flere bilder blir en film som går i
/// sløyfe, med `rate` bilder i sekundet.
pub fn write(path: &str, width: u32, height: u32, images: &[Vec<u8>], rate: u16) -> Result<()> {
    let mut encoder = png::Encoder::new(
        std::io::BufWriter::new(std::fs::File::create(path)?),
        width,
        height,
    );
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    if images.len() > 1 {
        encoder.set_animated(images.len() as u32, 0)?;
        encoder.set_frame_delay(1, rate)?;
    }
    let mut writer = encoder.write_header()?;
    for image in images {
        writer.write_image_data(image)?;
    }
    writer.finish()?;
    Ok(())
}
