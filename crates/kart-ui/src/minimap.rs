//! Minikartet: hele brettet i et lite felt, med en ramme rundt utsnittet
//! hovedkartet viser. Det kommer fram når spilleren har zoomet inn.
//!
//! Kartet tegnes én gang til et lite bilde på prosessoren. Da trengs verken
//! en ekstra renderer eller ny geometri hvert bilde.

use egui::{Color32, Rect, Sense, Stroke, pos2, vec2};
use kart_core::camera::Camera;
use kart_core::geo::point_in_triangle;
use kart_core::map::{CONTEXT, LoadedMap};

use crate::theme::Palette;

/// Minikartet kommer fram når hovedkartet er zoomet så mye inn, målt mot
/// kameraet som viser hele brettet.
const SHOW_ZOOM: f32 = 1.6;
/// Det forsvinner først når zoomen er nede på dette. Avstanden til
/// [`SHOW_ZOOM`] hindrer at det blinker rundt terskelen.
const HIDE_ZOOM: f32 = 1.3;
const FADE_SECONDS: f32 = 0.18;
/// Lengste side i bildet, i piksler.
const IMAGE_SIDE: f32 = 256.0;
/// Prøver per piksel langs hver akse. Flere prøver gir mykere kanter.
const SAMPLES: usize = 3;
/// Luft mot skjermkanten og mot kortene.
const MARGIN: f32 = 12.0;
const GAP: f32 = 8.0;
/// Rammen rundt bildet.
const INSET: f32 = 3.0;
/// Mindre enn dette er minikartet ikke til hjelp, og da vises det ikke.
const MIN_SIDE: f32 = 44.0;
/// Brettet fyller så mye av minikartet langs den lengste siden. Resten er
/// luft, så landet ikke ligger helt ute i rammen og naboene synes.
const BOARD_SHARE: f32 = 0.8;
/// Utsnittet tegnes aldri mindre enn dette, så det synes ved kraftig zoom.
const MIN_VIEW: f32 = 7.0;
/// Prikken på stedet som er markert på hovedkartet, og kanten rundt den.
const DOT_RADIUS: f32 = 2.5;
const DOT_EDGE: f32 = 1.0;

/// Det minikartet trenger fra spillskjermen for å tegne seg.
pub struct Scene<'a> {
    /// Skjermen innenfor hakk og hjemstrek.
    pub safe: Rect,
    /// Kortene minikartet må holde seg unna.
    pub prompt: Rect,
    pub answers: Rect,
    pub map: &'a LoadedMap,
    /// Ruten på et veibrett, i kartenheter.
    pub route: Option<&'a [[f32; 2]]>,
    /// Stedet som er markert på hovedkartet, og fargen på prikken der. Et
    /// sted spilleren leter etter, skal ikke være med.
    pub marked: Option<([f32; 2], Color32)>,
    pub camera: &'a Camera,
    /// Zoom i forhold til kameraet som viser hele brettet.
    pub zoom: f32,
    pub palette: &'static Palette,
}

pub struct Minimap {
    /// Kartområdet minikartet viser, `[min_x, min_y, max_x, max_y]`.
    region: [f32; 4],
    shown: bool,
    /// Bildet og paletten det ble tegnet med.
    texture: Option<(egui::TextureHandle, &'static Palette)>,
}

impl Minimap {
    pub fn new(board_bounds: [f32; 4]) -> Self {
        Self {
            region: region(board_bounds),
            shown: false,
            texture: None,
        }
    }

    /// Tegner minikartet hvis det skal vises. Gir kartpunktet spilleren
    /// trykket på eller dro til, som hovedkartet skal sentreres om.
    ///
    /// `colors` gir fargen til hver minste enhet og til slutt omgivelsene,
    /// slik rendereren får dem. De må ikke avhenge av spørsmålet eller
    /// svarene, ellers røper minikartet hvor ting ligger.
    pub fn show(
        &mut self,
        ui: &egui::Ui,
        scene: &Scene,
        colors: impl FnOnce() -> Vec<[u8; 4]>,
    ) -> Option<[f32; 2]> {
        let ctx = ui.ctx();
        let [min_x, min_y, max_x, max_y] = self.region;
        let aspect = (max_x - min_x) / (max_y - min_y);
        let place = place(scene.safe, scene.prompt, scene.answers, aspect);
        self.shown = visible(self.shown, scene.zoom) && place.is_some();
        let id = egui::Id::unique("minimap");
        let opacity = ctx.animate_bool_with_time(id, self.shown, FADE_SECONDS);
        let rect = place.filter(|_| opacity > 0.0)?;

        if self
            .texture
            .as_ref()
            .is_none_or(|(_, used)| !std::ptr::eq(*used, scene.palette))
        {
            let scale = IMAGE_SIDE / (max_x - min_x).max(max_y - min_y);
            let size = [
                (((max_x - min_x) * scale).round() as usize).max(1),
                (((max_y - min_y) * scale).round() as usize).max(1),
            ];
            let pixels = rasterize(
                &scene.map.positions,
                &scene.map.vertex_units,
                &scene.map.indices,
                &colors(),
                self.region,
                size,
            );
            let texture = ctx.load_texture(
                "minimap",
                egui::ColorImage::new(size, pixels),
                egui::TextureOptions::LINEAR,
            );
            self.texture = Some((texture, scene.palette));
        }
        let (texture, palette) = self.texture.as_ref()?;

        let shown = self.shown;
        let mut go_to = None;
        egui::Area::new(id)
            .fixed_pos(rect.min)
            .interactable(shown)
            .show(ctx, |ui| {
                ui.set_opacity(opacity);
                let sense = if shown {
                    Sense::click_and_drag()
                } else {
                    Sense::hover()
                };
                let (rect, response) = ui.allocate_exact_size(rect.size(), sense);
                let inner = rect.shrink(INSET);
                let to_screen = |point: [f32; 2]| {
                    pos2(
                        inner.min.x + (point[0] - min_x) / (max_x - min_x) * inner.width(),
                        inner.min.y + (point[1] - min_y) / (max_y - min_y) * inner.height(),
                    )
                };

                let painter = ui.painter();
                painter.rect(
                    rect,
                    crate::theme::LABEL_RADIUS,
                    palette.card,
                    Stroke::new(1.0, palette.card_line),
                    egui::StrokeKind::Inside,
                );
                let painter = painter.with_clip_rect(inner);
                painter.image(
                    texture.id(),
                    inner,
                    Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                    Color32::WHITE,
                );
                if let Some(route) = scene.route {
                    let line = route.iter().map(|&point| to_screen(point)).collect();
                    painter.add(egui::Shape::line(line, Stroke::new(1.5, palette.accent)));
                }

                // Utsnittet til hovedkartet. Når kartet lener seg, ser
                // spilleren mer av det som er langt unna, så feltet er
                // bredere øverst.
                let camera = scene.camera;
                let [right, below] = camera.viewport;
                let corners = [[0.0, 0.0], [right, 0.0], [right, below], [0.0, below]]
                    .map(|corner| to_screen(camera.screen_to_map(corner)));
                let leaning =
                    camera.tilt() > 0.0 && Rect::from_points(&corners).size().min_elem() > MIN_VIEW;
                let view = Rect::from_min_max(
                    to_screen(camera.screen_to_map([0.0, 0.0])),
                    to_screen(camera.screen_to_map(camera.viewport)),
                );
                let view = Rect::from_center_size(
                    view.center(),
                    view.size().max(vec2(MIN_VIEW, MIN_VIEW)),
                );
                let (fill, stroke) = (
                    palette.accent.gamma_multiply(0.2),
                    Stroke::new(1.5, palette.accent),
                );
                if leaning {
                    painter.add(egui::Shape::convex_polygon(corners.to_vec(), fill, stroke));
                } else {
                    painter.rect(view, 2.0, fill, stroke, egui::StrokeKind::Inside);
                }

                if let Some((at, color)) = scene.marked {
                    painter.circle(
                        to_screen(at),
                        DOT_RADIUS,
                        color,
                        Stroke::new(DOT_EDGE, palette.card),
                    );
                }

                if (response.is_pointer_button_down_on() || response.clicked())
                    && let Some(pos) = response.interact_pointer_pos()
                {
                    let pos = inner.clamp(pos);
                    go_to = Some([
                        min_x + (pos.x - inner.min.x) / inner.width() * (max_x - min_x),
                        min_y + (pos.y - inner.min.y) / inner.height() * (max_y - min_y),
                    ]);
                }
            });
        go_to
    }
}

/// Om minikartet skal vises, gitt om det vises nå og hvor mye hovedkartet
/// er zoomet inn.
fn visible(shown: bool, zoom: f32) -> bool {
    if shown {
        zoom > HIDE_ZOOM
    } else {
        zoom >= SHOW_ZOOM
    }
}

/// Kartområdet minikartet viser: brettet med luft rundt, utvidet til det ikke
/// er smalere enn 1:2 i noen retning.
fn region(board_bounds: [f32; 4]) -> [f32; 4] {
    let [min_x, min_y, max_x, max_y] = board_bounds;
    let center = [(min_x + max_x) / 2.0, (min_y + max_y) / 2.0];
    let width = (max_x - min_x).max(f32::EPSILON) / BOARD_SHARE;
    let height = (max_y - min_y).max(f32::EPSILON) / BOARD_SHARE;
    let (width, height) = (width.max(height / 2.0), height.max(width / 2.0));
    [
        center[0] - width / 2.0,
        center[1] - height / 2.0,
        center[0] + width / 2.0,
        center[1] + height / 2.0,
    ]
}

/// Hvor minikartet står: øverst til høyre. Er det plass ved siden av
/// spørsmålskortet, står det i hjørnet. Ellers står det under kortet og over
/// svarene. Gir `None` når det ikke er plass til et kart som kan leses.
fn place(safe: Rect, prompt: Rect, answers: Rect, aspect: f32) -> Option<Rect> {
    let narrow = safe.width() < 560.0;
    let max = if narrow {
        vec2(96.0, 112.0)
    } else {
        vec2(132.0, 150.0)
    };
    let fit = |max: egui::Vec2| {
        if aspect > max.x / max.y {
            vec2(max.x, max.x / aspect)
        } else {
            vec2(max.y * aspect, max.y)
        }
    };
    let cards_right = prompt.max.x.max(answers.max.x);
    let beside = safe.max.x - cards_right >= fit(max).x + GAP + MARGIN;
    let (top, bottom) = if beside {
        (safe.min.y + MARGIN, safe.max.y - MARGIN)
    } else {
        (prompt.max.y + GAP, answers.min.y - GAP)
    };
    let size = fit(vec2(max.x, max.y.min(bottom - top)));
    (size.min_elem() >= MIN_SIDE).then(|| {
        Rect::from_min_size(
            pos2(safe.max.x - MARGIN - size.x, top).round(),
            size.round(),
        )
    })
}

/// Tegner trekantene til et bilde på `size` piksler som dekker `region`.
/// `colors` har en farge per minste enhet og til slutt fargen på omgivelsene.
fn rasterize(
    positions: &[[f32; 2]],
    vertex_units: &[u32],
    indices: &[u32],
    colors: &[[u8; 4]],
    region: [f32; 4],
    size: [usize; 2],
) -> Vec<Color32> {
    let [width, height] = [size[0] * SAMPLES, size[1] * SAMPLES];
    let scale = [
        width as f32 / (region[2] - region[0]),
        height as f32 / (region[3] - region[1]),
    ];
    let mut samples = vec![[0u8; 4]; width * height];
    for corners in indices.as_chunks::<3>().0 {
        let unit = vertex_units[corners[0] as usize];
        let color = if unit == CONTEXT {
            colors.last()
        } else {
            colors.get(unit as usize)
        };
        let Some(&color) = color.filter(|color| color[3] > 0) else {
            continue;
        };
        let triangle = corners.map(|index| {
            let point = positions[index as usize];
            [
                (point[0] - region[0]) * scale[0],
                (point[1] - region[1]) * scale[1],
            ]
        });
        let low = |axis: usize| triangle.iter().map(|p| p[axis]).fold(f32::MAX, f32::min);
        let high = |axis: usize| triangle.iter().map(|p| p[axis]).fold(f32::MIN, f32::max);
        if high(0) < 0.0 || high(1) < 0.0 || low(0) > width as f32 || low(1) > height as f32 {
            continue;
        }
        // Prøvene ligger midt i rutene sine.
        let first = |value: f32| (value - 0.5).ceil().max(0.0) as usize;
        let last =
            |value: f32, count: usize| ((value - 0.5).floor() as isize).min(count as isize - 1);
        let (x0, y0) = (first(low(0)), first(low(1)));
        let (x1, y1) = (last(high(0), width), last(high(1), height));
        let mut hit = false;
        for y in y0 as isize..=y1 {
            for x in x0 as isize..=x1 {
                if point_in_triangle([x as f32 + 0.5, y as f32 + 0.5], triangle) {
                    samples[y as usize * width + x as usize] = color;
                    hit = true;
                }
            }
        }
        if !hit {
            // En trekant som faller mellom prøvene får den nærmeste, så små
            // øyer ikke forsvinner helt.
            let x = (triangle.iter().map(|p| p[0]).sum::<f32>() / 3.0) as isize;
            let y = (triangle.iter().map(|p| p[1]).sum::<f32>() / 3.0) as isize;
            if (0..width as isize).contains(&x) && (0..height as isize).contains(&y) {
                samples[y as usize * width + x as usize] = color;
            }
        }
    }

    let count = (SAMPLES * SAMPLES) as u32;
    let mut pixels = Vec::with_capacity(size[0] * size[1]);
    for y in 0..size[1] {
        for x in 0..size[0] {
            // Summen er forhåndsmultiplisert med dekningen.
            let mut sum = [0u32; 4];
            for sy in 0..SAMPLES {
                let row = (y * SAMPLES + sy) * width + x * SAMPLES;
                for sample in &samples[row..row + SAMPLES] {
                    let alpha = sample[3] as u32;
                    for channel in 0..3 {
                        sum[channel] += sample[channel] as u32 * alpha / 255;
                    }
                    sum[3] += alpha;
                }
            }
            let [r, g, b, a] = sum.map(|channel| (channel / count) as u8);
            pixels.push(Color32::from_rgba_premultiplied(r, g, b, a));
        }
    }
    pixels
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visibility_does_not_flicker_around_the_threshold() {
        assert!(!visible(false, 1.0));
        assert!(!visible(false, SHOW_ZOOM - 0.01));
        assert!(visible(false, SHOW_ZOOM));
        // Mellom tersklene blir det stående slik det var.
        let between = (SHOW_ZOOM + HIDE_ZOOM) / 2.0;
        assert!(visible(true, between));
        assert!(!visible(false, between));
        assert!(!visible(true, HIDE_ZOOM));
    }

    #[test]
    fn region_holds_the_board_and_is_never_a_sliver() {
        let [min_x, min_y, max_x, max_y] = region([0.0, 0.0, 10.0, 100.0]);
        assert!(min_y < 0.0 && max_y > 100.0);
        assert!(((max_x - min_x) / (max_y - min_y) - 0.5).abs() < 1e-4);
        assert!(((min_x + max_x) / 2.0 - 5.0).abs() < 1e-4);
    }

    fn cards(safe: Rect, answers_height: f32) -> (Rect, Rect) {
        let width = (safe.width() - 24.0).min(520.0);
        let left = safe.center().x - width / 2.0;
        (
            Rect::from_min_size(pos2(left, safe.min.y + 10.0), vec2(width, 70.0)),
            Rect::from_min_size(
                pos2(left, safe.max.y - 12.0 - answers_height),
                vec2(width, answers_height),
            ),
        )
    }

    #[test]
    fn phone_minimap_sits_between_the_cards() {
        let safe = Rect::from_min_size(pos2(0.0, 47.0), vec2(390.0, 763.0));
        let (prompt, answers) = cards(safe, 180.0);
        let rect = place(safe, prompt, answers, 0.6).unwrap();
        assert!(safe.contains_rect(rect));
        assert!(!rect.intersects(prompt) && !rect.intersects(answers));
        assert!(rect.min.y >= prompt.max.y);
    }

    #[test]
    fn wide_minimap_sits_in_the_corner_beside_the_cards() {
        let safe = Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 800.0));
        let (prompt, answers) = cards(safe, 180.0);
        let rect = place(safe, prompt, answers, 0.6).unwrap();
        assert!(safe.contains_rect(rect));
        assert!(!rect.intersects(prompt) && !rect.intersects(answers));
        assert!(rect.min.y < prompt.max.y && rect.min.x > prompt.max.x);
    }

    #[test]
    fn minimap_gives_way_when_the_cards_leave_no_room() {
        // Telefon på tvers med tastaturet oppe.
        let safe = Rect::from_min_size(pos2(0.0, 0.0), vec2(500.0, 220.0));
        let (prompt, answers) = cards(safe, 110.0);
        assert!(place(safe, prompt, answers, 0.6).is_none());
    }

    #[test]
    fn rasterize_fills_triangles_with_their_unit_color() {
        // To trekanter som deler bildet i en venstre enhet og omgivelser til høyre.
        let positions = [
            [0.0, 0.0],
            [4.0, 0.0],
            [0.0, 8.0],
            [4.0, 0.0],
            [4.0, 8.0],
            [0.0, 8.0],
            [4.0, 0.0],
            [8.0, 0.0],
            [4.0, 8.0],
        ];
        let units = [0, 0, 0, 0, 0, 0, CONTEXT, CONTEXT, CONTEXT];
        let indices = [0, 1, 2, 3, 4, 5, 6, 7, 8];
        let colors = [[200, 0, 0, 255], [0, 0, 200, 255]];
        let pixels = rasterize(
            &positions,
            &units,
            &indices,
            &colors,
            [0.0, 0.0, 8.0, 8.0],
            [8, 8],
        );
        assert_eq!(pixels.len(), 64);
        assert_eq!(pixels[3 * 8 + 1], Color32::from_rgb(200, 0, 0));
        assert_eq!(pixels[8 + 4], Color32::from_rgb(0, 0, 200));
        // Nede til høyre er det ingenting.
        assert_eq!(pixels[7 * 8 + 7], Color32::TRANSPARENT);
    }
}
