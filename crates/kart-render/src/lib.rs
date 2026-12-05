//! Tegner et kart med wgpu. Kjenner verken egui, winit eller spillet.
//!
//! Geometrien lastes opp én gang. Zoom og panorering endrer bare en liten
//! uniform, og farge per flate ligger i en tekstur med én piksel per flate.

use kart_core::camera::Camera;
use wgpu::util::DeviceExt as _;

/// Triangulerte flater og grenselinjer, slik `kart-tools spike-mesh` skriver dem.
pub struct MeshData {
    /// `(x, y, flate)` per punkt.
    pub vertices: Vec<FillVertex>,
    pub indices: Vec<u32>,
    /// `(ax, ay, bx, by)` per linjestykke.
    pub segments: Vec<[f32; 4]>,
    pub feature_count: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct FillVertex {
    pub position: [f32; 2],
    pub feature: u32,
}

impl MeshData {
    /// Leser formatet fra `kart-tools spike-mesh`.
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        let count = |i: usize| -> Option<usize> {
            Some(u32::from_le_bytes(bytes.get(i * 4..i * 4 + 4)?.try_into().ok()?) as usize)
        };
        let (vertex_count, index_count, segment_count) = (count(0)?, count(1)?, count(2)?);
        let feature_count = count(3)? as u32;
        let mut offset = 16;
        let mut take = |len: usize| -> Option<&[u8]> {
            let slice = bytes.get(offset..offset + len)?;
            offset += len;
            Some(slice)
        };
        // Bufferen er ikke nødvendigvis justert, så verdiene kopieres ut.
        let vertices = bytemuck::pod_collect_to_vec(take(vertex_count * 12)?);
        let indices = bytemuck::pod_collect_to_vec(take(index_count * 4)?);
        let segments = bytemuck::pod_collect_to_vec(take(segment_count * 16)?);
        Some(Self {
            vertices,
            indices,
            segments,
            feature_count,
        })
    }

    /// Minste og største koordinat blant punktene.
    pub fn bounds(&self) -> ([f32; 2], [f32; 2]) {
        let mut min = [f32::MAX; 2];
        let mut max = [f32::MIN; 2];
        for vertex in &self.vertices {
            for axis in 0..2 {
                min[axis] = min[axis].min(vertex.position[axis]);
                max[axis] = max[axis].max(vertex.position[axis]);
            }
        }
        (min, max)
    }

    /// Flaten som inneholder `point`, funnet ved å prøve hver trekant.
    /// Greit nok for spiken. Fase 2 bruker en romlig indeks.
    pub fn feature_at(&self, point: [f32; 2]) -> Option<u32> {
        let edge = |a: [f32; 2], b: [f32; 2]| {
            (point[0] - a[0]) * (b[1] - a[1]) - (point[1] - a[1]) * (b[0] - a[0])
        };
        self.indices.as_chunks::<3>().0.iter().find_map(|triangle| {
            let [a, b, c] = [0, 1, 2].map(|i| self.vertices[triangle[i] as usize]);
            let (d0, d1, d2) = (
                edge(a.position, b.position),
                edge(b.position, c.position),
                edge(c.position, a.position),
            );
            let inside =
                (d0 >= 0.0 && d1 >= 0.0 && d2 >= 0.0) || (d0 <= 0.0 && d1 <= 0.0 && d2 <= 0.0);
            inside.then_some(a.feature)
        })
    }
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Globals {
    center: [f32; 2],
    clip_per_unit: [f32; 2],
    viewport_px: [f32; 2],
    line_width_px: f32,
    _pad: f32,
}

pub struct MapRenderer {
    fill_pipeline: wgpu::RenderPipeline,
    line_pipeline: wgpu::RenderPipeline,
    bind_group: wgpu::BindGroup,
    globals: wgpu::Buffer,
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    index_count: u32,
    segments: wgpu::Buffer,
    segment_count: u32,
    colors: wgpu::Texture,
    feature_count: u32,
}

impl MapRenderer {
    /// `target_format` og `sample_count` må være de samme som renderpasset
    /// kartet tegnes inn i.
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target_format: wgpu::TextureFormat,
        sample_count: u32,
        mesh: &MeshData,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::include_wgsl!("map.wgsl"));

        let globals = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("map globals"),
            size: size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let feature_count = mesh.feature_count.max(1);
        let colors = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("feature colors"),
            size: wgpu::Extent3d {
                width: feature_count,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("map bind group layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("map bind group"),
            layout: &bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: globals.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(
                        &colors.create_view(&wgpu::TextureViewDescriptor::default()),
                    ),
                },
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("map pipeline layout"),
            bind_group_layouts: &[Some(&bind_group_layout)],
            immediate_size: 0,
        });

        let pipeline = |label: &str,
                        vertex_entry: &str,
                        fragment_entry: &str,
                        buffers: &[Option<wgpu::VertexBufferLayout<'_>>]| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(vertex_entry),
                    compilation_options: Default::default(),
                    buffers,
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState {
                    count: sample_count,
                    ..Default::default()
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fragment_entry),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: target_format,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };

        let fill_pipeline = pipeline(
            "map fill",
            "vs_fill",
            "fs_fill",
            &[Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<FillVertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Uint32],
            })],
        );
        let line_pipeline = pipeline(
            "map lines",
            "vs_line",
            "fs_line",
            &[Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<[f32; 4]>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &wgpu::vertex_attr_array![0 => Float32x4],
            })],
        );

        let buffer = |label: &str, contents: &[u8], usage: wgpu::BufferUsages| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents,
                usage,
            })
        };
        let renderer = Self {
            fill_pipeline,
            line_pipeline,
            bind_group,
            globals,
            vertices: buffer(
                "map vertices",
                bytemuck::cast_slice(&mesh.vertices),
                wgpu::BufferUsages::VERTEX,
            ),
            indices: buffer(
                "map indices",
                bytemuck::cast_slice(&mesh.indices),
                wgpu::BufferUsages::INDEX,
            ),
            index_count: mesh.indices.len() as u32,
            segments: buffer(
                "map segments",
                bytemuck::cast_slice(&mesh.segments),
                wgpu::BufferUsages::VERTEX,
            ),
            segment_count: mesh.segments.len() as u32,
            colors,
            feature_count,
        };

        let initial: Vec<[u8; 4]> = (0..feature_count).map(default_color).collect();
        renderer.write_colors(queue, 0, &initial);
        renderer
    }

    /// Skriver farger for flatene fra og med `first`.
    pub fn write_colors(&self, queue: &wgpu::Queue, first: u32, colors: &[[u8; 4]]) {
        let count = (colors.len() as u32).min(self.feature_count.saturating_sub(first));
        if count == 0 {
            return;
        }
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.colors,
                mip_level: 0,
                origin: wgpu::Origin3d {
                    x: first,
                    y: 0,
                    z: 0,
                },
                aspect: wgpu::TextureAspect::All,
            },
            bytemuck::cast_slice(&colors[..count as usize]),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: None,
                rows_per_image: None,
            },
            wgpu::Extent3d {
                width: count,
                height: 1,
                depth_or_array_layers: 1,
            },
        );
    }

    /// Oppdaterer transformasjonen. `pixels_per_point` gjør om kameraets
    /// skjermpunkter til fysiske piksler.
    pub fn set_camera(
        &self,
        queue: &wgpu::Queue,
        camera: &Camera,
        pixels_per_point: f32,
        line_width_px: f32,
    ) {
        let globals = Globals {
            center: camera.center,
            clip_per_unit: [
                2.0 * camera.scale / camera.viewport[0],
                -2.0 * camera.scale / camera.viewport[1],
            ],
            viewport_px: [
                camera.viewport[0] * pixels_per_point,
                camera.viewport[1] * pixels_per_point,
            ],
            line_width_px,
            _pad: 0.0,
        };
        queue.write_buffer(&self.globals, 0, bytemuck::bytes_of(&globals));
    }

    /// Tegner kartet inn i et renderpass der viewporten alt er satt til kartvisningen.
    pub fn paint(&self, pass: &mut wgpu::RenderPass<'_>, draw_lines: bool) {
        pass.set_bind_group(0, &self.bind_group, &[]);

        pass.set_pipeline(&self.fill_pipeline);
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
        pass.draw_indexed(0..self.index_count, 0, 0..1);

        if draw_lines {
            pass.set_pipeline(&self.line_pipeline);
            pass.set_vertex_buffer(0, self.segments.slice(..));
            pass.draw(0..6, 0..self.segment_count);
        }
    }
}

/// En rolig, entydig farge per flate til vi har ordentlige paletter.
pub fn default_color(feature: u32) -> [u8; 4] {
    let hash = feature.wrapping_mul(2_654_435_761);
    let tone = |shift: u32, base: u32| (base + ((hash >> shift) & 0x3f)) as u8;
    [tone(0, 150), tone(8, 170), tone(16, 140), 255]
}
