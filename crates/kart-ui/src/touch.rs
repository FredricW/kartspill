//! Panorering med én finger, regnet fra berøringene selv.
//!
//! Pekeren til egui kan ikke brukes til dette. På web sender nettleseren
//! `pointerdown` for finger nummer to før `touchstart`, og eframe flytter da
//! pekeren til den nye fingeren og kjører et bilde før egui vet at det er to
//! fingre. Dra-avstanden i det bildet er avstanden mellom fingrene, og kartet
//! hopper like langt.

use egui::{Event, Pos2, TouchId, TouchPhase, Vec2};

/// Fingrene som ligger på skjermen nå.
#[derive(Default)]
pub struct Touches {
    active: Vec<(TouchId, Pos2)>,
}

impl Touches {
    /// Leser hendelsene i et bilde og gir hvor langt en enslig finger flyttet
    /// seg. Bevegelse mens flere fingre ligger nede teller ikke med, for den
    /// hører til knipebevegelsen.
    ///
    /// `any_down` er eguis eget svar på om noen finger ligger nede. Uten det
    /// ville en finger som ble løftet mens en annen skjerm ble vist, bli
    /// liggende her for alltid.
    pub fn update(&mut self, events: &[Event], any_down: bool) -> Vec2 {
        if !any_down {
            self.active.clear();
        }
        let mut delta = Vec2::ZERO;
        for event in events {
            let Event::Touch { id, phase, pos, .. } = *event else {
                continue;
            };
            let index = self.active.iter().position(|(active, _)| *active == id);
            match (phase, index) {
                (TouchPhase::Start, None) => self.active.push((id, pos)),
                (TouchPhase::Start | TouchPhase::Move, Some(index)) => {
                    if self.active.len() == 1 {
                        delta += pos - self.active[index].1;
                    }
                    self.active[index].1 = pos;
                }
                (TouchPhase::End | TouchPhase::Cancel, Some(index)) => {
                    self.active.remove(index);
                }
                (TouchPhase::Move | TouchPhase::End | TouchPhase::Cancel, None) => {}
            }
        }
        delta
    }

    /// Om noen finger ligger på skjermen.
    pub fn any(&self) -> bool {
        !self.active.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{TouchDeviceId, pos2, vec2};

    fn touch(id: u64, phase: TouchPhase, x: f32, y: f32) -> Event {
        Event::Touch {
            device_id: TouchDeviceId(0),
            id: TouchId(id),
            phase,
            pos: pos2(x, y),
            force: None,
        }
    }

    #[test]
    fn one_finger_pans() {
        let mut touches = Touches::default();
        assert_eq!(
            touches.update(&[touch(1, TouchPhase::Start, 10.0, 10.0)], true),
            Vec2::ZERO
        );
        assert_eq!(
            touches.update(
                &[
                    touch(1, TouchPhase::Move, 15.0, 10.0),
                    touch(1, TouchPhase::Move, 15.0, 30.0),
                ],
                true
            ),
            vec2(5.0, 20.0)
        );
    }

    #[test]
    fn second_finger_does_not_move_the_map() {
        let mut touches = Touches::default();
        touches.update(&[touch(1, TouchPhase::Start, 10.0, 10.0)], true);
        assert_eq!(
            touches.update(
                &[
                    touch(2, TouchPhase::Start, 300.0, 400.0),
                    touch(2, TouchPhase::Move, 310.0, 400.0),
                    touch(1, TouchPhase::Move, 5.0, 10.0),
                ],
                true
            ),
            Vec2::ZERO
        );
    }

    #[test]
    fn remaining_finger_continues_from_where_it_is() {
        let mut touches = Touches::default();
        touches.update(
            &[
                touch(1, TouchPhase::Start, 10.0, 10.0),
                touch(2, TouchPhase::Start, 300.0, 400.0),
            ],
            true,
        );
        assert_eq!(
            touches.update(
                &[
                    touch(1, TouchPhase::End, 10.0, 10.0),
                    touch(2, TouchPhase::Move, 302.0, 401.0),
                ],
                true
            ),
            vec2(2.0, 1.0)
        );
        touches.update(&[touch(2, TouchPhase::End, 302.0, 401.0)], true);
        assert!(!touches.any());
        touches.update(&[touch(3, TouchPhase::Start, 1.0, 1.0)], true);
        touches.update(&[], false);
        assert!(!touches.any());
    }
}
