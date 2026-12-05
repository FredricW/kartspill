//! Spillskjermen: kartet, spørsmålet og svarene.

use std::sync::Arc;

use egui::{Align2, Color32, FontId, Key, Rect, Sense, Stroke, pos2, vec2};
use kart_core::camera::Camera;
use kart_core::game::{Action, Effect, Mode, Phase, Session, SessionConfig};
use kart_core::map::LoadedMap;
use kart_core::pack::{Pack, Side};
use kart_render::{LineStyle, MapRenderer};

use crate::text::Lang;
use crate::theme;

/// Enheter som er mindre enn dette på skjermen får en ring å trykke på.
const TINY_PX: f32 = 16.0;
const RING_RADIUS: f32 = 11.0;
const RING_HIT: f32 = 24.0;
/// Hvor lenge et riktig svar står før neste spørsmål kommer.
const ADVANCE_SECONDS: f64 = 0.9;
const FLASH_SECONDS: f64 = 0.7;

#[derive(Clone, Copy, PartialEq, Eq)]
enum FeatureState {
    Open,
    Solved { misses: u8 },
    Missed,
}

/// Det resultatskjermen trenger.
pub struct Summary {
    pub pack: usize,
    pub config: SessionConfig,
    pub board_name: String,
    pub first_try: usize,
    pub total: usize,
    pub seconds: f64,
    pub missed: Vec<String>,
}

pub enum Outcome {
    Playing,
    Quit,
    Finished(Summary),
}

pub struct Game {
    pack_index: usize,
    pack: Arc<Pack>,
    map: Arc<LoadedMap>,
    /// Forekomsten på brettets nivå som hver minste enhet hører til.
    group_of_unit: Arc<Vec<u32>>,
    in_board: Vec<bool>,
    feature_bounds: Vec<[f32; 4]>,
    board_bounds: [f32; 4],
    session: Session,
    states: Vec<FeatureState>,
    camera: Option<Camera>,
    camera_target: Option<Camera>,
    flash: Option<(u32, f64)>,
    toast: Option<(String, Color32)>,
    advance_at: Option<f64>,
    text: String,
    typing: bool,
    started: Option<f64>,
    needs_upload: bool,
    colors_dirty: bool,
    pending_focus: Option<u32>,
}

impl Game {
    pub fn new(
        pack_index: usize,
        pack: Arc<Pack>,
        config: SessionConfig,
        typing: bool,
    ) -> Option<Self> {
        let board = pack.boards.get(config.board)?;
        let level = board.level;
        let map = Arc::new(LoadedMap::from_pack(&pack, board.map as usize)?);
        let feature_count = pack.levels.get(level as usize)?.features.len();
        let group_of_unit: Vec<u32> = (0..map.unit_count)
            .map(|unit| pack.feature_of(level, unit).unwrap_or(u32::MAX))
            .collect();

        let mut feature_bounds = vec![[f32::MAX, f32::MAX, f32::MIN, f32::MIN]; feature_count];
        for (unit, &feature) in group_of_unit.iter().enumerate() {
            if let Some(bounds) = feature_bounds.get_mut(feature as usize) {
                let unit_bounds = map.unit_bounds[unit];
                *bounds = [
                    bounds[0].min(unit_bounds[0]),
                    bounds[1].min(unit_bounds[1]),
                    bounds[2].max(unit_bounds[2]),
                    bounds[3].max(unit_bounds[3]),
                ];
            }
        }
        let mut in_board = vec![false; feature_count];
        let mut board_bounds = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for &feature in &board.features {
            in_board[feature as usize] = true;
            let bounds = feature_bounds[feature as usize];
            board_bounds = [
                board_bounds[0].min(bounds[0]),
                board_bounds[1].min(bounds[1]),
                board_bounds[2].max(bounds[2]),
                board_bounds[3].max(bounds[3]),
            ];
        }

        let session = Session::new(&pack, config)?;
        let pending_focus = match session.config.mode {
            Mode::Name => session.question().map(|question| question.feature),
            Mode::Find => None,
        };
        Some(Self {
            pack_index,
            map,
            group_of_unit: Arc::new(group_of_unit),
            in_board,
            feature_bounds,
            board_bounds,
            states: vec![FeatureState::Open; feature_count],
            session,
            pack,
            camera: None,
            camera_target: None,
            flash: None,
            toast: None,
            advance_at: None,
            text: String::new(),
            typing,
            started: None,
            needs_upload: true,
            colors_dirty: true,
            pending_focus,
        })
    }

    fn name(&self, lang: Lang, feature: u32) -> &str {
        lang.name(&self.pack.levels[self.session.level as usize].features[feature as usize].names)
    }

    fn anchor(&self, feature: u32) -> [f32; 2] {
        let board = &self.pack.boards[self.session.config.board];
        self.pack.maps[board.map as usize].anchors[self.session.level as usize][feature as usize]
    }

    fn board_camera(&self, viewport: [f32; 2]) -> Camera {
        // Kartet legges mellom spørsmålet øverst og svarene nederst.
        const TOP: f32 = 86.0;
        const BOTTOM: f32 = 150.0;
        let [min_x, min_y, max_x, max_y] = self.board_bounds;
        let free = [
            viewport[0],
            (viewport[1] - TOP - BOTTOM).max(viewport[1] * 0.4),
        ];
        let mut camera = Camera::fit([min_x, min_y], [max_x, max_y], free);
        camera.viewport = viewport;
        camera.center[1] += (BOTTOM - TOP) / 2.0 / camera.scale;
        camera
    }

    fn feature_px(&self, camera: &Camera, feature: u32) -> f32 {
        let bounds = self.feature_bounds[feature as usize];
        (bounds[2] - bounds[0]).max(bounds[3] - bounds[1]) * camera.scale
    }

    /// Forekomsten et trykk treffer: først en ring, så flaten under fingeren.
    fn pick(&self, camera: &Camera, screen: [f32; 2]) -> Option<u32> {
        let board = &self.pack.boards[self.session.config.board];
        let ring = board
            .features
            .iter()
            .filter(|&&feature| self.feature_px(camera, feature) < TINY_PX)
            .map(|&feature| {
                let at = camera.map_to_screen(self.anchor(feature));
                (feature, (at[0] - screen[0]).hypot(at[1] - screen[1]))
            })
            .filter(|(_, distance)| *distance <= RING_HIT)
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((feature, _)) = ring {
            return Some(feature);
        }
        let unit = self.map.unit_at(camera.screen_to_map(screen))?;
        self.group_of_unit
            .get(unit as usize)
            .copied()
            .filter(|&feature| feature != u32::MAX)
    }

    fn act(&mut self, action: Action, lang: Lang, now: f64) -> bool {
        let effects = self.session.handle(&self.pack, action);
        let mut finished = false;
        for effect in effects {
            self.colors_dirty = true;
            match effect {
                Effect::Correct { feature, almost } => {
                    self.states[feature as usize] = FeatureState::Solved {
                        misses: self.session.misses,
                    };
                    let text = if almost {
                        format!(
                            "{} {}",
                            lang.pick("Nesten! Det skrives", "Almost! It is spelled"),
                            self.name(lang, feature)
                        )
                    } else {
                        format!(
                            "{} {}",
                            lang.pick("Riktig!", "Correct!"),
                            self.name(lang, feature)
                        )
                    };
                    self.toast = Some((text, theme::GOOD));
                    self.advance_at = Some(now + ADVANCE_SECONDS);
                }
                Effect::Wrong { picked } => {
                    if let Some(picked) = picked {
                        self.flash = Some((picked, now + FLASH_SECONDS));
                    }
                    let text = match (self.session.config.mode, picked) {
                        (Mode::Find, Some(picked)) => {
                            format!(
                                "{} {}",
                                lang.pick("Det var", "That was"),
                                self.name(lang, picked)
                            )
                        }
                        (Mode::Find, None) => lang
                            .pick("Der er det ingenting", "Nothing there")
                            .to_string(),
                        (Mode::Name, _) => lang.pick("Feil", "Wrong").to_string(),
                    };
                    self.toast = Some((text, theme::BAD));
                }
                Effect::Reveal { feature } => {
                    self.states[feature as usize] = FeatureState::Missed;
                    let text = format!(
                        "{} {}",
                        lang.pick("Riktig svar:", "The answer:"),
                        self.name(lang, feature)
                    );
                    self.toast = Some((text, theme::BAD));
                }
                Effect::Focus { feature } => self.pending_focus = Some(feature),
                Effect::SaveProgress => {}
                Effect::Finished => finished = true,
            }
        }
        finished
    }

    fn next(&mut self, lang: Lang, now: f64) -> bool {
        self.advance_at = None;
        self.toast = None;
        self.text.clear();
        self.act(Action::Next, lang, now)
    }

    fn colors(&self, now: f64) -> Vec<[u8; 4]> {
        let asked = match (self.session.config.mode, self.session.phase) {
            (Mode::Name, Phase::Asking) => self.session.question().map(|question| question.feature),
            _ => None,
        };
        let flashing = self
            .flash
            .filter(|(_, until)| now < *until)
            .map(|(feature, _)| feature);
        let mut colors: Vec<[u8; 4]> = self
            .group_of_unit
            .iter()
            .map(|&feature| {
                if feature == u32::MAX || !self.in_board[feature as usize] {
                    return theme::OUTSIDE_BOARD;
                }
                if flashing == Some(feature) {
                    return theme::WRONG_FLASH;
                }
                if asked == Some(feature) {
                    return theme::HIGHLIGHT;
                }
                match self.states[feature as usize] {
                    FeatureState::Solved { misses: 0 } => theme::CORRECT,
                    FeatureState::Solved { .. } => theme::CORRECT_LATE,
                    FeatureState::Missed => theme::MISSED,
                    FeatureState::Open => theme::NEUTRAL[feature as usize % theme::NEUTRAL.len()],
                }
            })
            .collect();
        colors.push(theme::CONTEXT);
        colors
    }

    fn summary(&self, lang: Lang, now: f64) -> Summary {
        let board = &self.pack.boards[self.session.config.board];
        Summary {
            pack: self.pack_index,
            config: self.session.config.clone(),
            board_name: lang.name(&board.name).to_string(),
            first_try: self.session.first_try_correct(),
            total: self.session.outcomes.len(),
            seconds: now - self.started.unwrap_or(now),
            missed: self
                .session
                .outcomes
                .iter()
                .filter(|outcome| !outcome.solved || outcome.misses > 0)
                .map(|outcome| self.name(lang, outcome.feature).to_string())
                .collect(),
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, lang: Lang) -> Outcome {
        let ctx = ui.ctx().clone();
        let rect = ui.max_rect();
        let response = ui.allocate_rect(rect, Sense::click_and_drag());
        let viewport = [rect.width().max(1.0), rect.height().max(1.0)];
        let (now, dt) = ctx.input(|i| (i.time, i.stable_dt.min(0.1)));
        self.started.get_or_insert(now);

        let board_camera = self.board_camera(viewport);
        let mut camera = match self.camera {
            Some(mut camera) => {
                camera.viewport = viewport;
                camera
            }
            None => board_camera,
        };
        let (min_scale, max_scale) = (board_camera.scale * 0.6, board_camera.scale * 60.0);

        // Panorering og zoom. Egne bevegelser avbryter en animasjon.
        let local = |pos: egui::Pos2| [pos.x - rect.min.x, pos.y - rect.min.y];
        let middle = [viewport[0] / 2.0, viewport[1] / 2.0];
        let (touch, zoom, hover, wheel) = ctx.input(|i| {
            let wheel: Vec<_> = i
                .events
                .iter()
                .filter_map(|event| match event {
                    egui::Event::MouseWheel { unit, delta, .. } => Some((*unit, *delta)),
                    _ => None,
                })
                .collect();
            (
                i.multi_touch(),
                i.zoom_delta(),
                i.pointer.hover_pos(),
                wheel,
            )
        });
        let mut moved = false;
        if let Some(touch) = touch {
            camera.pan([touch.translation_delta.x, touch.translation_delta.y]);
            camera.zoom_about(
                local(touch.center_pos),
                touch.zoom_delta,
                min_scale,
                max_scale,
            );
            moved = true;
        } else {
            if response.dragged() {
                let delta = response.drag_delta();
                camera.pan([delta.x, delta.y]);
                moved = true;
            }
            if zoom != 1.0 {
                camera.zoom_about(
                    hover.map(local).unwrap_or(middle),
                    zoom,
                    min_scale,
                    max_scale,
                );
                moved = true;
            }
        }
        if response.hovered() {
            for (unit, delta) in wheel {
                match unit {
                    egui::MouseWheelUnit::Point => camera.pan([delta.x, delta.y]),
                    _ => camera.zoom_about(
                        hover.map(local).unwrap_or(middle),
                        (delta.y * 0.25).exp(),
                        min_scale,
                        max_scale,
                    ),
                }
                moved = true;
            }
        }
        if moved {
            self.camera_target = None;
        }

        // Et nytt spørsmål i «Hva heter dette?» flytter kameraet til området.
        if let Some(feature) = self.pending_focus.take() {
            let bounds = self.feature_bounds[feature as usize];
            let mut target = Camera::fit([bounds[0], bounds[1]], [bounds[2], bounds[3]], viewport);
            target.scale = (target.scale * 0.3).clamp(board_camera.scale, board_camera.scale * 8.0);
            self.camera_target = Some(target);
        }
        if let Some(target) = self.camera_target {
            let t = 1.0 - (-dt * 7.0).exp();
            camera.center[0] += (target.center[0] - camera.center[0]) * t;
            camera.center[1] += (target.center[1] - camera.center[1]) * t;
            camera.scale *= (target.scale / camera.scale).powf(t);
            let close = (camera.scale / target.scale - 1.0).abs() < 0.002
                && (camera.center[0] - target.center[0]).abs() * camera.scale < 0.5
                && (camera.center[1] - target.center[1]).abs() * camera.scale < 0.5;
            if close {
                self.camera_target = None;
            } else {
                ctx.request_repaint();
            }
        }
        self.camera = Some(camera);

        // Tastatur.
        let typing_now = self.typing && self.session.config.mode == Mode::Name;
        let (escape, enter, digit) = ctx.input(|i| {
            let digit = [
                Key::Num1,
                Key::Num2,
                Key::Num3,
                Key::Num4,
                Key::Num5,
                Key::Num6,
            ]
            .iter()
            .position(|key| i.key_pressed(*key));
            (
                i.key_pressed(Key::Escape),
                i.key_pressed(Key::Enter) || i.key_pressed(Key::Space),
                digit,
            )
        });
        if escape {
            return Outcome::Quit;
        }

        let mut finished = false;
        let asking = self.session.phase == Phase::Asking;
        if asking
            && self.session.config.mode == Mode::Find
            && response.clicked()
            && let Some(pos) = response.interact_pointer_pos()
        {
            let picked = self
                .pick(&camera, local(pos))
                .filter(|&feature| self.in_board[feature as usize]);
            finished |= self.act(Action::Tap(picked), lang, now);
        }
        if asking
            && self.session.config.mode == Mode::Name
            && !typing_now
            && let Some(index) = digit
        {
            finished |= self.act(Action::Choose(index), lang, now);
        }
        if matches!(self.session.phase, Phase::Answered { .. }) {
            let due = self.advance_at.is_some_and(|at| now >= at);
            if due || (enter && !typing_now) || (enter && self.advance_at.is_none()) {
                finished |= self.next(lang, now);
            } else if let Some(at) = self.advance_at {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64((at - now).max(0.0)));
            }
        }
        if let Some((_, until)) = self.flash {
            if now >= until {
                self.flash = None;
                self.colors_dirty = true;
            } else {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(until - now));
            }
        }

        // Kartet.
        let upload = std::mem::take(&mut self.needs_upload);
        let colors = (upload || std::mem::take(&mut self.colors_dirty)).then(|| self.colors(now));
        self.colors_dirty = false;
        ui.painter().add(egui_wgpu::Callback::new_paint_callback(
            rect,
            MapCallback {
                camera,
                upload: upload.then(|| (self.map.clone(), self.group_of_unit.clone())),
                colors,
            },
        ));

        self.overlays(ui, rect, &camera, lang);
        let safe = ctx.content_rect().intersect(rect);
        if self.prompt(ui, safe, lang) {
            return Outcome::Quit;
        }
        finished |= self.answers(ui, safe, lang, now);

        if finished {
            Outcome::Finished(self.summary(lang, now))
        } else {
            Outcome::Playing
        }
    }

    /// Ringer rundt små enheter og navn på dem som er besvart.
    fn overlays(&self, ui: &egui::Ui, rect: Rect, camera: &Camera, lang: Lang) {
        let painter = ui.painter_at(rect);
        let board = &self.pack.boards[self.session.config.board];
        let last = self.session.outcomes.last().map(|outcome| outcome.feature);
        for &feature in &board.features {
            let at = camera.map_to_screen(self.anchor(feature));
            let at = pos2(rect.min.x + at[0], rect.min.y + at[1]);
            if !rect.expand(40.0).contains(at) {
                continue;
            }
            let size = self.feature_px(camera, feature);
            let state = self.states[feature as usize];
            if size < TINY_PX {
                let color = match state {
                    FeatureState::Open => theme::INK_SOFT,
                    FeatureState::Solved { .. } => theme::GOOD,
                    FeatureState::Missed => theme::BAD,
                };
                painter.circle_stroke(at, RING_RADIUS, Stroke::new(1.8, color));
            }
            let answered = state != FeatureState::Open;
            if answered && (size > 46.0 || last == Some(feature)) {
                let font = FontId::proportional(12.5);
                let name = self.name(lang, feature);
                let below = if size < TINY_PX {
                    vec2(0.0, RING_RADIUS + 9.0)
                } else {
                    vec2(0.0, 0.0)
                };
                for offset in [
                    vec2(-1.0, 0.0),
                    vec2(1.0, 0.0),
                    vec2(0.0, -1.0),
                    vec2(0.0, 1.0),
                ] {
                    painter.text(
                        at + below + offset,
                        Align2::CENTER_CENTER,
                        name,
                        font.clone(),
                        Color32::from_white_alpha(230),
                    );
                }
                painter.text(at + below, Align2::CENTER_CENTER, name, font, theme::INK);
            }
        }
    }

    /// Kortet øverst med spørsmålet. Gir `true` hvis spilleren vil tilbake.
    fn prompt(&self, ui: &egui::Ui, safe: Rect, lang: Lang) -> bool {
        let mut quit = false;
        let width = (safe.width() - 24.0).min(520.0);
        egui::Area::new(egui::Id::unique("prompt"))
            .fixed_pos(pos2(safe.center().x - width / 2.0, safe.min.y + 10.0))
            .show(ui.ctx(), |ui| {
                card().show(ui, |ui| {
                    ui.set_width(width - 28.0);
                    ui.horizontal(|ui| {
                        if ui
                            .add(egui::Button::new("‹").min_size(vec2(theme::TOUCH, theme::TOUCH)))
                            .clicked()
                        {
                            quit = true;
                        }
                        ui.vertical(|ui| {
                            let total = self.session.questions.len();
                            let number = (self.session.current + 1).min(total);
                            ui.label(
                                egui::RichText::new(format!("{number} / {total}"))
                                    .small()
                                    .color(theme::INK_SOFT),
                            );
                            match (self.session.config.mode, self.session.question()) {
                                (Mode::Find, Some(question)) => {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.spacing_mut().item_spacing.x = 5.0;
                                        ui.label(lang.pick("Hvor ligger", "Where is"));
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "{}?",
                                                self.name(lang, question.feature)
                                            ))
                                            .strong()
                                            .size(20.0),
                                        );
                                    });
                                }
                                (Mode::Name, Some(_)) => {
                                    ui.label(
                                        egui::RichText::new(
                                            lang.pick("Hva heter dette?", "What is this called?"),
                                        )
                                        .strong()
                                        .size(20.0),
                                    );
                                }
                                _ => {}
                            }
                        });
                    });
                });
            });
        quit
    }

    /// Svarene nederst. Gir `true` når runden er ferdig.
    fn answers(&mut self, ui: &egui::Ui, safe: Rect, lang: Lang, now: f64) -> bool {
        let mut finished = false;
        let width = (safe.width() - 24.0).min(520.0);
        let mut action = None;
        let mut go_next = false;
        egui::Area::new(egui::Id::unique("answers"))
            .pivot(Align2::CENTER_BOTTOM)
            .fixed_pos(pos2(safe.center().x, safe.max.y - 12.0))
            .show(ui.ctx(), |ui| {
                card().show(ui, |ui| {
                    ui.set_width(width - 28.0);
                    if let Some((text, color)) = &self.toast {
                        ui.label(egui::RichText::new(text).color(*color).strong());
                    }
                    match self.session.phase {
                        Phase::Asking => match self.session.config.mode {
                            Mode::Find => {
                                if self.toast.is_none() {
                                    ui.label(
                                        egui::RichText::new(
                                            lang.pick("Trykk på kartet", "Tap the map"),
                                        )
                                        .color(theme::INK_SOFT),
                                    );
                                }
                                if ui
                                    .button(lang.pick("Vis svaret", "Show the answer"))
                                    .clicked()
                                {
                                    action = Some(Action::Skip);
                                }
                            }
                            Mode::Name if self.typing => {
                                ui.horizontal(|ui| {
                                    let field = ui.add(
                                        egui::TextEdit::singleline(&mut self.text)
                                            .hint_text(lang.pick("Skriv navnet", "Type the name"))
                                            .desired_width(width - 150.0),
                                    );
                                    let submitted = field.lost_focus()
                                        && ui.input(|i| i.key_pressed(Key::Enter));
                                    field.request_focus();
                                    if (ui.button("OK").clicked() || submitted)
                                        && !self.text.trim().is_empty()
                                    {
                                        action = Some(Action::SubmitText(std::mem::take(
                                            &mut self.text,
                                        )));
                                    }
                                });
                                if ui
                                    .button(lang.pick("Vis svaret", "Show the answer"))
                                    .clicked()
                                {
                                    action = Some(Action::Skip);
                                }
                            }
                            Mode::Name => {
                                let options = self
                                    .session
                                    .question()
                                    .map(|q| q.options.clone())
                                    .unwrap_or_default();
                                let button_width = (width - 28.0 - 10.0) / 2.0;
                                egui::Grid::new("options")
                                    .num_columns(2)
                                    .spacing(vec2(10.0, 10.0))
                                    .show(ui, |ui| {
                                        for (index, &feature) in options.iter().enumerate() {
                                            let button =
                                                egui::Button::new(self.name(lang, feature))
                                                    .min_size(vec2(
                                                        button_width,
                                                        theme::TOUCH + 4.0,
                                                    ));
                                            if ui.add(button).clicked() {
                                                action = Some(Action::Choose(index));
                                            }
                                            if index % 2 == 1 {
                                                ui.end_row();
                                            }
                                        }
                                    });
                            }
                        },
                        Phase::Answered { .. } => {
                            if self.advance_at.is_none() {
                                let button = egui::Button::new(lang.pick("Neste", "Next"))
                                    .min_size(vec2(width - 28.0, theme::TOUCH));
                                if ui.add(button).clicked() {
                                    go_next = true;
                                }
                            }
                        }
                        Phase::Finished => {}
                    }
                });
            });
        if let Some(action) = action {
            finished |= self.act(action, lang, now);
        }
        if go_next {
            finished |= self.next(lang, now);
        }
        finished
    }
}

fn card() -> egui::Frame {
    egui::Frame::NONE
        .fill(theme::PAPER)
        .corner_radius(16)
        .inner_margin(14)
        .shadow(egui::Shadow {
            offset: [0, 3],
            blur: 14,
            spread: 0,
            color: Color32::from_black_alpha(46),
        })
}

struct MapCallback {
    camera: Camera,
    upload: Option<(Arc<LoadedMap>, Arc<Vec<u32>>)>,
    colors: Option<Vec<[u8; 4]>>,
}

impl egui_wgpu::CallbackTrait for MapCallback {
    fn prepare(
        &self,
        device: &egui_wgpu::wgpu::Device,
        queue: &egui_wgpu::wgpu::Queue,
        screen: &egui_wgpu::ScreenDescriptor,
        encoder: &mut egui_wgpu::wgpu::CommandEncoder,
        resources: &mut egui_wgpu::CallbackResources,
    ) -> Vec<egui_wgpu::wgpu::CommandBuffer> {
        let Some(renderer) = resources.get_mut::<MapRenderer>() else {
            return Vec::new();
        };
        if let Some((map, group_of_unit)) = &self.upload {
            let group = |unit: u32| group_of_unit.get(unit as usize).copied();
            renderer.set_map(device, map, |sides| match sides {
                [Side::Unit(a), Side::Unit(b)] => (group(a) != group(b)).then_some(LineStyle {
                    width: 1.0,
                    color: theme::BORDER,
                }),
                [Side::Unit(_), Side::Sea] | [Side::Sea, Side::Unit(_)] => Some(LineStyle {
                    width: 0.9,
                    color: theme::COAST,
                }),
                [Side::Unit(_), Side::Context] | [Side::Context, Side::Unit(_)] => {
                    Some(LineStyle {
                        width: 1.3,
                        color: theme::BORDER,
                    })
                }
                _ => Some(LineStyle {
                    width: 0.6,
                    color: theme::FAINT,
                }),
            });
        }
        if let Some(colors) = &self.colors {
            renderer.set_colors(queue, colors);
        }
        renderer.set_camera(queue, &self.camera, screen.pixels_per_point);
        let size = self
            .camera
            .viewport
            .map(|side| (side * screen.pixels_per_point).round() as u32);
        renderer.render_resolved(device, encoder, size, theme::SEA);
        Vec::new()
    }

    fn paint(
        &self,
        _info: egui::PaintCallbackInfo,
        pass: &mut egui_wgpu::wgpu::RenderPass<'static>,
        resources: &egui_wgpu::CallbackResources,
    ) {
        if let Some(renderer) = resources.get::<MapRenderer>() {
            renderer.paint(pass);
        }
    }
}
