//! Ikonene i grensesnittet, tegnet som vektorer med eguis maler.
//!
//! Hvert ikon er noen få deler skrevet som SVG-stier. egui fyller bare
//! konvekse flater, så flatene deles i trekanter her. Det gjøres én gang per
//! ikon.

use std::sync::OnceLock;

use egui::{Color32, Mesh, Painter, Pos2, Rect, Shape, Stroke, vec2};

/// Én del av et ikon. Stiene bruker kommandoene M, L, H, V, C, S og Z.
pub(crate) enum Part {
    /// Flate i aksentfargen med strek i tekstfargen rundt.
    Area(&'static str),
    /// Strek i tekstfargen.
    Line(&'static str),
    /// Strek i aksentfargen.
    Mark(&'static str),
    /// Prikket strek i aksentfargen.
    Dotted(&'static str),
    /// Fylt flate i aksentfargen uten strek.
    Solid(&'static str),
    /// Fylt sirkel i aksentfargen: x, y og radius.
    Dot(f32, f32, f32),
    /// Fylt sirkel i tekstfargen.
    Speck(f32, f32, f32),
    /// Sirkel med strek i tekstfargen. `true` fyller den med aksentfargen, så
    /// det som ligger under ikke synes gjennom.
    Ring(f32, f32, f32, bool),
}

pub(crate) struct Icon {
    /// Bredden og høyden stiene er tegnet i.
    pub size: [f32; 2],
    /// Strekbredden i samme mål. Små ikoner har tynnere strek.
    line: f32,
    parts: &'static [Part],
    outlines: OnceLock<Vec<Vec<Outline>>>,
}

/// En sammenhengende strek i en sti, og trekantene som fyller den.
struct Outline {
    points: Vec<[f32; 2]>,
    closed: bool,
    triangles: Vec<[u32; 3]>,
}

impl Icon {
    const fn new(size: [f32; 2], parts: &'static [Part]) -> Self {
        Self {
            size,
            line: if size[1] < 32.0 { 1.75 } else { 2.0 },
            parts,
            outlines: OnceLock::new(),
        }
    }

    fn outlines(&self) -> &[Vec<Outline>] {
        self.outlines.get_or_init(|| {
            self.parts
                .iter()
                .map(|part| match part {
                    Part::Area(path) | Part::Solid(path) => parse(path, true),
                    Part::Line(path) | Part::Mark(path) | Part::Dotted(path) => parse(path, false),
                    Part::Dot(..) | Part::Speck(..) | Part::Ring(..) => Vec::new(),
                })
                .collect()
        })
    }

    /// Tegner ikonet så stort som mulig midt i `rect`.
    pub fn paint(&self, painter: &Painter, rect: Rect, ink: Color32, accent: Color32) {
        let scale = (rect.width() / self.size[0]).min(rect.height() / self.size[1]);
        let origin = rect.center() - vec2(self.size[0], self.size[1]) * scale / 2.0;
        let at = |[x, y]: [f32; 2]| origin + vec2(x, y) * scale;
        let width = (self.line * scale).max(1.0);
        let wash = accent.gamma_multiply(0.4);
        let fill = |outline: &Outline, color: Color32| {
            let mut mesh = Mesh::default();
            for point in &outline.points {
                mesh.colored_vertex(at(*point), color);
            }
            for [a, b, c] in &outline.triangles {
                mesh.add_triangle(*a, *b, *c);
            }
            painter.add(Shape::mesh(mesh));
        };
        let stroke = |outline: &Outline, color: Color32| {
            let points: Vec<Pos2> = outline.points.iter().map(|point| at(*point)).collect();
            let stroke = Stroke::new(width, color);
            painter.add(if outline.closed {
                Shape::closed_line(points, stroke)
            } else {
                Shape::line(points, stroke)
            });
        };
        for (part, outlines) in self.parts.iter().zip(self.outlines()) {
            match part {
                Part::Area(_) => {
                    for outline in outlines {
                        fill(outline, wash);
                        stroke(outline, ink);
                    }
                }
                Part::Solid(_) => outlines.iter().for_each(|outline| fill(outline, accent)),
                Part::Line(_) => outlines.iter().for_each(|outline| stroke(outline, ink)),
                Part::Mark(_) => outlines.iter().for_each(|outline| stroke(outline, accent)),
                Part::Dotted(_) => {
                    for outline in outlines {
                        for point in dots(&outline.points, 6.0) {
                            painter.circle_filled(at(point), width * 0.55, accent);
                        }
                    }
                }
                Part::Dot(x, y, radius) => {
                    painter.circle_filled(at([*x, *y]), radius * scale, accent);
                }
                Part::Speck(x, y, radius) => {
                    painter.circle_filled(at([*x, *y]), radius * scale, ink);
                }
                Part::Ring(x, y, radius, filled) => {
                    let fill = if *filled {
                        accent
                    } else {
                        Color32::TRANSPARENT
                    };
                    painter.circle(at([*x, *y]), radius * scale, fill, Stroke::new(width, ink));
                }
            }
        }
    }
}

/// Punkter med jevn avstand langs en strek.
fn dots(points: &[[f32; 2]], gap: f32) -> Vec<[f32; 2]> {
    let mut out = Vec::new();
    let mut left = 0.0;
    for pair in points.windows(2) {
        let [a, b] = [pair[0], pair[1]];
        let length = (b[0] - a[0]).hypot(b[1] - a[1]);
        while left <= length {
            let t = if length > 0.0 { left / length } else { 0.0 };
            out.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
            left += gap;
        }
        left -= length;
    }
    out
}

/// Leser en SVG-sti og gjør kurvene om til rette stykker. Med `fill` lukkes
/// alle strekene og deles i trekanter.
fn parse(path: &str, fill: bool) -> Vec<Outline> {
    const STEPS: usize = 10;
    let bytes = path.as_bytes();
    let mut at = 0;
    let mut outlines: Vec<Outline> = Vec::new();
    let mut points: Vec<[f32; 2]> = Vec::new();
    let mut pos = [0.0_f32; 2];
    let mut start = pos;
    let mut control: Option<[f32; 2]> = None;
    let mut command = b'M';
    let mut finish = |points: &mut Vec<[f32; 2]>, closed: bool| {
        let mut points = std::mem::take(points);
        points.dedup();
        if (closed || fill) && points.len() > 1 && points.first() == points.last() {
            points.pop();
        }
        if points.len() > 1 {
            let triangles = if fill {
                triangulate(&points)
            } else {
                Vec::new()
            };
            outlines.push(Outline {
                points,
                closed,
                triangles,
            });
        }
    };
    loop {
        while at < bytes.len() && (bytes[at] == b' ' || bytes[at] == b',') {
            at += 1;
        }
        if at >= bytes.len() {
            break;
        }
        if bytes[at].is_ascii_alphabetic() {
            command = bytes[at];
            at += 1;
            if command.eq_ignore_ascii_case(&b'z') {
                finish(&mut points, true);
                pos = start;
                control = None;
                continue;
            }
        }
        let relative = command.is_ascii_lowercase();
        let count = match command.to_ascii_lowercase() {
            b'm' | b'l' => 2,
            b'h' | b'v' => 1,
            b'c' => 6,
            b's' => 4,
            other => panic!("ukjent kommando {} i ikonsti", other as char),
        };
        let mut values = [0.0_f32; 6];
        for value in values.iter_mut().take(count) {
            *value = number(bytes, &mut at);
        }
        let point = |x: f32, y: f32| {
            if relative {
                [pos[0] + x, pos[1] + y]
            } else {
                [x, y]
            }
        };
        if points.is_empty() && !command.eq_ignore_ascii_case(&b'm') {
            points.push(pos);
        }
        match command.to_ascii_lowercase() {
            b'm' => {
                finish(&mut points, false);
                pos = point(values[0], values[1]);
                start = pos;
                points.push(pos);
                control = None;
                // Flere tallpar etter M er rette streker.
                command = if relative { b'l' } else { b'L' };
            }
            b'l' | b'h' | b'v' => {
                pos = match command.to_ascii_lowercase() {
                    b'l' => point(values[0], values[1]),
                    b'h' => [point(values[0], 0.0)[0], pos[1]],
                    _ => [pos[0], point(0.0, values[0])[1]],
                };
                points.push(pos);
                control = None;
            }
            curve => {
                let (first, second, end) = if curve == b'c' {
                    (
                        point(values[0], values[1]),
                        point(values[2], values[3]),
                        point(values[4], values[5]),
                    )
                } else {
                    // S speiler forrige kurves siste kontrollpunkt.
                    let first = control.map_or(pos, |c| [2.0 * pos[0] - c[0], 2.0 * pos[1] - c[1]]);
                    (
                        first,
                        point(values[0], values[1]),
                        point(values[2], values[3]),
                    )
                };
                for step in 1..=STEPS {
                    let t = step as f32 / STEPS as f32;
                    let u = 1.0 - t;
                    let weights = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
                    let on = |axis: usize| {
                        weights[0] * pos[axis]
                            + weights[1] * first[axis]
                            + weights[2] * second[axis]
                            + weights[3] * end[axis]
                    };
                    points.push([on(0), on(1)]);
                }
                control = Some(second);
                pos = end;
            }
        }
    }
    finish(&mut points, false);
    outlines
}

/// Neste tall i stien. SVG lar et minustegn eller et nytt punktum starte et
/// nytt tall uten mellomrom.
fn number(bytes: &[u8], at: &mut usize) -> f32 {
    while *at < bytes.len() && (bytes[*at] == b' ' || bytes[*at] == b',') {
        *at += 1;
    }
    let start = *at;
    if *at < bytes.len() && bytes[*at] == b'-' {
        *at += 1;
    }
    let mut dot = false;
    while *at < bytes.len() && (bytes[*at].is_ascii_digit() || (bytes[*at] == b'.' && !dot)) {
        dot |= bytes[*at] == b'.';
        *at += 1;
    }
    std::str::from_utf8(&bytes[start..*at])
        .ok()
        .and_then(|text| text.parse().ok())
        .unwrap_or_else(|| panic!("ventet et tall ved tegn {start} i ikonsti"))
}

/// Deler en enkel mangekant i trekanter ved å klippe ører.
fn triangulate(points: &[[f32; 2]]) -> Vec<[u32; 3]> {
    let cross = |a: [f32; 2], b: [f32; 2], c: [f32; 2]| {
        (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
    };
    let count = points.len();
    let area: f32 = (0..count)
        .map(|i| {
            let (a, b) = (points[i], points[(i + 1) % count]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum();
    // Hjørnene går mot klokken, så et øre har positivt kryssprodukt.
    let mut left: Vec<u32> = (0..count as u32).collect();
    if area < 0.0 {
        left.reverse();
    }
    let mut triangles = Vec::new();
    while left.len() > 3 {
        let size = left.len();
        let ear = (0..size).find(|&i| {
            let [a, b, c] = [left[(i + size - 1) % size], left[i], left[(i + 1) % size]];
            let [pa, pb, pc] = [a, b, c].map(|index| points[index as usize]);
            cross(pa, pb, pc) >= 0.0
                && !left.iter().any(|&other| {
                    let p = points[other as usize];
                    other != a
                        && other != b
                        && other != c
                        && cross(pa, pb, p) > 0.0
                        && cross(pb, pc, p) > 0.0
                        && cross(pc, pa, p) > 0.0
                })
        });
        // Uten et øre er mangekanten ikke enkel. Da klippes første hjørne,
        // så løkken alltid blir ferdig.
        let i = ear.unwrap_or(0);
        triangles.push([left[(i + size - 1) % size], left[i], left[(i + 1) % size]]);
        left.remove(i);
    }
    if let [a, b, c] = left[..] {
        triangles.push([a, b, c]);
    }
    triangles
}

const BOX: [f32; 2] = [64.0, 64.0];
const SMALL: [f32; 2] = [24.0, 24.0];

/// En pil opp og en ned, for å bytte fra og til.
pub(crate) static SWAP: Icon = Icon::new(
    SMALL,
    &[
        Part::Line("M8 19V5M4 9l4-4 4 4"),
        Part::Line("M16 5v14M12 15l4 4 4-4"),
    ],
);

/// Fjerner noe fra en liste.
pub(crate) static REMOVE: Icon = Icon::new(SMALL, &[Part::Line("M7 7l10 10M17 7L7 17")]);

const LAND: &str = "M8 22l16-10 18 4 14 14-6 20-22 6-16-10z";

/// «Finn»: et område på et kart, truffet av et trykk.
pub(crate) static FIND: Icon = Icon::new(
    BOX,
    &[
        Part::Area(LAND),
        Part::Line("M24 12l4 18M8 22l20 8"),
        Part::Area("M28 30h28l-6 20-22 6z"),
        Part::Ring(39.0, 41.0, 8.0, false),
        Part::Speck(39.0, 41.0, 3.0),
    ],
);

/// «Navngi»: et område uten navn.
pub(crate) static NAME: Icon = Icon::new(
    BOX,
    &[
        Part::Area(LAND),
        Part::Mark("M26 27c0-9 13-9 13 0 0 6-6.5 5-6.5 12"),
        Part::Dot(32.5, 45.0, 2.2),
    ],
);

/// «Plasser»: en nål, og avstanden til stedet.
pub(crate) static PIN: Icon = Icon::new(
    BOX,
    &[
        Part::Area("M24 44c-9-12-13-18-13-25c0-7.2 5.8-13 13-13s13 5.8 13 13c0 7-4 13-13 25z"),
        Part::Speck(24.0, 19.0, 4.0),
        Part::Dotted("M28 46L49 54"),
        Part::Ring(53.0, 54.0, 4.0, true),
    ],
);

/// «Reise»: stoppene langs en strekning. Det neste er ikke fylt.
pub(crate) static JOURNEY: Icon = Icon::new(
    BOX,
    &[
        Part::Dotted("M12 50C30 50 20 32 34 30S44 14 54 12"),
        Part::Ring(12.0, 50.0, 5.0, true),
        Part::Ring(33.0, 30.0, 5.0, true),
        Part::Ring(53.0, 12.0, 5.0, false),
    ],
);

/// «Underveis»: pilen som viser hvor du er, på vei til neste stopp.
pub(crate) static LIVE: Icon = Icon::new(
    BOX,
    &[
        Part::Dotted("M10 54C22 54 20 44 32 38S46 22 54 12"),
        Part::Ring(10.0, 54.0, 4.0, true),
        Part::Ring(54.0, 12.0, 4.0, false),
        Part::Area("M32 24L45 52L32 45L19 52z"),
    ],
);

/// Et sikte, som i merket på moduser som bruker posisjonen.
pub(crate) static GPS: Icon = Icon::new(
    SMALL,
    &[
        Part::Ring(12.0, 12.0, 7.0, false),
        Part::Line("M12 1v4M12 19v4M1 12h4M19 12h4"),
        Part::Dot(12.0, 12.0, 2.5),
    ],
);

pub(crate) static BACK: Icon = Icon::new(SMALL, &[Part::Line("M15 5l-7 7 7 7")]);

pub(crate) static SETTINGS: Icon = Icon::new(
    SMALL,
    &[
        Part::Line("M3 8h7M19 8h2M3 16h2M14 16h7"),
        Part::Ring(14.5, 8.0, 3.5, false),
        Part::Ring(9.5, 16.0, 3.5, false),
    ],
);

pub(crate) static COUNTIES: Icon = Icon::new(
    BOX,
    &[
        Part::Area(
            "M17 58c-6-3-8-11-4-18 3-5 8-8 12-14 5-7 11-13 19-17 5-3 12-3 14 1-2 4-8 4-12 8-6 5-10 12-13 18-2 6-1 14-5 19-3 4-7 5-11 3z",
        ),
        Part::Line("M13 44l15 4M22 30l11 6M32 19l8 7M44 9l4 9"),
    ],
);

pub(crate) static MUNICIPALITIES: Icon = Icon::new(
    BOX,
    &[
        Part::Area("M12 14l16-6 20 4 8 14-4 20-16 10-20-6-8-18z"),
        Part::Line(
            "M28 8l-2 16-14-10M26 24l16-2 6-10M42 22l14 4M42 22l2 16 8 8M44 38l-14 4-4-18M30 42l6 14M30 42l-14 8M26 24L8 32",
        ),
    ],
);

const SHIELD: &str = "M14 10h36v22c0 12-8 20-18 24-10-4-18-12-18-24z";

pub(crate) static COUNTY_ARMS: Icon =
    Icon::new(BOX, &[Part::Area(SHIELD), Part::Line("M32 10v46M14 30h36")]);

pub(crate) static MUNICIPALITY_ARMS: Icon = Icon::new(
    BOX,
    &[
        Part::Area(SHIELD),
        Part::Dot(32.0, 26.0, 6.0),
        Part::Mark("M23 40l9 7 9-7"),
    ],
);

pub(crate) static FLAGS: Icon = Icon::new(
    BOX,
    &[
        Part::Area("M16 12c8-4 14 4 22 0s10-2 12-2v24c-2 0-4-2-12 2s-14-4-22 0z"),
        Part::Line("M16 8v50"),
    ],
);

pub(crate) static TOWNS: Icon = Icon::new(
    BOX,
    &[
        Part::Area("M8 54V34h10v20M18 54V20h14v34M32 54V28h10v26M42 54V38h12v16z"),
        Part::Line("M4 54h56M23 27h4M23 34h4M23 41h4"),
        Part::Speck(37.0, 35.0, 1.0),
        Part::Speck(37.0, 42.0, 1.0),
        Part::Speck(13.0, 41.0, 1.0),
        Part::Speck(48.0, 45.0, 1.0),
        Part::Dot(25.0, 12.0, 3.5),
    ],
);

/// En by sett ovenfra: sentrum i midten og bydelene rundt.
pub(crate) static DISTRICTS: Icon = Icon::new(
    BOX,
    &[
        Part::Area("M32 8c13 0 24 11 24 24S45 56 32 56 8 45 8 32 19 8 32 8z"),
        Part::Line(
            "M39.5 34.7L54.6 40.2M31.3 40L29.9 55.9M24.5 34.7L9.4 40.2M26.9 25.9L16.6 13.6M36 25.1L44 11.2",
        ),
        Part::Ring(32.0, 32.0, 8.0, false),
    ],
);

pub(crate) static MOUNTAINS: Icon = Icon::new(
    BOX,
    &[
        Part::Area("M4 54l18-34 10 16 8-12 20 30z"),
        Part::Mark("M17 30l5 4 4-5M36 30l4 3 5-2"),
        Part::Line("M4 54h56"),
    ],
);

pub(crate) static FJORDS: Icon = Icon::new(
    BOX,
    &[
        Part::Area("M4 8h20c2 8-6 12-4 20s10 10 8 18-4 8-4 12H4z"),
        Part::Area("M60 8H40c2 8-4 12-2 20s10 12 8 20c-1 4-2 6-2 10h16z"),
        Part::Mark("M29 16c2-2 4-2 6 0M27 36c2-2 5-2 7 0M32 50c2-2 5-2 7 0"),
    ],
);

pub(crate) static LAKES: Icon = Icon::new(
    BOX,
    &[
        Part::Area(
            "M10 34c-2-12 10-20 22-18 8 1 10-4 18 0 8 5 6 18-2 24-6 5-8 10-18 10-12 0-18-6-20-16z",
        ),
        Part::Mark("M20 30c3-3 6-3 9 0s6 3 9 0M26 40c3-3 6-3 9 0s6 3 9 0"),
    ],
);

pub(crate) static ISLANDS: Icon = Icon::new(
    BOX,
    &[
        Part::Area(
            "M10 22c0-8 14-10 18-4 3 5-2 12-9 12-5 0-9-3-9-8zM36 36c2-8 16-8 20 0 2 6-4 12-11 11-6-1-10-5-9-11zM14 46c0-4 8-5 10-1 1 4-3 6-6 6-2 0-4-2-4-5z",
        ),
        Part::Mark("M34 14c3-3 6-3 9 0s6 3 9 0M30 56c3-3 6-3 9 0s6 3 9 0"),
    ],
);

/// Svalbard sett ovenfra: Spitsbergen med Isfjorden, Nordaustlandet,
/// Barentsøya og Edgeøya.
pub(crate) static SVALBARD: Icon = Icon::new(
    BOX,
    &[
        Part::Area(
            "M26 33L23 33L16 37L17 44L16 47L24 60L28 47L30 46L30 39L33 37L32 31L40 27L32 21L32 16L29 10L22 12L13 11L10 14L11 26L14 34L18 33L19 28z",
        ),
        Part::Area("M34 8L31 11L38 19L43 18L46 20L50 18L54 11L52 6L40 5L35 4z"),
        Part::Area("M40 31L36 31L38 35L42 35z"),
        Part::Area("M47 40L44 35L39 37L45 49L49 42z"),
    ],
);
pub(crate) static GLACIERS: Icon = Icon::new(
    BOX,
    &[
        Part::Line("M4 54l16-30 8 10 10-18 22 38z"),
        Part::Area("M28 34l10-18 9 16-6 10-4 12H27l5-12z"),
        Part::Mark("M36 26l4 4M33 38l6 2M32 48l5 1"),
    ],
);

pub(crate) static ROUTE: Icon = Icon::new(
    BOX,
    &[
        Part::Dotted("M14 50c14 0 6-14 18-16s8-14 18-18"),
        Part::Area("M14 50c-5-7-7-10-7-14c0-3.870 3.130-7 7-7s7 3.130 7 7c0 4-2 7-7 14z"),
        Part::Area("M50 30c-5-7-7-10-7-14c0-3.870 3.130-7 7-7s7 3.130 7 7c0 4-2 7-7 14z"),
        Part::Dot(14.0, 36.0, 2.5),
        Part::Dot(50.0, 16.0, 2.5),
    ],
);

/// Et tog sett forfra, på sporet.
pub(crate) static STATIONS: Icon = Icon::new(
    BOX,
    &[
        Part::Area("M20 8h24c5 0 8 3 8 8v24c0 5-3 8-8 8H20c-5 0-8-3-8-8V16c0-5 3-8 8-8z"),
        Part::Line("M19 16h26v14H19zM23 48l-7 10M41 48l7 10M19 54h26"),
        Part::Speck(21.0, 39.0, 2.2),
        Part::Speck(43.0, 39.0, 2.2),
    ],
);

/// En kraftmast med ledninger ut til sidene.
pub(crate) static POWER: Icon = Icon::new(
    BOX,
    &[
        Part::Area("M28 8h8l3 14 7 34h-7l-7-13-7 13h-7l7-34z"),
        Part::Line("M12 22h40M16 34h32M25 22l14 12M39 22L25 34M23 34l9 9 9-9"),
        Part::Line("M12 22v5M52 22v5M16 34v5M48 34v5"),
        Part::Mark("M5 29C7 29 10 28.500 12 27M59 29C57 29 54 28.500 52 27"),
    ],
);

/// Et kalenderblad med en merket dag.
pub(crate) static EVENTS: Icon = Icon::new(
    BOX,
    &[
        Part::Area("M12 16h40v38h-40z"),
        Part::Line("M12 27h40M22 10v10M42 10v10"),
        Part::Dot(32.0, 41.0, 5.5),
        Part::Speck(21.0, 36.0, 1.2),
        Part::Speck(43.0, 36.0, 1.2),
        Part::Speck(21.0, 46.0, 1.2),
        Part::Speck(43.0, 46.0, 1.2),
    ],
);

/// En stavkirke med tak i to etasjer.
pub(crate) static LANDMARKS: Icon = Icon::new(
    BOX,
    &[
        Part::Area("M18 54V40h28v14z"),
        Part::Area("M26 36V22h12v14z"),
        Part::Area("M12 42l20-14 20 14z"),
        Part::Area("M22 24l10-10 10 10z"),
        Part::Area("M30 15l2-9 2 9z"),
        Part::Line("M6 54h52M29 54v-7h6v7"),
    ],
);

/// Veien i bredformat, til flisen som går over to kolonner.
pub(crate) static ROUTE_WIDE: Icon = Icon::new(
    [300.0, 60.0],
    &[
        Part::Dotted("M16 52c36 0 34-26 72-24s36 22 68 16 32-26 62-26 34 10 66 4"),
        Part::Area("M16 52c-5-7-7-10-7-14c0-3.870 3.130-7 7-7s7 3.130 7 7c0 4-2 7-7 14z"),
        Part::Area("M284 22c-5-7-7-10-7-14c0-3.870 3.130-7 7-7s7 3.130 7 7c0 4-2 7-7 14z"),
        Part::Dot(16.0, 38.0, 2.5),
        Part::Dot(284.0, 8.0, 2.5),
        Part::Ring(88.0, 28.0, 4.5, true),
        Part::Ring(156.0, 44.0, 4.5, true),
        Part::Ring(218.0, 18.0, 4.5, true),
        Part::Line("M108 56l10-14 6 8 5-6 9 12zM176 18v-7h7v7M183 18V7h6v11M172 18h21"),
    ],
);

pub(crate) static COUNTRIES: Icon = Icon::new(
    BOX,
    &[
        Part::Ring(32.0, 32.0, 24.0, false),
        Part::Area(
            "M22 16c6-4 12-2 14 2s-2 6-4 10 4 6 2 12-8 6-10 2-2-8-6-10-2-12 4-16zM42 30c4-2 10 0 10 5s-4 9-8 8-6-10-2-13z",
        ),
        Part::Line("M8 32h8M40 54c6-6 8-14 8-22"),
    ],
);

pub(crate) static SEAS: Icon = Icon::new(
    BOX,
    &[
        Part::Area("M32 8c13.3 0 24 10.7 24 24s-10.7 24-24 24s-24-10.7-24-24s10.7-24 24-24z"),
        Part::Mark("M15 24c3-3 6-3 9 0s6 3 9 0s6-3 9 0s6 3 9 0"),
        Part::Mark("M12 34c3-3 6-3 9 0s6 3 9 0s6-3 9 0s6 3 9 0"),
        Part::Mark("M20 44c3-3 6-3 9 0s6 3 9 0s6-3 9 0"),
    ],
);

pub(crate) static CAPITALS: Icon = Icon::new(
    BOX,
    &[
        Part::Area(
            "M32 58C20 44 14 36 14 26c0-9.940 8.060-18 18-18s18 8.060 18 18c0 10-6 18-18 32z",
        ),
        Part::Solid("M32 14l3.5 7.5 8 1-6 5.5 1.600 8-7.100-4-7.100 4 1.600-8-6-5.500 8-1z"),
    ],
);

/// Et land delt i delstater, med én av dem uthevet.
pub(crate) static STATES: Icon = Icon::new(
    BOX,
    &[
        Part::Area(
            "M7 20H36l4 3 4-1 2 4 4-2 5-5 3-3 1 3-3 5-1 5-2 4-2 4-2 4 3 7-2 2-3-7-6 0-4 2-4 6-3-5-4-3-4 0-7-2-6-8-2-7z",
        ),
        Part::Solid("M22 31H38V44.5L37 45 33 51 30 46 26 43H22z"),
        Part::Line("M22 20V43M38 21.5V44.5M8.500 31H38M38 33H53"),
    ],
);

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [&Icon; 29] = [
        &FIND,
        &NAME,
        &PIN,
        &JOURNEY,
        &LIVE,
        &GPS,
        &BACK,
        &SWAP,
        &REMOVE,
        &SETTINGS,
        &COUNTIES,
        &MUNICIPALITIES,
        &TOWNS,
        &DISTRICTS,
        &MOUNTAINS,
        &FJORDS,
        &LAKES,
        &ISLANDS,
        &GLACIERS,
        &SVALBARD,
        &ROUTE,
        &ROUTE_WIDE,
        &STATIONS,
        &POWER,
        &LANDMARKS,
        &COUNTRIES,
        &CAPITALS,
        &STATES,
        &SEAS,
    ];

    #[test]
    fn every_icon_stays_inside_its_box() {
        for icon in ALL {
            for outline in icon.outlines().iter().flatten() {
                for [x, y] in &outline.points {
                    assert!((0.0..=icon.size[0]).contains(x), "x {x} utenfor");
                    assert!((0.0..=icon.size[1]).contains(y), "y {y} utenfor");
                }
            }
        }
    }

    #[test]
    fn every_area_is_fully_triangulated() {
        for icon in ALL {
            for (part, outlines) in icon.parts.iter().zip(icon.outlines()) {
                if !matches!(part, Part::Area(_) | Part::Solid(_)) {
                    continue;
                }
                assert!(!outlines.is_empty());
                for outline in outlines {
                    assert_eq!(outline.triangles.len(), outline.points.len() - 2);
                    // Trekantene dekker like mye som mangekanten.
                    let area = |points: &[[f32; 2]]| {
                        (0..points.len())
                            .map(|i| {
                                let (a, b) = (points[i], points[(i + 1) % points.len()]);
                                a[0] * b[1] - b[0] * a[1]
                            })
                            .sum::<f32>()
                            .abs()
                            / 2.0
                    };
                    let covered: f32 = outline
                        .triangles
                        .iter()
                        .map(|corners| area(&corners.map(|index| outline.points[index as usize])))
                        .sum();
                    let whole = area(&outline.points);
                    assert!(
                        (covered - whole).abs() < whole * 0.01,
                        "{covered} mot {whole}"
                    );
                }
            }
        }
    }

    #[test]
    fn reads_compact_numbers_and_smooth_curves() {
        let outlines = parse("M0 0c1-1 2-1 3 0s2 1 3 0", false);
        assert_eq!(outlines.len(), 1);
        assert_eq!(outlines[0].points.last(), Some(&[6.0, 0.0]));
        let outlines = parse("M1.5.5l-1-.5z", false);
        assert_eq!(outlines[0].points, vec![[1.5, 0.5], [0.5, 0.0]]);
    }
}
