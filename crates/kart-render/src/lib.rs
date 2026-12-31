//! Tegner et kart med wgpu. Kjenner verken egui, winit eller spillet.
//!
//! Geometrien lastes opp én gang per kart. Zoom og panorering endrer bare en
//! liten uniform, og farge per enhet ligger i en tekstur med én piksel per enhet.
//! Terrenglagene tegnes på samme måte, med én piksel per lag. Veiene er
//! streker som grensene, og ligger mellom terrenglagene og grensene.
//!
//! To ting beveger seg på et ferdig kart. En enhet som bytter farge kan gjøre
//! det fra et punkt og utover, se [`MapRenderer::set_color_change`]. Og rundt
//! noen av enhetene kan det tegnes et omriss med streker som vandrer, se
//! [`MapRenderer::set_outline`].

use std::ops::Range;

use kart_core::camera::{Camera, GRID_CELL};
use kart_core::fade::Fade;
use kart_core::heights::{self, DETAILS, Heights, Near, TILE, Tile};
use kart_core::map::{CONTEXT, LoadedMap};
use kart_core::outline::Ring;
use kart_core::pack::Side;
use kart_core::projection::Projection;
use kart_core::sea::Sea;
use kart_core::snow;
use kart_core::terrain::{LoadedTerrain, RoadClass};
use std::sync::Arc;
use wgpu::util::DeviceExt as _;

/// Hvordan en grense eller en vei tegnes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LineStyle {
    /// Bredde i skjermpunkter.
    pub width: f32,
    pub color: [u8; 4],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct FillVertex {
    position: [f32; 2],
    unit: u32,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct LineInstance {
    segment: [f32; 4],
    width: f32,
    color: [u8; 4],
}

/// Et linjestykke i jernbanen eller kraftnettet. Svillene og hullene ligger med fast avstand langs
/// sporet, så stykket må vite hvor langt ute på sporet det begynner.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct RailInstance {
    segment: [f32; 4],
    width: f32,
    color: [u8; 4],
    /// Avstanden langs sporet til der stykket begynner, i kartenheter.
    along: f32,
    /// Lengden av hullene i en stiplet strek, i skjermpunkter. Null for
    /// jernbanen, som har sviller der hullene ville vært.
    gap: f32,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct OutlineInstance {
    segment: [f32; 4],
    /// Hvor langt rundt ringen stykket begynner og slutter, fra 0 til 1.
    turns: [f32; 2],
    /// Lengden av ringen stykket hører til, i kartenheter.
    ring: f32,
    /// Hvor bredt kanten kan tegnes her, fra 0 til 1.
    weight: f32,
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
struct Globals {
    center: [f32; 2],
    clip_per_unit: [f32; 2],
    viewport_px: [f32; 2],
    pixels_per_point: f32,
    curve: f32,
    fade_origin: [f32; 2],
    fade_per_unit: [f32; 2],
    gather_origin: [f32; 2],
    gather_per_unit: f32,
    gathered: f32,
    anchor_origin: [f32; 2],
    anchor_size: [f32; 2],
    floods: [[f32; 4]; FLOODS],
    outline_color: [f32; 4],
    outline_width: f32,
    outline_period: f32,
    outline_dash: f32,
    outline_phase: f32,
    flood_edge: f32,
    glint_strength: f32,
    glint_origin: [f32; 2],
    glint_radius: f32,
    glint_width: f32,
    road_width: f32,
    tie_period: f32,
    tie_fade: f32,
    tie_thick: f32,
    tie_reach: f32,
    relief_strength: f32,
    relief_origin: [f32; 2],
    relief_per_unit: [f32; 2],
    sun: [f32; 3],
    relief_steep: f32,
    relief_level: f32,
    lift_level: f32,
    tilt: [f32; 2],
    eye: f32,
    lift: f32,
    overscan: [f32; 2],
    relief_glow: f32,
    relief_cell: f32,
    /// Fyller ut til en firedel av størrelsen skyggeren regner med.
    padding: [f32; 2],
    near_scale: [[f32; 4]; DETAILS],
    near_window: [[f32; 4]; DETAILS],
    snow: [f32; 4],
    finest: f32,
    gullies: f32,
    shadow: f32,
    depth: f32,
    haze: f32,
    rock: f32,
    padding_after: [f32; 2],
    sea_shallow: [f32; 4],
    sea_deep: [f32; 4],
    sea_origin: [f32; 2],
    sea_per_unit: [f32; 2],
    sea_fade_origin: [f32; 2],
    sea_fade_per_unit: [f32; 2],
    sea_relief: f32,
    sea_glitter: f32,
    padding_last: [f32; 2],
}

impl Globals {
    /// Det samme uten det som ikke har noe å si for lyset over terrenget.
    fn for_light(&self) -> Self {
        let mut kept: Self = bytemuck::Zeroable::zeroed();
        kept.center = self.center;
        kept.clip_per_unit = self.clip_per_unit;
        kept.viewport_px = self.viewport_px;
        kept.curve = self.curve;
        kept.relief_strength = self.relief_strength;
        kept.sun = self.sun;
        kept.relief_steep = self.relief_steep;
        kept.relief_level = self.relief_level;
        kept.tilt = self.tilt;
        kept.eye = self.eye;
        kept.relief_glow = self.relief_glow;
        kept.near_scale = self.near_scale;
        kept.near_window = self.near_window;
        kept.snow = self.snow;
        kept.gullies = self.gullies;
        kept.shadow = self.shadow;
        kept.depth = self.depth;
        kept
    }
}

/// Hvor mye større enn visningen bildet av et hevet kart er, i bredden og i
/// høyden. Et fjell heves oppover på skjermen, så det nederst i visningen
/// hentes fra under den.
const OVERSCAN: [f32; 2] = [1.08, 1.24];

/// Hvordan høydene skygger kartet, se [`MapRenderer::set_heights`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shading {
    /// 0 gir et kart uten skygger.
    pub strength: f32,
    /// Hvor mye liene mot sola lysner, mot hvor mye de i skyggen mørkner. De
    /// lyse fargene tåler lite før de blir hvite, og de mørke trenger mer.
    pub glow: f32,
    /// Hvor mye brattere bakken er i skyggene når et skjermpunkt er 200 meter.
    pub steep: f32,
    /// Hvor mye brattheten vokser når kartet vises lenger unna, som eksponent
    /// av målestokken. Store områder er flate, så uten den ble hele landet
    /// uten skygger.
    pub growth: f32,
    /// Retningen lyset kommer fra i grader med klokka fra oppover på kartet,
    /// og hvor høyt det står.
    pub azimuth: f32,
    pub altitude: f32,
    /// Fargen på snøen på toppene, og hvor godt den dekker.
    pub snow: [f32; 4],
    /// Hvor dype rennene i liene er. De er tegnet, og finnes ikke i høydene.
    pub gullies: f32,
    /// Hvor mørke skyggene fjellene kaster på hverandre er.
    pub shadow: f32,
    /// Hvor mye dalene mørkner og ryggene lysner.
    pub depth: f32,
    /// Hvor mye det som ligger lengst unna, blekner når kartet lener seg.
    pub haze: f32,
    /// Hvor mye fjellet mørkner fra lavlandet og opp mot snøen.
    pub rock: f32,
}

impl Shading {
    pub const NONE: Self = Self {
        strength: 0.0,
        glow: 1.0,
        steep: 1.0,
        growth: 0.0,
        azimuth: 315.0,
        altitude: 45.0,
        snow: [0.0; 4],
        gullies: 0.0,
        shadow: 0.0,
        depth: 0.0,
        haze: 0.0,
        rock: 0.0,
    };

    fn sun(self) -> [f32; 3] {
        let (azimuth, altitude) = (self.azimuth.to_radians(), self.altitude.to_radians());
        [
            azimuth.sin() * altitude.cos(),
            -azimuth.cos() * altitude.cos(),
            altitude.sin(),
        ]
    }

    fn steepness(self, unit_per_point: f32) -> f32 {
        self.steep * (unit_per_point / 200.0).max(1.0).powf(self.growth)
    }
}

/// Hvordan havet rundt kartet farges, se [`MapRenderer::set_sea`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SeaStyle {
    /// Fargen der det er grunnest og der det er dypest. Med alfa 0 i begge
    /// tegnes ikke havet.
    pub shallow: [f32; 4],
    pub deep: [f32; 4],
    /// Hvor tydelig formene på havbunnen er.
    pub relief: f32,
    /// Hvor sterkt havet glitrer. Glitteret endrer seg bare når kartet flytter
    /// seg, så et stille kart trenger ikke tegnes på nytt.
    pub glitter: f32,
    /// Kartet har havene som flater. Da tegnes formene på bunnen oppå flatene,
    /// og havet bare der flatene er gjennomsiktige.
    pub over_units: bool,
}

impl SeaStyle {
    pub const NONE: Self = Self {
        shallow: [0.0; 4],
        deep: [0.0; 4],
        relief: 0.0,
        glitter: 0.0,
        over_units: false,
    };

    fn is_visible(self) -> bool {
        self.shallow[3] > 0.0 || self.deep[3] > 0.0
    }
}

/// Så mange fargeendringer kan bre seg over kartet samtidig.
pub const FLOODS: usize = 4;
/// Enheten følger ingen fargeendring og har alt fargen sin.
pub const NO_FLOOD: u8 = u8::MAX;
/// Bredden på kanten av en fargeendring, i skjermpunkter.
const FLOOD_EDGE: f32 = 10.0;

/// En fargeendring som brer seg utover fra et punkt. Innenfor har enhetene
/// som følger den fått den nye fargen, utenfor har de den gamle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flood {
    pub origin: [f32; 2],
    /// Hvor langt endringen er kommet, i kartenheter.
    pub radius: f32,
}

impl Flood {
    /// En endring som er ferdig overalt.
    pub const DONE: Self = Self {
        origin: [0.0; 2],
        radius: 1e30,
    };
}

/// En lysning som går over kartet som et bånd fra et punkt og utover. Den
/// lyser opp fargene der den er og lar dem være som de var etterpå.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glint {
    pub origin: [f32; 2],
    /// Hvor langt fronten er kommet, i kartenheter.
    pub radius: f32,
    /// Hvor langt bak fronten lyset rekker, i kartenheter.
    pub width: f32,
    /// Hvor sterkt lyset er der det er sterkest. 0 er ingen lysning.
    pub strength: f32,
}

impl Glint {
    /// Ingen lysning.
    pub const NONE: Self = Self {
        origin: [0.0; 2],
        radius: 0.0,
        width: 1.0,
        strength: 0.0,
    };
}

/// Hvordan omrisset fra [`MapRenderer::set_outline`] tegnes. Streken er
/// alltid dekkende. Linjestykkene i en tett kyst ligger oppå hverandre, så
/// en gjennomsiktig strek ville blitt ujevn. La bredden vokse og krympe i
/// stedet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OutlineStyle {
    pub color: [u8; 4],
    /// Bredde i skjermpunkter. Med 0 tegnes ingenting.
    pub width: f32,
    /// Lengden av en strek og mellomrommet etter den, i skjermpunkter.
    pub period: f32,
    /// Hvor mye av perioden streken fyller. 1 gir en hel linje.
    pub dash: f32,
    /// Hvor langt strekene har vandret, i perioder.
    pub phase: f32,
}

impl OutlineStyle {
    /// Ikke noe omriss.
    pub const NONE: Self = Self {
        color: [0; 4],
        width: 0.0,
        period: 1.0,
        dash: 1.0,
        phase: 0.0,
    };
}

/// Hvordan veiene blir tynnere når kartet vises langt unna. Da ligger de
/// tett, og fulle bredder ville gjort kartet urolig.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RoadThinning {
    /// Skjermpunkter per kartenhet der veiene får full bredde. Lenger unna
    /// blir de tynnere.
    pub full_at: f32,
    /// Så tynne blir de på det minste, som andel av full bredde.
    pub thinnest: f32,
}

impl RoadThinning {
    /// Full bredde uansett avstand.
    pub const NONE: Self = Self {
        full_at: 0.0,
        thinnest: 1.0,
    };

    /// Andelen av full bredde veiene tegnes med når kameraet har `scale`
    /// skjermpunkter per kartenhet. Bredden følger roten av målestokken, så
    /// den endrer seg rolig mens kartet zoomes.
    pub fn width_at(self, scale: f32) -> f32 {
        if self.full_at <= 0.0 {
            return 1.0;
        }
        (scale / self.full_at)
            .max(0.0)
            .sqrt()
            .clamp(self.thinnest.clamp(0.0, 1.0), 1.0)
    }
}

/// Svillene som tegnes på tvers av jernbanen. De gjør at sporet skiller seg
/// fra veiene på formen, og ikke bare på fargen.
///
/// Svillene ligger fast på kartet, så de følger med når kartet flyttes og
/// zoomes. Avstanden mellom dem dobles og halveres med målestokken, og
/// annenhver sville tones ut og inn i overgangen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ties {
    /// Den største avstanden mellom to sviller, i skjermpunkter. På det
    /// tetteste ligger de halvparten så langt fra hverandre.
    pub every: f32,
    /// Hvor tykk en sville er langs sporet, i skjermpunkter.
    pub thick: f32,
    /// Hvor lang en sville er på tvers av sporet, i skjermpunkter.
    pub reach: f32,
    /// Hvor langt et hull i kraftnettet er, i skjermpunkter. Hullene ligger
    /// der jernbanen har sviller.
    pub gap: f32,
}

impl Ties {
    /// Ingen sviller: jernbanen tegnes som en vei.
    pub const NONE: Self = Self {
        every: 1.0,
        thick: 0.0,
        reach: 0.0,
        gap: 0.0,
    };

    /// Avstanden mellom svillene i kartenheter når kameraet har `scale`
    /// skjermpunkter per kartenhet, og hvor mye annenhver sville er tonet ut,
    /// fra 0 til 1. Når de er helt borte, dobles avstanden.
    pub fn spacing(self, scale: f32) -> (f32, f32) {
        let level = (self.every.max(f32::MIN_POSITIVE) / scale.max(f32::MIN_POSITIVE)).log2();
        let step = level.floor();
        // Svillene står lenge før de tones ut, så de fleste målestokker
        // viser dem like sterke.
        let fade = ((level - step - 0.5) * 2.0).clamp(0.0, 1.0);
        (step.exp2(), fade)
    }
}

/// Hvor langt kartet er kommet i å samle seg. Brikkene glir på plass i en
/// bølge fra `origin` og utover, og grensene og terrenget tegnes inn bak dem.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gathering {
    /// Kartpunktet bølgen går ut fra.
    pub origin: [f32; 2],
    /// Avstanden fra `origin` til ytterkanten av brettet, i kartenheter.
    pub reach: f32,
    /// 0 er spredt og usynlig, 1 er et ferdig kart.
    pub amount: f32,
}

impl Gathering {
    /// Et ferdig kart.
    pub const DONE: Self = Self {
        origin: [0.0; 2],
        reach: 1.0,
        amount: 1.0,
    };
}

pub struct MapRenderer {
    sea_pipeline: wgpu::RenderPipeline,
    erase_pipeline: wgpu::RenderPipeline,
    seabed_pipeline: wgpu::RenderPipeline,
    sea_under_pipeline: wgpu::RenderPipeline,
    fill_pipeline: wgpu::RenderPipeline,
    line_pipeline: wgpu::RenderPipeline,
    road_pipeline: wgpu::RenderPipeline,
    rail_pipeline: wgpu::RenderPipeline,
    outline_pipeline: wgpu::RenderPipeline,
    bind_group_layout: wgpu::BindGroupLayout,
    fade_layout: wgpu::BindGroupLayout,
    fade_sampler: wgpu::Sampler,
    fade: FadeScene,
    sea_fade: FadeScene,
    gathering: Gathering,
    floods: [Flood; FLOODS],
    glint: Glint,
    /// Enhetene lysningen faller på.
    lit: Vec<bool>,
    /// Linjestykkene i omrisset, og hvor mange de er.
    outline: Option<(wgpu::Buffer, u32)>,
    outline_style: OutlineStyle,
    globals: wgpu::Buffer,
    scene: Option<Scene>,
    terrain: Option<TerrainScene>,
    /// Linjestykkene i veiene, og hvor mange de er.
    roads: Option<(wgpu::Buffer, u32)>,
    /// Linjestykkene i jernbanen, og hvor mange de er.
    rails: Option<(wgpu::Buffer, u32)>,
    road_thinning: RoadThinning,
    ties: Ties,
    resolved: Resolved,
    relief_layout: wgpu::BindGroupLayout,
    relief: ReliefScene,
    shading: Shading,
    sea: Option<SeaScene>,
    sea_style: SeaStyle,
    raised: Raised,
    light: Light,
    /// Det skyggeren fikk i siste [`Self::set_camera`].
    seen: Globals,
    /// Kartet tegnes alltid til det egne målet, og ikke bare når det er hevet.
    always_resolved: bool,
    /// Kameraet fra siste [`Self::set_camera`] lener seg, så kartet heves.
    tilted: bool,
    pixels_per_point: f32,
}

/// Høydene som er lastet opp for kartet.
struct ReliefScene {
    texture: wgpu::Texture,
    /// De finere lagene rundt det spilleren ser.
    near: [NearTexture; DETAILS],
    /// Høyden snøen begynner på over kartet.
    snow_line: wgpu::Texture,
    bind_group: wgpu::BindGroup,
    origin: [f32; 2],
    per_unit: [f32; 2],
    /// Størrelsen på en rute i kartenheter, eller 0 uten høyder.
    cell: f32,
    /// Det samme for det fineste laget, også når det ikke er i bruk.
    finest: f32,
    levels: u32,
}

/// Dybdene i havet som er lastet opp for kartet.
struct SeaScene {
    bind_group: wgpu::BindGroup,
    /// Hjørnet til teksturen i kartenheter, og én delt på størrelsen.
    origin: [f32; 2],
    per_unit: [f32; 2],
}

/// Flisene i et finere lag på skjermkortet.
struct NearTexture {
    texture: wgpu::Texture,
    /// Antall fliser hver vei. Null når laget ikke er i bruk.
    slots: [u32; 2],
    /// Bredden på en flis, i kartenheter.
    side: f32,
    window: [f32; 4],
    /// Flisen på hver plass. De holdes i live her, så adressen ikke kan
    /// brukes om igjen av en annen.
    tiles: Vec<Option<Arc<Tile>>>,
}

/// Bildet med lyset, skyggene og snøen over det som er på skjermen. Det
/// tegnes før kartet, og bare når kameraet eller høydene er endret.
struct Light {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    size: [u32; 2],
    view: wgpu::TextureView,
    bind_group: wgpu::BindGroup,
    /// Det bildet ble tegnet for, eller `None` når det må tegnes på nytt.
    drawn: Option<Globals>,
}

/// Så mange piksler per skjermpunkt har lyset på det meste. Høydene har ikke
/// flere detaljer enn det, og det er tyngre å regne ut enn resten av kartet.
const LIGHT_PIXELS: f32 = 2.0;

/// Så mange punkter har snøgrensen hver vei.
const SNOW_POINTS: u32 = 64;

/// Det som trengs for å legge bildet av kartet over høydene.
struct Raised {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    target: Option<RaisedTarget>,
}

struct RaisedTarget {
    size: [u32; 2],
    multisampled: wgpu::TextureView,
    image: wgpu::TextureView,
    bind_group: wgpu::BindGroup,
    depth: wgpu::TextureView,
    corners: wgpu::Buffer,
    indices: wgpu::Buffer,
    index_count: u32,
}

/// Eget flerpunktsmål for renderpass som ikke har kantutjevning selv.
/// Kartet tegnes hit først, og det ferdige bildet kopieres inn i renderpasset.
struct Resolved {
    format: wgpu::TextureFormat,
    sample_count: u32,
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    target: Option<ResolvedTarget>,
}

struct ResolvedTarget {
    size: [u32; 2],
    multisampled: wgpu::TextureView,
    resolved: wgpu::TextureView,
    bind_group: wgpu::BindGroup,
}

/// Styrken kartet tegnes med på hvert sted.
struct FadeScene {
    bind_group: wgpu::BindGroup,
    /// Hjørnet til teksturen i kartenheter, og én delt på størrelsen.
    origin: [f32; 2],
    per_unit: [f32; 2],
}

/// Det som er lastet opp for ett kart.
struct Scene {
    bind_group: wgpu::BindGroup,
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    index_count: u32,
    lines: Option<(wgpu::Buffer, u32)>,
    colors: wgpu::Texture,
    /// Antall piksler i fargeteksturen: én per enhet, og én til for omgivelser.
    color_count: u32,
    /// Flaten ankrene til brikkene er oppgitt i: hjørnet og størrelsen.
    anchor_origin: [f32; 2],
    anchor_size: [f32; 2],
}

/// Terrenglagene som er lastet opp for kartet. Punktene bærer nummeret til
/// laget der flatene bærer enheten, så de tegnes med samme skygger.
struct TerrainScene {
    bind_group: wgpu::BindGroup,
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    /// Indeksene til hvert lag.
    ranges: Vec<Range<u32>>,
    colors: wgpu::Texture,
    /// Lag som har en farge å tegne med.
    visible: Vec<bool>,
}

impl MapRenderer {
    /// Tegner rett inn i et renderpass. `target_format` og `sample_count` må
    /// være de samme som i det renderpasset.
    pub fn new(
        device: &wgpu::Device,
        target_format: wgpu::TextureFormat,
        sample_count: u32,
    ) -> Self {
        Self::build(device, target_format, sample_count, false)
    }

    /// For renderpass uten kantutjevning, som eframe på web. Kall
    /// [`Self::render_resolved`] før renderpasset. [`Self::paint`] kopierer så
    /// det ferdige bildet inn.
    pub fn new_resolved(
        device: &wgpu::Device,
        target_format: wgpu::TextureFormat,
        sample_count: u32,
    ) -> Self {
        Self::build(device, target_format, sample_count, true)
    }

    fn build(
        device: &wgpu::Device,
        target_format: wgpu::TextureFormat,
        sample_count: u32,
        resolved_always: bool,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::include_wgsl!("map.wgsl"));
        let globals = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("map globals"),
            size: size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("map bind group layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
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
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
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
        let fade_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("map fade bind group layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let fade_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("map fade sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let image_entries = |visibility: wgpu::ShaderStages| {
            [
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ]
        };
        let relief_layout = {
            // Hele kartet med sin sampler, og så de finere lagene med sin.
            let [texture, sampler] = image_entries(wgpu::ShaderStages::VERTEX_FRAGMENT);
            let mut entries = vec![texture, sampler];
            let last = 2 + DETAILS as u32;
            entries
                .extend((2..last).map(|binding| wgpu::BindGroupLayoutEntry { binding, ..texture }));
            entries.push(wgpu::BindGroupLayoutEntry {
                binding: last,
                ..sampler
            });
            entries.push(wgpu::BindGroupLayoutEntry {
                binding: last + 1,
                ..texture
            });
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("map relief bind group layout"),
                entries: &entries,
            })
        };
        let light_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("map light bind group layout"),
            entries: &image_entries(wgpu::ShaderStages::FRAGMENT),
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("map pipeline layout"),
            bind_group_layouts: &[
                Some(&bind_group_layout),
                Some(&fade_layout),
                Some(&light_layout),
            ],
            immediate_size: 0,
        });
        let pipeline = |label: &str,
                        vertex_entry: &str,
                        fragment_entry: &str,
                        buffers: &[Option<wgpu::VertexBufferLayout<'_>>],
                        blend: wgpu::BlendState| {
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
                        blend: Some(blend),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let over = wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING;
        // Tar bort det som ligger der, uten å legge noe på.
        let away = {
            let component = wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::Zero,
                dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                operation: wgpu::BlendOperation::Add,
            };
            wgpu::BlendState {
                color: component,
                alpha: component,
            }
        };
        // Farger bare det som alt er tegnet, og ikke bakgrunnen.
        let onto = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::DstAlpha,
                ..over.color
            },
            alpha: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::Zero,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
        };
        // Fyller bak det som alt er tegnet.
        let behind = {
            let component = wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::OneMinusDstAlpha,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            };
            wgpu::BlendState {
                color: component,
                alpha: component,
            }
        };
        let sea_under_pipeline = pipeline("map sea under", "vs_light", "fs_sea", &[], behind);
        let sea_pipeline = pipeline("map sea", "vs_light", "fs_sea", &[], over);
        let seabed_pipeline = pipeline("map seabed", "vs_light", "fs_seabed", &[], onto);
        let fill_buffers = [Some(wgpu::VertexBufferLayout {
            array_stride: size_of::<FillVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Uint32],
        })];
        let fill_pipeline = pipeline("map fill", "vs_fill", "fs_fill", &fill_buffers, over);
        let erase_pipeline = pipeline("map erase", "vs_fill", "fs_erase", &fill_buffers, away);
        let line_buffers = [Some(wgpu::VertexBufferLayout {
            array_stride: size_of::<LineInstance>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32, 2 => Unorm8x4],
        })];
        let line_pipeline = pipeline("map lines", "vs_line", "fs_line", &line_buffers, over);
        let road_pipeline = pipeline("map roads", "vs_road", "fs_line", &line_buffers, over);
        let rail_pipeline = pipeline(
            "map rails",
            "vs_rail",
            "fs_rail",
            &[Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<RailInstance>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &wgpu::vertex_attr_array![
                    0 => Float32x4, 1 => Float32, 2 => Unorm8x4, 3 => Float32,
                    4 => Float32
                ],
            })],
            over,
        );
        let outline_pipeline = pipeline(
            "map outline",
            "vs_outline",
            "fs_outline",
            &[Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<OutlineInstance>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &wgpu::vertex_attr_array![
                    0 => Float32x4,
                    1 => Float32x2,
                    2 => Float32,
                    3 => Float32,
                ],
            })],
            over,
        );
        let light = {
            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("map light pipeline layout"),
                bind_group_layouts: &[
                    Some(&bind_group_layout),
                    Some(&fade_layout),
                    Some(&relief_layout),
                ],
                immediate_size: 0,
            });
            let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("map light"),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_light"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_light"),
                    compilation_options: Default::default(),
                    targets: &[Some(LIGHT_FORMAT.into())],
                }),
                multiview_mask: None,
                cache: None,
            });
            Light::new(device, pipeline, light_layout)
        };
        let raised = {
            let image_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("map image bind group layout"),
                entries: &image_entries(wgpu::ShaderStages::FRAGMENT),
            });
            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("raised map pipeline layout"),
                bind_group_layouts: &[
                    Some(&bind_group_layout),
                    Some(&fade_layout),
                    Some(&relief_layout),
                    Some(&image_layout),
                ],
                immediate_size: 0,
            });
            let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("raised map"),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_raised"),
                    compilation_options: Default::default(),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: size_of::<[f32; 2]>() as u64,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &wgpu::vertex_attr_array![0 => Float32x2],
                    })],
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::LessEqual),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState {
                    count: sample_count,
                    ..Default::default()
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_raised"),
                    compilation_options: Default::default(),
                    // Det nærmeste vinner, også der kartet er delvis tonet ut.
                    targets: &[Some(target_format.into())],
                }),
                multiview_mask: None,
                cache: None,
            });
            Raised {
                pipeline,
                layout: image_layout,
                target: None,
            }
        };
        let resolved = {
            let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("map copy bind group layout"),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 1,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                        count: None,
                    },
                ],
            });
            let copy_shader = device.create_shader_module(wgpu::include_wgsl!("copy.wgsl"));
            let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("map copy"),
                layout: Some(
                    &device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                        label: Some("map copy pipeline layout"),
                        bind_group_layouts: &[Some(&layout)],
                        immediate_size: 0,
                    }),
                ),
                vertex: wgpu::VertexState {
                    module: &copy_shader,
                    entry_point: Some("vs_copy"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                // Renderpasset bildet kopieres til, har selv kantutjevning når
                // kartet vanligvis tegnes rett inn i det.
                multisample: wgpu::MultisampleState {
                    count: if resolved_always { 1 } else { sample_count },
                    ..Default::default()
                },
                fragment: Some(wgpu::FragmentState {
                    module: &copy_shader,
                    entry_point: Some("fs_copy"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: target_format,
                        blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            });
            Resolved {
                format: target_format,
                sample_count,
                pipeline,
                layout,
                sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                    label: Some("map copy sampler"),
                    mag_filter: wgpu::FilterMode::Linear,
                    min_filter: wgpu::FilterMode::Linear,
                    ..Default::default()
                }),
                target: None,
            }
        };
        Self {
            sea_pipeline,
            erase_pipeline,
            seabed_pipeline,
            sea_under_pipeline,
            fill_pipeline,
            line_pipeline,
            road_pipeline,
            rail_pipeline,
            outline_pipeline,
            bind_group_layout,
            fade: FadeScene::new(device, &fade_layout, &fade_sampler, None),
            sea_fade: FadeScene::new(device, &fade_layout, &fade_sampler, None),
            fade_layout,
            fade_sampler,
            gathering: Gathering::DONE,
            floods: [Flood::DONE; FLOODS],
            glint: Glint::NONE,
            lit: Vec::new(),
            outline: None,
            outline_style: OutlineStyle::NONE,
            globals,
            scene: None,
            terrain: None,
            roads: None,
            rails: None,
            road_thinning: RoadThinning::NONE,
            ties: Ties::NONE,
            resolved,
            relief: ReliefScene::empty(device, &relief_layout),
            relief_layout,
            shading: Shading::NONE,
            sea: None,
            sea_style: SeaStyle::NONE,
            raised,
            light,
            seen: bytemuck::Zeroable::zeroed(),
            always_resolved: resolved_always,
            tilted: false,
            pixels_per_point: 1.0,
        }
    }

    /// Laster opp høydene under kartet, eller fjerner dem. Projeksjonen
    /// trengs for å vite hvor høyt snøen ligger.
    pub fn set_heights(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        heights: Option<(&Heights, &Projection)>,
    ) {
        self.relief = match heights {
            Some((heights, projection)) => {
                ReliefScene::new(device, queue, &self.relief_layout, heights, projection)
            }
            None => ReliefScene::empty(device, &self.relief_layout),
        };
        self.light.drawn = None;
    }

    /// Laster opp flisene som er nye siden sist, og fjerner dem som er borte.
    /// Kalles etter [`Self::set_heights`] og før [`Self::set_camera`].
    pub fn set_near(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, near: &Near) {
        if self
            .relief
            .set_near(device, queue, &self.relief_layout, near)
        {
            self.light.drawn = None;
        }
    }

    /// Setter hvordan høydene skygger kartet. Gjelder fra neste
    /// [`Self::set_camera`].
    pub fn set_shading(&mut self, shading: Shading) {
        self.shading = shading;
    }

    /// Laster opp dybdene i havet rundt kartet, eller fjerner dem. Uten dem
    /// tegnes ikke havet.
    pub fn set_sea(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, sea: Option<&Sea>) {
        self.sea = sea.map(|sea| {
            let [width, height] = sea.size;
            let texture = device.create_texture_with_data(
                queue,
                &wgpu::TextureDescriptor {
                    label: Some("map sea"),
                    size: wgpu::Extent3d {
                        width,
                        height,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                    view_formats: &[],
                },
                wgpu::util::TextureDataOrder::LayerMajor,
                bytemuck::cast_slice(&sea.texels),
            );
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            let light = &self.light;
            let [min_x, min_y, max_x, max_y] = sea.bounds;
            SeaScene {
                bind_group: image_bind_group(
                    device,
                    "map sea",
                    &light.layout,
                    &view,
                    &light.sampler,
                ),
                origin: [min_x, min_y],
                per_unit: [1.0 / (max_x - min_x), 1.0 / (max_y - min_y)],
            }
        });
    }

    /// Setter hvordan havet farges. Gjelder fra neste [`Self::set_camera`].
    pub fn set_sea_style(&mut self, style: SeaStyle) {
        self.sea_style = style;
    }

    /// Laster opp et kart. `line_style` bestemmer hvilke grenser som tegnes og hvordan.
    ///
    /// `piece` gir midten av brikken en enhet hører til. Enheter i samme
    /// brikke flytter seg sammen når kartet samles, se [`Self::set_gathering`].
    /// En enhet uten brikke ligger stille og kommer bare til syne.
    pub fn set_map(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        map: &LoadedMap,
        piece: impl Fn(u32) -> Option<[f32; 2]>,
        line_style: impl Fn([Side; 2]) -> Option<LineStyle>,
    ) {
        let color_count = map.unit_count + 1;
        let [min_x, min_y, max_x, max_y] = map.bounds;
        let anchor_origin = [min_x, min_y];
        let anchor_size = [
            (max_x - min_x).max(f32::MIN_POSITIVE),
            (max_y - min_y).max(f32::MIN_POSITIVE),
        ];
        // Ankeret trenger ikke være nøyaktig: det styrer bare veien brikken
        // tar, og et ferdig kart tegnes uten.
        let share = |value: f32, axis: usize| {
            ((value - anchor_origin[axis]) / anchor_size[axis] * 255.0)
                .round()
                .clamp(0.0, 255.0) as u8
        };
        let mut anchors: Vec<[u8; 4]> = (0..map.unit_count)
            .map(|unit| match piece(unit) {
                Some(anchor) => [share(anchor[0], 0), share(anchor[1], 1), 255, 255],
                None => [0; 4],
            })
            .collect();
        // Omgivelsene er ingen brikke.
        anchors.push([0; 4]);
        let vertices: Vec<FillVertex> = map
            .positions
            .iter()
            .zip(&map.vertex_units)
            .map(|(&position, &unit)| FillVertex {
                position,
                unit: if unit == CONTEXT {
                    map.unit_count
                } else {
                    unit
                },
            })
            .collect();
        let mut lines: Vec<LineInstance> = Vec::new();
        for arc in &map.arcs {
            let Some(style) = line_style(arc.sides) else {
                continue;
            };
            for pair in arc.points.windows(2) {
                lines.push(LineInstance {
                    segment: [pair[0][0], pair[0][1], pair[1][0], pair[1][1]],
                    width: style.width,
                    color: style.color,
                });
            }
        }

        let (colors, bind_group) =
            self.color_lookup(device, queue, "unit colors", color_count, Some(&anchors));
        // Omrisset hørte til forrige kart.
        self.outline = None;
        self.scene = Some(Scene {
            bind_group,
            vertices: buffer(
                device,
                "map vertices",
                bytemuck::cast_slice(&vertices),
                wgpu::BufferUsages::VERTEX,
            ),
            indices: buffer(
                device,
                "map indices",
                bytemuck::cast_slice(&map.indices),
                wgpu::BufferUsages::INDEX,
            ),
            index_count: map.indices.len() as u32,
            lines: (!lines.is_empty()).then(|| {
                (
                    buffer(
                        device,
                        "map lines",
                        bytemuck::cast_slice(&lines),
                        wgpu::BufferUsages::VERTEX,
                    ),
                    lines.len() as u32,
                )
            }),
            colors,
            color_count,
            anchor_origin,
            anchor_size,
        });
    }

    /// Setter hvor langt kartet er kommet i å samle seg. Gjelder fra neste
    /// [`Self::set_camera`].
    pub fn set_gathering(&mut self, gathering: Gathering) {
        self.gathering = gathering;
    }

    /// Skriver farge for alle enheter. Siste farge gjelder omgivelsene.
    pub fn set_colors(&self, queue: &wgpu::Queue, colors: &[[u8; 4]]) {
        self.set_color_change(queue, colors, colors, &[]);
    }

    /// Skriver farge for alle enheter, og fargen hver av dem hadde før.
    /// `floods` sier for hver enhet hvilken av fargeendringene i
    /// [`Self::set_floods`] som bytter den gamle fargen med den nye, eller
    /// [`NO_FLOOD`]. Enheter som ikke er nevnt har alt fått fargen sin.
    pub fn set_color_change(
        &self,
        queue: &wgpu::Queue,
        colors: &[[u8; 4]],
        before: &[[u8; 4]],
        floods: &[u8],
    ) {
        let Some(scene) = &self.scene else { return };
        if colors.len() as u32 != scene.color_count || before.len() != colors.len() {
            return;
        }
        write_colors(queue, &scene.colors, colors, before, floods, &self.lit);
    }

    /// Setter hvor langt fargeendringene er kommet. Gjelder fra neste
    /// [`Self::set_camera`].
    pub fn set_floods(&mut self, floods: [Flood; FLOODS]) {
        self.floods = floods;
    }

    /// Setter lysningen som går over kartet. Gjelder fra neste
    /// [`Self::set_camera`].
    pub fn set_glint(&mut self, glint: Glint) {
        self.glint = glint;
    }

    /// Setter hvilke enheter lysningen faller på. Enheter som ikke er nevnt
    /// får ikke noe lys. Gjelder fra neste [`Self::set_color_change`].
    pub fn set_lit(&mut self, lit: Vec<bool>) {
        self.lit = lit;
    }

    /// Laster opp omrisset som tegnes oppå kartet, eller fjerner det. Det
    /// synes først når [`Self::set_outline_style`] har gitt det en bredde.
    pub fn set_outline(&mut self, device: &wgpu::Device, rings: &[Ring]) {
        let instances: Vec<OutlineInstance> = rings
            .iter()
            .flat_map(|ring| {
                (1..ring.points.len()).map(|end| {
                    let (from, to) = (ring.points[end - 1], ring.points[end]);
                    OutlineInstance {
                        segment: [from[0], from[1], to[0], to[1]],
                        turns: [ring.turns[end - 1], ring.turns[end]],
                        ring: ring.length,
                        weight: ring.weight[end],
                    }
                })
            })
            .collect();
        self.outline = (!instances.is_empty()).then(|| {
            (
                buffer(
                    device,
                    "map outline",
                    bytemuck::cast_slice(&instances),
                    wgpu::BufferUsages::VERTEX,
                ),
                instances.len() as u32,
            )
        });
    }

    /// Setter hvordan omrisset tegnes. Gjelder fra neste [`Self::set_camera`].
    pub fn set_outline_style(&mut self, style: OutlineStyle) {
        self.outline_style = style;
    }

    /// Setter hvor sterkt kartet tegnes på hvert sted, eller full styrke
    /// overalt. Styrken gjelder flater, terrenglag, veier og grenser.
    pub fn set_fade(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, fade: Option<&Fade>) {
        let scene = |fade: Option<([f32; 4], [u32; 2], &[u8])>| {
            let fade = fade.map(|(bounds, size, values)| Strengths {
                queue,
                bounds,
                size,
                values,
            });
            FadeScene::new(device, &self.fade_layout, &self.fade_sampler, fade)
        };
        let sea = fade.map(|Fade { sea, .. }| (sea.bounds, sea.size, &sea.values[..]));
        let fade = fade.map(|fade| (fade.bounds, fade.size, &fade.values[..]));
        (self.fade, self.sea_fade) = (scene(fade), scene(sea));
    }

    /// Laster opp terrenglagene som tegnes oppå flatene og under grensene,
    /// eller fjerner dem. Lagene synes først når de har fått farge.
    pub fn set_terrain(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        terrain: Option<&LoadedTerrain>,
    ) {
        self.terrain = terrain
            .filter(|terrain| !terrain.layers.is_empty() && !terrain.indices.is_empty())
            .map(|terrain| {
                let vertices: Vec<FillVertex> = terrain
                    .positions
                    .iter()
                    .zip(&terrain.vertex_layers)
                    .map(|(&position, &layer)| FillVertex {
                        position,
                        unit: layer,
                    })
                    .collect();
                let count = terrain.layers.len();
                // Terrenglagene er ikke brikker. De tegnes inn når kartet
                // under dem er samlet.
                let (colors, bind_group) =
                    self.color_lookup(device, queue, "terrain colors", count as u32, None);
                TerrainScene {
                    bind_group,
                    vertices: buffer(
                        device,
                        "terrain vertices",
                        bytemuck::cast_slice(&vertices),
                        wgpu::BufferUsages::VERTEX,
                    ),
                    indices: buffer(
                        device,
                        "terrain indices",
                        bytemuck::cast_slice(&terrain.indices),
                        wgpu::BufferUsages::INDEX,
                    ),
                    ranges: terrain
                        .layers
                        .iter()
                        .map(|(_, range)| range.clone())
                        .collect(),
                    colors,
                    visible: vec![false; count],
                }
            });
    }

    /// Skriver farge for hvert terrenglag, med alfa ganget inn i fargen. Et
    /// lag med helt gjennomsiktig farge tegnes ikke.
    pub fn set_terrain_colors(&mut self, queue: &wgpu::Queue, colors: &[[u8; 4]]) {
        let Some(terrain) = &mut self.terrain else {
            return;
        };
        if colors.len() != terrain.visible.len() {
            return;
        }
        // Terrenget tar imot lysningen sammen med flatene det ligger på.
        write_colors(
            queue,
            &terrain.colors,
            colors,
            colors,
            &[],
            &vec![true; colors.len()],
        );
        terrain.visible = colors.iter().map(|color| color[3] > 0).collect();
    }

    /// Laster opp elvene, veiene, jernbanen og kraftnettet som tegnes oppå
    /// terrenglagene og under grensene, eller fjerner dem. `style` sier hvordan strekene i hver
    /// klasse tegnes, og `None` for dem som ikke skal tegnes. Fargen skal
    /// være dekkende: linjestykkene ligger oppå hverandre der veien svinger,
    /// så en gjennomsiktig strek ville blitt ujevn. Bredden er den veiene har
    /// på nært hold, og `thinning` sier hvordan de tynnes lenger unna.
    /// Jernbanen ligger over veiene og får `ties` på tvers, og kraftnettet
    /// ligger øverst og får hull med samme avstand. Tynningen og svillene
    /// gjelder fra neste [`Self::set_camera`].
    pub fn set_roads(
        &mut self,
        device: &wgpu::Device,
        terrain: Option<&LoadedTerrain>,
        style: impl Fn(RoadClass) -> Option<LineStyle>,
        thinning: RoadThinning,
        ties: Ties,
    ) {
        self.road_thinning = thinning;
        self.ties = ties;
        let mut lines: Vec<LineInstance> = Vec::new();
        let mut rails: Vec<RailInstance> = Vec::new();
        let roads = terrain.map_or(&[][..], |terrain| &terrain.roads);
        for (class, range) in roads {
            let Some(style) = style(*class) else {
                continue;
            };
            let range = range.start as usize..range.end as usize;
            let segments = terrain
                .and_then(|terrain| terrain.road_segments.get(range))
                .unwrap_or_default();
            if matches!(class, RoadClass::Rail | RoadClass::Power) {
                let gap = if *class == RoadClass::Power {
                    ties.gap
                } else {
                    0.0
                };
                rails.extend(segments.iter().zip(distances_along(segments)).map(
                    |(&segment, along)| RailInstance {
                        segment,
                        width: style.width,
                        color: style.color,
                        along,
                        gap,
                    },
                ));
            } else {
                lines.extend(segments.iter().map(|&segment| LineInstance {
                    segment,
                    width: style.width,
                    color: style.color,
                }));
            }
        }
        self.roads = (!lines.is_empty()).then(|| {
            (
                buffer(
                    device,
                    "map roads",
                    bytemuck::cast_slice(&lines),
                    wgpu::BufferUsages::VERTEX,
                ),
                lines.len() as u32,
            )
        });
        self.rails = (!rails.is_empty()).then(|| {
            (
                buffer(
                    device,
                    "map rails",
                    bytemuck::cast_slice(&rails),
                    wgpu::BufferUsages::VERTEX,
                ),
                rails.len() as u32,
            )
        });
    }

    /// En tekstur med tre piksler per farge, se [`write_colors`], og
    /// bindingen skyggerne slår opp i. `anchors` har én piksel per farge med
    /// brikken den hører til. Uten dem er ingenting brikker.
    fn color_lookup(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        label: &str,
        count: u32,
        anchors: Option<&[[u8; 4]]>,
    ) -> (wgpu::Texture, wgpu::BindGroup) {
        let descriptor = wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width: count,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        };
        let colors = device.create_texture(&wgpu::TextureDescriptor {
            size: wgpu::Extent3d {
                height: COLOR_ROWS,
                ..descriptor.size
            },
            ..descriptor.clone()
        });
        // En ny tekstur er nullet, og null betyr «ingen brikke».
        let anchors = match anchors.filter(|anchors| anchors.len() as u32 == count) {
            Some(anchors) => device.create_texture_with_data(
                queue,
                &descriptor,
                wgpu::util::TextureDataOrder::LayerMajor,
                bytemuck::cast_slice(anchors),
            ),
            None => device.create_texture(&descriptor),
        };
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(label),
            layout: &self.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.globals.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(
                        &colors.create_view(&wgpu::TextureViewDescriptor::default()),
                    ),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(
                        &anchors.create_view(&wgpu::TextureViewDescriptor::default()),
                    ),
                },
            ],
        });
        (colors, bind_group)
    }

    /// Oppdaterer transformasjonen. `pixels_per_point` gjør om kameraets
    /// skjermpunkter til fysiske piksler.
    pub fn set_camera(&mut self, queue: &wgpu::Queue, camera: &Camera, pixels_per_point: f32) {
        let outline = self.outline_style;
        let (tie_period, tie_fade) = self.ties.spacing(camera.scale);
        let tilt = camera.tilt();
        let overscan = if tilt > 0.0 { OVERSCAN } else { [1.0; 2] };
        let covering = |[r, g, b, a]: [f32; 4]| [r * a, g * a, b * a, a];
        let unit_per_point = 1.0 / camera.scale.max(f32::MIN_POSITIVE);
        let globals = Globals {
            center: camera.center,
            clip_per_unit: [
                2.0 * camera.scale / (camera.viewport[0] * overscan[0]),
                -2.0 * camera.scale / (camera.viewport[1] * overscan[1]),
            ],
            viewport_px: [
                camera.viewport[0] * overscan[0] * pixels_per_point,
                camera.viewport[1] * overscan[1] * pixels_per_point,
            ],
            pixels_per_point,
            curve: camera.curvature(),
            fade_origin: self.fade.origin,
            fade_per_unit: self.fade.per_unit,
            gather_origin: self.gathering.origin,
            gather_per_unit: 1.0 / self.gathering.reach.max(f32::MIN_POSITIVE),
            gathered: self.gathering.amount.clamp(0.0, 1.0),
            anchor_origin: self
                .scene
                .as_ref()
                .map_or([0.0; 2], |scene| scene.anchor_origin),
            anchor_size: self
                .scene
                .as_ref()
                .map_or([1.0; 2], |scene| scene.anchor_size),
            floods: self
                .floods
                .map(|flood| [flood.origin[0], flood.origin[1], flood.radius, 0.0]),
            outline_color: outline.color.map(|part| f32::from(part) / 255.0),
            outline_width: outline.width,
            outline_period: outline.period,
            outline_dash: outline.dash,
            outline_phase: outline.phase.rem_euclid(1.0),
            flood_edge: FLOOD_EDGE / camera.scale.max(f32::MIN_POSITIVE),
            glint_strength: self.glint.strength.max(0.0),
            glint_origin: self.glint.origin,
            glint_radius: self.glint.radius,
            glint_width: self.glint.width.max(f32::MIN_POSITIVE),
            road_width: self.road_thinning.width_at(camera.scale),
            tie_period,
            tie_fade,
            tie_thick: self.ties.thick,
            tie_reach: self.ties.reach,
            relief_strength: if self.relief.cell > 0.0 {
                self.shading.strength
            } else {
                0.0
            },
            relief_origin: self.relief.origin,
            relief_per_unit: self.relief.per_unit,
            sun: self.shading.sun(),
            relief_steep: self.shading.steepness(unit_per_point),
            relief_level: self.relief.level(unit_per_point * heights::SHADED),
            lift_level: self.relief.level(camera.grid_cell()),
            tilt: [tilt.sin(), tilt.cos()],
            eye: camera.eye() * pixels_per_point,
            lift: camera.lift() * pixels_per_point,
            overscan,
            relief_glow: self.shading.glow,
            relief_cell: self.relief.cell,
            padding: [0.0; 2],
            near_scale: self.relief.near.each_ref().map(NearTexture::scale),
            near_window: self.relief.near.each_ref().map(|near| near.window),
            snow: self.shading.snow,
            finest: self.relief.finest,
            gullies: self.shading.gullies,
            shadow: self.shading.shadow,
            depth: self.shading.depth,
            haze: self.shading.haze,
            rock: self.shading.rock,
            padding_after: [0.0; 2],
            sea_shallow: covering(self.sea_style.shallow),
            sea_deep: covering(self.sea_style.deep),
            sea_origin: self.sea.as_ref().map_or([0.0; 2], |sea| sea.origin),
            sea_per_unit: self.sea.as_ref().map_or([1.0; 2], |sea| sea.per_unit),
            sea_fade_origin: self.sea_fade.origin,
            sea_fade_per_unit: self.sea_fade.per_unit,
            sea_relief: self.sea_style.relief,
            sea_glitter: self.sea_style.glitter,
            padding_last: [0.0; 2],
        };
        self.seen = globals;
        queue.write_buffer(&self.globals, 0, bytemuck::bytes_of(&globals));
        self.tilted = tilt > 0.0;
        self.pixels_per_point = pixels_per_point;
    }

    /// Tegner lyset over terrenget, og kartet til det egne flerpunktsmålet. En
    /// renderer fra [`Self::new`] trenger målet bare når kartet er hevet eller
    /// har hav.
    /// `size` er kartvisningen i fysiske piksler, og `clear` er fargen bak
    /// kartet. Den skal være gjennomsiktig når havet tegnes.
    pub fn render_resolved(
        &mut self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        size: [u32; 2],
        clear: [f32; 4],
    ) {
        self.render_light(device, encoder);
        if !self.resolves() {
            return;
        }
        let resolved = &mut self.resolved;
        let size = [size[0].max(1), size[1].max(1)];
        if resolved
            .target
            .as_ref()
            .is_none_or(|target| target.size != size)
        {
            let texture = |label: &str, sample_count: u32, usage: wgpu::TextureUsages| {
                device
                    .create_texture(&wgpu::TextureDescriptor {
                        label: Some(label),
                        size: wgpu::Extent3d {
                            width: size[0],
                            height: size[1],
                            depth_or_array_layers: 1,
                        },
                        mip_level_count: 1,
                        sample_count,
                        dimension: wgpu::TextureDimension::D2,
                        format: resolved.format,
                        usage,
                        view_formats: &[],
                    })
                    .create_view(&wgpu::TextureViewDescriptor::default())
            };
            let multisampled = texture(
                "map multisampled",
                resolved.sample_count,
                wgpu::TextureUsages::RENDER_ATTACHMENT,
            );
            let view = texture(
                "map resolved",
                1,
                wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            );
            let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("map copy bind group"),
                layout: &resolved.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&resolved.sampler),
                    },
                ],
            });
            resolved.target = Some(ResolvedTarget {
                size,
                multisampled,
                resolved: view,
                bind_group,
            });
        }
        if self.tilted {
            self.render_raised(device, encoder, size, clear);
            return;
        }
        let Some(target) = &self.resolved.target else {
            return;
        };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("map resolved"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &target.multisampled,
                depth_slice: None,
                resolve_target: Some(&target.resolved),
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color {
                        r: clear[0] as f64,
                        g: clear[1] as f64,
                        b: clear[2] as f64,
                        a: clear[3] as f64,
                    }),
                    store: wgpu::StoreOp::Discard,
                },
            })],
            ..Default::default()
        });
        self.draw(&mut pass);
    }

    fn render_light(&mut self, device: &wgpu::Device, encoder: &mut wgpu::CommandEncoder) {
        let Some(scene) = &self.scene else { return };
        let wanted = self.seen.for_light();
        if wanted.relief_strength <= 0.0 || self.light.drawn == Some(wanted) {
            return;
        }
        let share = (LIGHT_PIXELS / self.pixels_per_point).min(1.0);
        let size = wanted
            .viewport_px
            .map(|side| ((side * share).round() as u32).max(1));
        self.light.resize(device, size);
        self.light.drawn = Some(wanted);
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("map light"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &self.light.view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&self.light.pipeline);
        pass.set_bind_group(0, &scene.bind_group, &[]);
        pass.set_bind_group(1, &self.fade.bind_group, &[]);
        pass.set_bind_group(2, &self.relief.bind_group, &[]);
        pass.draw(0..3, 0..1);
    }

    /// Tegner kartet vippet og flatt til et eget bilde, og legger bildet over
    /// høydene i målet til [`Self::render_resolved`].
    fn render_raised(
        &mut self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        size: [u32; 2],
        clear: [f32; 4],
    ) {
        let (resolved, raised) = (&self.resolved, &mut self.raised);
        let cell = GRID_CELL * self.pixels_per_point;
        if raised
            .target
            .as_ref()
            .is_none_or(|target| target.size != size)
        {
            raised.target = Some(RaisedTarget::new(
                device,
                size,
                resolved.format,
                resolved.sample_count,
                &raised.layout,
                &resolved.sampler,
                cell,
            ));
        }
        let clear = wgpu::Color {
            r: clear[0] as f64,
            g: clear[1] as f64,
            b: clear[2] as f64,
            a: clear[3] as f64,
        };
        let (Some(target), Some(shown), Some(scene)) =
            (&self.raised.target, &resolved.target, &self.scene)
        else {
            return;
        };
        let attachment = |view, resolve_target| {
            Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: Some(resolve_target),
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(clear),
                    store: wgpu::StoreOp::Discard,
                },
            })
        };
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("map image"),
                color_attachments: &[attachment(&target.multisampled, &target.image)],
                ..Default::default()
            });
            self.draw(&mut pass);
        }
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("raised map"),
            color_attachments: &[attachment(&shown.multisampled, &shown.resolved)],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &target.depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        pass.set_pipeline(&self.raised.pipeline);
        pass.set_bind_group(0, &scene.bind_group, &[]);
        pass.set_bind_group(1, &self.fade.bind_group, &[]);
        pass.set_bind_group(2, &self.relief.bind_group, &[]);
        pass.set_bind_group(3, &target.bind_group, &[]);
        pass.set_vertex_buffer(0, target.corners.slice(..));
        pass.set_index_buffer(target.indices.slice(..), wgpu::IndexFormat::Uint32);
        pass.draw_indexed(0..target.index_count, 0, 0..1);
    }

    /// Om kartet tegnes til det egne målet før det kopieres inn. Havet må vite
    /// hvor landet ligger, og der er bakgrunnen gjennomsiktig.
    fn resolves(&self) -> bool {
        self.always_resolved || self.tilted || self.shown_sea().is_some()
    }

    fn shown_sea(&self) -> Option<&SeaScene> {
        self.sea
            .as_ref()
            .filter(|_| self.sea_style.is_visible() && self.scene.is_some())
    }

    /// Tegner kartet inn i et renderpass der viewporten alt er satt til kartvisningen.
    pub fn paint(&self, pass: &mut wgpu::RenderPass<'_>) {
        if !self.resolves() {
            self.draw(pass);
        } else if let Some(target) = &self.resolved.target {
            pass.set_pipeline(&self.resolved.pipeline);
            pass.set_bind_group(0, &target.bind_group, &[]);
            pass.draw(0..3, 0..1);
        }
    }

    fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        let Some(scene) = &self.scene else { return };
        pass.set_bind_group(0, &scene.bind_group, &[]);
        let sea = self.shown_sea().filter(|_| !self.sea_style.over_units);
        if let Some(sea) = sea {
            pass.set_bind_group(1, &self.sea_fade.bind_group, &[]);
            pass.set_bind_group(2, &sea.bind_group, &[]);
            pass.set_pipeline(&self.sea_pipeline);
            pass.draw(0..3, 0..1);
        }
        pass.set_bind_group(1, &self.fade.bind_group, &[]);
        pass.set_bind_group(2, &self.light.bind_group, &[]);
        pass.set_vertex_buffer(0, scene.vertices.slice(..));
        pass.set_index_buffer(scene.indices.slice(..), wgpu::IndexFormat::Uint32);
        if sea.is_some() {
            pass.set_pipeline(&self.erase_pipeline);
            pass.draw_indexed(0..scene.index_count, 0, 0..1);
        }
        pass.set_pipeline(&self.fill_pipeline);
        pass.draw_indexed(0..scene.index_count, 0, 0..1);
        if let Some(sea) = self.shown_sea().filter(|_| self.sea_style.over_units) {
            pass.set_bind_group(2, &sea.bind_group, &[]);
            pass.set_pipeline(&self.seabed_pipeline);
            pass.draw(0..3, 0..1);
            pass.set_bind_group(1, &self.sea_fade.bind_group, &[]);
            pass.set_pipeline(&self.sea_under_pipeline);
            pass.draw(0..3, 0..1);
            pass.set_bind_group(1, &self.fade.bind_group, &[]);
            pass.set_bind_group(2, &self.light.bind_group, &[]);
            pass.set_pipeline(&self.fill_pipeline);
        }
        if let Some(terrain) = &self.terrain
            && terrain.visible.contains(&true)
        {
            pass.set_bind_group(0, &terrain.bind_group, &[]);
            pass.set_vertex_buffer(0, terrain.vertices.slice(..));
            pass.set_index_buffer(terrain.indices.slice(..), wgpu::IndexFormat::Uint32);
            for (range, visible) in terrain.ranges.iter().zip(&terrain.visible) {
                if *visible {
                    pass.draw_indexed(range.clone(), 0, 0..1);
                }
            }
            pass.set_bind_group(0, &scene.bind_group, &[]);
        }
        // Veiene ligger under grensene, som er det spillet spør om.
        let roads = self.roads.iter().map(|roads| (&self.road_pipeline, roads));
        let rails = self.rails.iter().map(|rails| (&self.rail_pipeline, rails));
        let borders = scene.lines.iter().map(|lines| (&self.line_pipeline, lines));
        for (pipeline, (lines, count)) in roads.chain(rails).chain(borders) {
            pass.set_pipeline(pipeline);
            pass.set_vertex_buffer(0, lines.slice(..));
            pass.draw(0..6, 0..*count);
        }
        if let Some((outline, count)) = &self.outline
            && self.outline_style.width > 0.0
        {
            pass.set_pipeline(&self.outline_pipeline);
            pass.set_vertex_buffer(0, outline.slice(..));
            pass.draw(0..6, 0..*count);
        }
    }
}

/// Hvor langt ute på streken sin hvert linjestykke begynner. Et stykke som
/// begynner der det forrige sluttet, hører til samme strek.
fn distances_along(segments: &[[f32; 4]]) -> impl Iterator<Item = f32> + '_ {
    let mut along = 0.0;
    let mut end: Option<[f32; 2]> = None;
    segments.iter().map(move |&[ax, ay, bx, by]| {
        if end != Some([ax, ay]) {
            along = 0.0;
        }
        let from = along;
        along += (bx - ax).hypot(by - ay);
        end = Some([bx, by]);
        from
    })
}

const LIGHT_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

impl Light {
    fn new(
        device: &wgpu::Device,
        pipeline: wgpu::RenderPipeline,
        layout: wgpu::BindGroupLayout,
    ) -> Self {
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("map light sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let view = Self::view(device, [1; 2]);
        Self {
            bind_group: image_bind_group(device, "map light", &layout, &view, &sampler),
            pipeline,
            layout,
            sampler,
            size: [1; 2],
            view,
            drawn: None,
        }
    }

    fn view(device: &wgpu::Device, [width, height]: [u32; 2]) -> wgpu::TextureView {
        device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("map light"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: LIGHT_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&wgpu::TextureViewDescriptor::default())
    }

    fn resize(&mut self, device: &wgpu::Device, size: [u32; 2]) {
        if self.size == size {
            return;
        }
        self.size = size;
        self.view = Self::view(device, size);
        self.bind_group =
            image_bind_group(device, "map light", &self.layout, &self.view, &self.sampler);
    }
}

const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth24Plus;

impl RaisedTarget {
    fn new(
        device: &wgpu::Device,
        size: [u32; 2],
        format: wgpu::TextureFormat,
        sample_count: u32,
        layout: &wgpu::BindGroupLayout,
        sampler: &wgpu::Sampler,
        cell: f32,
    ) -> Self {
        let wide = [0, 1].map(|axis| (size[axis] as f32 * OVERSCAN[axis]).round() as u32);
        let texture = |label: &str, [width, height]: [u32; 2], sample_count, format, usage| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d {
                        width,
                        height,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage,
                    view_formats: &[],
                })
                .create_view(&wgpu::TextureViewDescriptor::default())
        };
        let attachment = wgpu::TextureUsages::RENDER_ATTACHMENT;
        let image = texture(
            "map image",
            wide,
            1,
            format,
            attachment | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        let [columns, rows] = wide.map(|side| (side as f32 / cell).ceil() as u32);
        let corners: Vec<[f32; 2]> = (0..=rows)
            .flat_map(|row| {
                (0..=columns)
                    .map(move |column| [column as f32 / columns as f32, row as f32 / rows as f32])
            })
            .collect();
        let indices: Vec<u32> = (0..rows)
            .flat_map(|row| {
                (0..columns).flat_map(move |column| {
                    let first = row * (columns + 1) + column;
                    let above = first + columns + 1;
                    [first, first + 1, above, above, first + 1, above + 1]
                })
            })
            .collect();
        Self {
            size,
            multisampled: texture(
                "map image multisampled",
                wide,
                sample_count,
                format,
                attachment,
            ),
            bind_group: image_bind_group(device, "map image", layout, &image, sampler),
            image,
            depth: texture("map depth", size, sample_count, DEPTH_FORMAT, attachment),
            corners: buffer(
                device,
                "raised map corners",
                bytemuck::cast_slice(&corners),
                wgpu::BufferUsages::VERTEX,
            ),
            indices: buffer(
                device,
                "raised map indices",
                bytemuck::cast_slice(&indices),
                wgpu::BufferUsages::INDEX,
            ),
            index_count: indices.len() as u32,
        }
    }
}

fn image_bind_group(
    device: &wgpu::Device,
    label: &str,
    layout: &wgpu::BindGroupLayout,
    view: &wgpu::TextureView,
    sampler: &wgpu::Sampler,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(label),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    })
}

impl ReliefScene {
    fn empty(device: &wgpu::Device, layout: &wgpu::BindGroupLayout) -> Self {
        let texture = device.create_texture(&Self::descriptor([1, 1], 1));
        let near = std::array::from_fn(|_| NearTexture::empty(device));
        let snow_line = device.create_texture(&Self::descriptor([1, 1], 1));
        Self {
            bind_group: Self::bind(device, layout, &texture, &near, &snow_line),
            texture,
            near,
            snow_line,
            origin: [0.0; 2],
            per_unit: [1.0; 2],
            cell: 0.0,
            finest: 1.0,
            levels: 1,
        }
    }

    fn descriptor(size: [u32; 2], levels: u32) -> wgpu::TextureDescriptor<'static> {
        wgpu::TextureDescriptor {
            label: Some("map relief"),
            size: wgpu::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: levels,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        }
    }

    fn bind(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        texture: &wgpu::Texture,
        near: &[NearTexture; DETAILS],
        snow_line: &wgpu::Texture,
    ) -> wgpu::BindGroup {
        let sampler = |address: wgpu::AddressMode| {
            device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("map relief sampler"),
                address_mode_u: address,
                address_mode_v: address,
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Linear,
                ..Default::default()
            })
        };
        let view = |texture: &wgpu::Texture| texture.create_view(&Default::default());
        let views = near.each_ref().map(|near| view(&near.texture));
        let whole = view(texture);
        let samplers = [
            sampler(wgpu::AddressMode::ClampToEdge),
            sampler(wgpu::AddressMode::Repeat),
        ];
        let entry = |binding, resource| wgpu::BindGroupEntry { binding, resource };
        let mut entries = vec![
            entry(0, wgpu::BindingResource::TextureView(&whole)),
            entry(1, wgpu::BindingResource::Sampler(&samplers[0])),
        ];
        entries.extend(
            (2..)
                .zip(&views)
                .map(|(binding, view)| entry(binding, wgpu::BindingResource::TextureView(view))),
        );
        entries.push(entry(
            2 + DETAILS as u32,
            wgpu::BindingResource::Sampler(&samplers[1]),
        ));
        let snow_line = view(snow_line);
        entries.push(entry(
            3 + DETAILS as u32,
            wgpu::BindingResource::TextureView(&snow_line),
        ));
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("map relief"),
            layout,
            entries: &entries,
        })
    }

    /// Gir om noe ble endret.
    fn set_near(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        layout: &wgpu::BindGroupLayout,
        near: &Near,
    ) -> bool {
        let mut replaced = false;
        let mut written = false;
        for (index, texture) in self.near.iter_mut().enumerate() {
            let Some(layer) = near.layers.get(index) else {
                if texture.slots != [0; 2] {
                    *texture = NearTexture::empty(device);
                    replaced = true;
                }
                continue;
            };
            if texture.slots != layer.slots {
                *texture = NearTexture::new(device, layer);
                replaced = true;
            }
            texture.side = layer.side;
            texture.window = layer.window();
            for (slot, (last, tile)) in texture.tiles.iter_mut().zip(layer.tiles()).enumerate() {
                let same = match (&*last, tile) {
                    (Some(last), Some(tile)) => Arc::ptr_eq(last, tile),
                    (None, None) => true,
                    _ => false,
                };
                if same {
                    continue;
                }
                last.clone_from(tile);
                written = true;
                let texels: Vec<u16> = match tile {
                    Some(tile) => tile.meters().map(half).collect(),
                    None => vec![0; (TILE * TILE) as usize],
                };
                let place = [slot as u32 % layer.slots[0], slot as u32 / layer.slots[0]];
                let place = place.map(|place| place * TILE);
                write_heights(queue, &texture.texture, 0, place, [TILE; 2], &texels);
            }
        }
        if replaced {
            self.bind_group =
                Self::bind(device, layout, &self.texture, &self.near, &self.snow_line);
        }
        replaced || written
    }

    fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        layout: &wgpu::BindGroupLayout,
        heights: &Heights,
        projection: &Projection,
    ) -> Self {
        // Et kart som er for stort for skjermkortet, får de fineste rutene
        // utelatt.
        let limit = device.limits().max_texture_dimension_2d;
        let skipped = heights
            .levels
            .iter()
            .position(|level| level.size[0].max(level.size[1]) <= limit)
            .unwrap_or(heights.levels.len() - 1);
        let levels = &heights.levels[skipped..];
        let texture = device.create_texture(&Self::descriptor(levels[0].size, levels.len() as u32));
        for (number, level) in levels.iter().enumerate() {
            let [width, height] = level.size;
            let texels: Vec<u16> = level.meters().map(half).collect();
            write_heights(
                queue,
                &texture,
                number as u32,
                [0; 2],
                [width, height],
                &texels,
            );
        }
        let [min_x, min_y, max_x, max_y] = heights.bounds;
        let near = std::array::from_fn(|_| NearTexture::empty(device));
        let snow_line = device.create_texture(&Self::descriptor([SNOW_POINTS; 2], 1));
        let line: Vec<u16> = snow::over(projection, heights.bounds, SNOW_POINTS)
            .map(half)
            .collect();
        write_heights(queue, &snow_line, 0, [0; 2], [SNOW_POINTS; 2], &line);
        Self {
            bind_group: Self::bind(device, layout, &texture, &near, &snow_line),
            texture,
            near,
            snow_line,
            origin: [min_x, min_y],
            per_unit: [1.0 / (max_x - min_x), 1.0 / (max_y - min_y)],
            cell: (max_x - min_x) / levels[0].size[0] as f32,
            finest: heights.cell() / (1 << heights.details.len()) as f32,
            levels: levels.len() as u32,
        }
    }

    /// Nivået der en rute er omtrent så bred som `reach` kartenheter, som
    /// [`Heights::level`].
    fn level(&self, reach: f32) -> f32 {
        if self.cell <= 0.0 {
            return 0.0;
        }
        let finer = self.near.iter().filter(|near| near.slots != [0; 2]).count();
        (reach / self.cell)
            .log2()
            .clamp(-(finer as f32), self.levels as f32 - 1.0)
    }
}

impl NearTexture {
    fn empty(device: &wgpu::Device) -> Self {
        Self {
            texture: device.create_texture(&ReliefScene::descriptor([1, 1], 1)),
            slots: [0; 2],
            side: 1.0,
            window: [0.0; 4],
            tiles: Vec::new(),
        }
    }

    /// En ny tekstur er nullet, så den gir ingen forskjell før den får fliser.
    fn new(device: &wgpu::Device, layer: &heights::NearLayer) -> Self {
        let size = layer.slots.map(|slots| slots * TILE);
        Self {
            texture: device.create_texture(&ReliefScene::descriptor(size, 1)),
            slots: layer.slots,
            side: layer.side,
            window: layer.window(),
            tiles: vec![None; layer.tiles().len()],
        }
    }

    /// Det skyggeren trenger for å lese laget.
    fn scale(&self) -> [f32; 4] {
        let [x, y] = self
            .slots
            .map(|slots| 1.0 / (slots.max(1) as f32 * self.side));
        [x, y, heights::EDGE / self.side, 0.0]
    }
}

/// Skriver høyder i halv presisjon til en del av en tekstur.
fn write_heights(
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    mip_level: u32,
    [x, y]: [u32; 2],
    [width, height]: [u32; 2],
    texels: &[u16],
) {
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level,
            origin: wgpu::Origin3d { x, y, z: 0 },
            aspect: wgpu::TextureAspect::All,
        },
        bytemuck::cast_slice(texels),
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(2 * width),
            rows_per_image: None,
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
}

/// Et tall som halv presisjon. Det som er for smått, blir null.
fn half(value: f32) -> u16 {
    let bits = value.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exponent = ((bits >> 23) & 0xff) as i32 - 112;
    if exponent <= 0 {
        return sign;
    }
    if exponent >= 31 {
        return sign | 0x7bff;
    }
    // Avrundingen kan gå over i eksponenten, og det blir riktig.
    let rounded = ((exponent as u32) << 10) + (((bits & 0x007f_ffff) + 0x1000) >> 13);
    sign | rounded.min(0x7bff) as u16
}

/// Styrken i et rutenett, og køen den lastes opp med.
struct Strengths<'a> {
    queue: &'a wgpu::Queue,
    bounds: [f32; 4],
    size: [u32; 2],
    values: &'a [u8],
}

impl FadeScene {
    /// Teksturen har det som er borte, altså det motsatte av styrken. En ny
    /// tekstur er nullet, så uten `fade` har kartet full styrke overalt.
    fn new(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        sampler: &wgpu::Sampler,
        fade: Option<Strengths<'_>>,
    ) -> Self {
        let fade = fade.filter(|fade| {
            fade.size[0] * fade.size[1] > 0
                && fade.values.len() as u32 == fade.size[0] * fade.size[1]
        });
        let (size, bounds) = match fade {
            Some(ref fade) => (fade.size, fade.bounds),
            None => ([1, 1], [0.0, 0.0, 1.0, 1.0]),
        };
        let descriptor = wgpu::TextureDescriptor {
            label: Some("map fade"),
            size: wgpu::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        };
        let texture = match fade {
            Some(fade) => {
                let gone: Vec<u8> = fade.values.iter().map(|strength| 255 - strength).collect();
                device.create_texture_with_data(
                    fade.queue,
                    &descriptor,
                    wgpu::util::TextureDataOrder::LayerMajor,
                    &gone,
                )
            }
            None => device.create_texture(&descriptor),
        };
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("map fade"),
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(
                        &texture.create_view(&wgpu::TextureViewDescriptor::default()),
                    ),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
            ],
        });
        Self {
            bind_group,
            origin: [bounds[0], bounds[1]],
            per_unit: [
                1.0 / (bounds[2] - bounds[0]).max(f32::MIN_POSITIVE),
                1.0 / (bounds[3] - bounds[1]).max(f32::MIN_POSITIVE),
            ],
        }
    }
}

fn buffer(
    device: &wgpu::Device,
    label: &str,
    contents: &[u8],
    usage: wgpu::BufferUsages,
) -> wgpu::Buffer {
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some(label),
        contents,
        usage,
    })
}

/// Radene i en tekstur fra [`MapRenderer::color_lookup`].
const COLOR_ROWS: u32 = 3;

/// Skriver en tekstur fra [`MapRenderer::color_lookup`]. Den har tre rader
/// med én piksel per farge: fargen, fargen før, og i rødt fargeendringen som
/// bytter den ene med den andre. Farger som mangler i `floods` følger ingen.
fn write_colors(
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    colors: &[[u8; 4]],
    before: &[[u8; 4]],
    floods: &[u8],
    lit: &[bool],
) {
    let follows = (0..colors.len()).map(|index| {
        let flood = floods.get(index).copied().unwrap_or(NO_FLOOD);
        let lit = lit.get(index).copied().unwrap_or(false);
        [flood, if lit { u8::MAX } else { 0 }, 0, 0]
    });
    let rows: Vec<[u8; 4]> = colors
        .iter()
        .chain(before)
        .copied()
        .chain(follows)
        .collect();
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        bytemuck::cast_slice(&rows),
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(4 * colors.len() as u32),
            rows_per_image: None,
        },
        wgpu::Extent3d {
            width: colors.len() as u32,
            height: COLOR_ROWS,
            depth_or_array_layers: 1,
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heights_and_slopes_fit_in_half_precision() {
        assert_eq!(half(0.0), 0);
        assert_eq!(half(1.0), 0x3c00);
        assert_eq!(half(-0.5), 0xb800);
        // Galdhøpiggen. Trinnene er to meter i den høyden.
        assert_eq!(half(2469.0), half(2468.0) + 1);
        assert_eq!(half(1e9), 0x7bff);
        assert_eq!(half(1e-9), 0);
    }

    #[test]
    fn roads_thin_with_distance_down_to_a_floor() {
        let thinning = RoadThinning {
            full_at: 4.0,
            thinnest: 0.4,
        };
        assert_eq!(thinning.width_at(4.0), 1.0);
        // Nærmere enn full bredde blir de ikke bredere.
        assert_eq!(thinning.width_at(40.0), 1.0);
        // En firedel av målestokken gir halve bredden.
        assert_eq!(thinning.width_at(1.0), 0.5);
        assert_eq!(thinning.width_at(0.01), 0.4);
        assert_eq!(thinning.width_at(0.0), 0.4);
        assert_eq!(RoadThinning::NONE.width_at(0.01), 1.0);
    }

    #[test]
    fn ties_keep_their_distance_on_the_screen_as_the_map_zooms() {
        let ties = Ties {
            every: 8.0,
            thick: 1.0,
            reach: 4.0,
            gap: 0.0,
        };
        let mut scale = 0.001;
        while scale < 10.0 {
            let (period, fade) = ties.spacing(scale);
            let shown = period * scale;
            assert!(shown > 4.0 - 1e-3 && shown <= 8.0 + 1e-3, "{shown}");
            assert!((0.0..=1.0).contains(&fade));
            scale *= 1.07;
        }
        // Rett før avstanden dobles, er annenhver sville borte. Rett etter
        // står alle, og de er de samme som sto igjen.
        let (before, fading) = ties.spacing(1.0 / 1.999);
        let (after, standing) = ties.spacing(1.0 / 2.001);
        assert_eq!((before * 2.0, after), (16.0, 16.0));
        assert!(fading > 0.99 && standing == 0.0);
    }

    #[test]
    fn a_rail_segment_knows_how_far_along_its_line_it_begins() {
        let segments = [
            [0.0, 0.0, 3.0, 4.0],
            [3.0, 4.0, 3.0, 10.0],
            // En ny strek begynner et annet sted.
            [20.0, 0.0, 21.0, 0.0],
            [21.0, 0.0, 25.0, 0.0],
        ];
        let along: Vec<f32> = distances_along(&segments).collect();
        assert_eq!(along, [0.0, 5.0, 0.0, 1.0]);
    }
}
