//! Posisjonen på iOS, fra CoreLocation. Appen har ingen delegat. Den spør
//! `CLLocationManager` om den siste posisjonen hvert bilde, og ber om et nytt
//! bilde hvert sekund mens den følger posisjonen.

use std::time::Duration;

use eframe::egui;
use objc2::rc::Retained;
use objc2_core_location::{CLAuthorizationStatus, CLLocationManager, kCLLocationAccuracyBest};

/// Så ofte appen ser etter en ny posisjon når ingenting annet ber om et bilde.
const POLL: Duration = Duration::from_secs(1);
/// En posisjon som er eldre enn dette, i sekunder, når appen ser den, brukes
/// ikke. iOS husker den siste posisjonen fra før appen ble åpnet, og på en
/// reise kan den være mange stopp tilbake.
const TOO_OLD: f64 = 15.0;

pub struct Gps {
    /// Lages første gang appen vil ha posisjonen, så iOS ikke spør før det.
    manager: Option<Retained<CLLocationManager>>,
    updating: bool,
    /// Den siste posisjonen som er gitt videre.
    last: Option<[f64; 3]>,
}

impl Gps {
    pub fn new() -> Self {
        Self {
            manager: None,
            updating: false,
            last: None,
        }
    }

    pub fn pump(&mut self, app: &mut kart_ui::App, ctx: &egui::Context) {
        let wanted = app.wants_position();
        if wanted && self.manager.is_none() {
            // SAFETY: Kalles på hovedtråden, der eframe kjører appen.
            let manager = unsafe { CLLocationManager::new() };
            unsafe {
                manager.setDesiredAccuracy(kCLLocationAccuracyBest);
                manager.requestWhenInUseAuthorization();
            }
            self.manager = Some(manager);
        }
        let Some(manager) = &self.manager else {
            return;
        };
        // SAFETY: Bare lesing og start og stopp på hovedtråden.
        unsafe {
            let status = manager.authorizationStatus();
            if wanted
                && (status == CLAuthorizationStatus::Denied
                    || status == CLAuthorizationStatus::Restricted)
            {
                app.position_failed();
            }
            match (wanted, self.updating) {
                (true, false) => manager.startUpdatingLocation(),
                (false, true) => manager.stopUpdatingLocation(),
                _ => {}
            }
            self.updating = wanted;
            if !wanted {
                // Neste gang trengs posisjonen på nytt, også om den er lik.
                self.last = None;
                return;
            }
            if let Some(location) = manager.location() {
                let coordinate = location.coordinate();
                let accuracy = location.horizontalAccuracy();
                let fix = [coordinate.longitude, coordinate.latitude, accuracy];
                let age = -location.timestamp().timeIntervalSinceNow();
                // En negativ nøyaktighet betyr at posisjonen ikke gjelder.
                if accuracy >= 0.0 && age <= TOO_OLD && self.last != Some(fix) {
                    self.last = Some(fix);
                    app.set_position(fix[0], fix[1], accuracy as f32);
                }
            }
        }
        ctx.request_repaint_after(POLL);
    }
}

/// Holder skjermen våken mens appen vil det, ved å slå av tidtakeren som
/// låser den. Den gjelder bare mens appen er framme, så den trenger ikke
/// slås på igjen når appen skjules.
pub struct Awake {
    disabled: bool,
}

impl Awake {
    pub fn new() -> Self {
        Self { disabled: false }
    }

    pub fn pump(&mut self, wanted: bool) {
        if wanted == self.disabled {
            return;
        }
        // eframe kjører appen på hovedtråden.
        let Some(mtm) = objc2::MainThreadMarker::new() else {
            return;
        };
        objc2_ui_kit::UIApplication::sharedApplication(mtm).setIdleTimerDisabled(wanted);
        self.disabled = wanted;
    }
}
