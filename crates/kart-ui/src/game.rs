//! Spillskjermen: kartet, spørsmålet og svarene.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use egui::{Align2, FontId, Key, Rect, Sense, Stroke, Vec2, pos2, vec2};
use kart_core::camera::{Camera, Lean};
use kart_core::emblem::Kind;
use kart_core::fade::Fade;
use kart_core::game::{Action, Clue, Effect, FULL_POINTS, Mode, Phase, Session, SessionConfig};
use kart_core::geo::segment_distance;
use kart_core::graticule::{self, Axis, Circle};
use kart_core::heights::{Heights, Near, Raised};
use kart_core::journey::{ARRIVED, Journey, OFF_ROUTE};
use kart_core::map::{LoadedLines, LoadedMap};
use kart_core::outline::{self, Ring};
use kart_core::pack::{Pack, Precision, Section, Side, Story};
use kart_core::practice::{self, Drill};
use kart_core::route::Route;
use kart_core::sea::Sea;
use kart_core::terrain::LoadedTerrain;
use kart_render::{FLOODS, Flood, Gathering, Glint, MapRenderer, OutlineStyle, SeaStyle, Shading};

use crate::emblem::{self, Gallery, Picture, Slot};
use crate::flood::Recolor;
use crate::glide::Glide;
use crate::marks::{Emphasis, Marks, Pace, Verdict};
use crate::minimap::{self, Minimap};
use crate::motion::{self, ease_out, smooth};
use crate::text::Lang;
use crate::theme::{self, Palette};
use crate::touch::Touches;
use crate::unfinished::Unfinished;
use crate::{Layers, View};

/// Enheter som er mindre enn dette på skjermen får en ring å trykke på.
const TINY_PX: f32 = 16.0;
/// Så nær hverandre, målt mot den lengste siden av kartet, regnes to øyer
/// som naboer når fargene fordeles.
const ISLAND_REACH: f32 = 0.04;
const RING_RADIUS: f32 = 11.0;
const RING_HIT: f32 = 24.0;
const DOT_RADIUS: f32 = 4.5;
/// En uthevet prikk er så mange ganger større, og har en ring rundt seg. Når
/// kartet er zoomet ut, dekker en punktstørrelse mye av det, så da er prikken
/// som de andre og ringen liten. Tallene er ute og inne.
const DOT_GROWN: [f32; 2] = [1.0, 1.7];
const DOT_RING_RADIUS: [f32; 2] = [9.0, 15.0];
/// Hvor langt kartet er zoomet, målt mot hele brettet, når det regnes som
/// helt ute og helt inne.
const DOT_ZOOM: [f32; 2] = [0.8, 3.0];
/// En severdighet langs en vei er en rute på spissen, så langt fra midten
/// til hjørnene.
const DIAMOND_RADIUS: f32 = 7.0;
/// En strek det spørres om, som en jernbanelinje: bredden, kanten i
/// kortfargen på hver side, og hvor nær et trykk må være for å treffe.
const LINE_WIDTH: f32 = 2.2;
const LINE_CASING: f32 = 1.2;
const LINE_HIT: f32 = 18.0;
/// Strekene som vandrer langs en uthevet strek: lengden av en strek og av
/// mellomrommet etter den. Rundt den ligger et svakt lys, så mye bredere enn
/// streken og så sterkt.
const LINE_DASH: [f32; 2] = [6.0, 7.0];
const LINE_GLOW: f32 = 9.0;
const LINE_GLOW_STRENGTH: f32 = 0.35;
/// Sekundene en nål bruker på å falle ned der spilleren trykket, og
/// sekundene streken fra nålen bruker på å nå det riktige stedet.
const PIN_DROP: f32 = 0.18;
const PIN_LINE: f32 = 0.4;
/// Hvor lenge et riktig svar står før neste spørsmål kommer.
const ADVANCE_SECONDS: f64 = 0.9;
/// Hvor mye kart som må synes på hver side av svarkortet før lengdegradene
/// flytter ned til skjermkanten bak det.
const BESIDE_ANSWERS: f32 = 120.0;
/// Sekundene mellom bildene mens strekene vandrer rundt en forekomst og
/// ingenting annet rører seg.
const SLOW_FRAME: f32 = 1.0 / 30.0;
/// Sekundene kartet bruker på å samle seg når runden begynner, og på å løse
/// seg opp igjen når den er over.
const ENTER_SECONDS: f32 = 1.1;
const LEAVE_SECONDS: f32 = 0.45;
/// Sekundene kartet bruker på å reise seg til 3D og legge seg igjen.
const RAISE_SECONDS: f32 = 0.6;
/// Så mange fliser med finere høyder pakkes ut for hvert bilde. En flis tar
/// rundt et millisekund på en Mac, og en mobil er tregere.
const UNPACKED: usize = 2;
/// Før kartet er samlet ses det litt lenger unna, og kloden det ligger på
/// krummer mer. Målestokken ganges med det første, og krumningen øker med
/// det andre.
const PULLED_BACK: f32 = 0.84;
const EXTRA_CURVE: f32 = 1.2;
/// Når runden er ferdig, går en lysning over brettet fra midten og utover.
/// Den bruker så mange sekunder, lyset rekker så langt bak fronten som andel
/// av veien til ytterkanten, det er så sterkt, og prikkene spretter så lenge
/// når det når dem.
const CHEER_SECONDS: f32 = 1.3;
const CHEER_WIDTH: f32 = 0.55;
const CHEER_LIGHT: f32 = 0.8;
const CHEER_POP: f32 = 0.45;
/// Så langt bak fronten er lyset sterkest, som andel av bredden. Samme tall
/// som `GLINT_PEAK` i skyggeren.
const CHEER_PEAK: f32 = 0.18;
/// Fronten bremser litt mot slutten. 1 er jevn fart, 2 stanser helt.
const CHEER_SLOWING: f32 = 1.5;
/// Lyset dør ut over så stor del av tiden, til slutt.
const CHEER_FADING: f32 = 0.3;
/// Så langt utenfor plassen sin står kortene før de glir inn.
const CARD_SLIDE: f32 = 70.0;
/// Hvor langt kartet må være samlet før kameraet går til det spørsmålet
/// gjelder. Spilleren skal se kartet bli til først.
const FOCUS_AT: f32 = 0.8;
/// På en reise: sekundene en strekning tar, minst og mest. Lengre
/// strekninger tar litt lengre tid. Toget kjører så mange ganger fortere når
/// svaret er gitt, og står så lenge på stoppet før det kjører videre. Står
/// det der fordi det kom før svaret, står det lenger, så svaret kan leses.
const LEG_SECONDS: (f32, f32) = (8.0, 14.0);
const HURRY: f32 = 5.0;
const DWELL_SECONDS: f64 = 1.0;
const LATE_DWELL_SECONDS: f64 = 2.2;
/// Er stoppet en severdighet, står toget så lenge at teksten om den kan
/// leses. Det kjører videre av seg selv, for den som følger den virkelige
/// posisjonen, har ikke hendene fri.
const STORY_DWELL_SECONDS: f64 = 7.0;
const TRAIN_RADIUS: f32 = 7.0;
/// Med den virkelige posisjonen glir toget på kartet mot den så fort, per
/// sekund.
const LIVE_EASE: f32 = 2.0;

/// Nummererer det som sendes til skjermkortet. Rendereren laster opp når
/// nummeret er nytt, så en opplasting ikke går tapt om egui forkaster et bilde.
static NEXT_UPLOAD: AtomicU64 = AtomicU64::new(1);

fn next_upload() -> u64 {
    NEXT_UPLOAD.fetch_add(1, Ordering::Relaxed)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FeatureState {
    Open,
    Solved { misses: u8 },
    Missed,
}

/// Tallene fra en ferdig runde.
#[derive(Clone)]
pub struct Summary {
    pub pack: usize,
    pub config: SessionConfig,
    pub board_name: String,
    pub first_try: usize,
    pub total: usize,
    pub seconds: f64,
    /// Poengene i «Plasser», og det meste de kunne vært.
    pub points: Option<(u32, u32)>,
    /// Snittet av avstandene i meter for nålene som ble satt.
    pub mean_meters: Option<u32>,
}

impl Summary {
    /// Tallene slik de står øverst når runden er ferdig: brettet, hvor mye
    /// som var riktig, og tiden det tok.
    fn show(&self, ui: &mut egui::Ui, lang: Lang, palette: &Palette) {
        ui.label(theme::label(&self.board_name, palette.ink_soft));
        let headline = match self.points {
            Some((points, most)) => format!(
                "{points} {} {most} {}",
                lang.pick("av", "of"),
                lang.pick("poeng", "points")
            ),
            None => format!(
                "{} {} {} {}",
                self.first_try,
                lang.pick("av", "of"),
                self.total,
                lang.pick("på første forsøk", "on the first try")
            ),
        };
        ui.label(egui::RichText::new(headline).strong().size(16.0));
        let seconds = self.seconds.round() as u64;
        let mut stats = vec![format!(
            "{} {}:{:02}",
            lang.pick("Tid", "Time"),
            seconds / 60,
            seconds % 60
        )];
        // I «Plasser» er avstanden tallet som sier mest.
        if self.total > 0 && self.points.is_none() {
            let each = self.seconds / self.total as f64;
            stats.push(format!(
                "{} s {}",
                decimal(each, lang),
                lang.pick("per spørsmål", "per question")
            ));
        }
        if let Some(meters) = self.mean_meters.filter(|_| self.points.is_some()) {
            stats.push(format!(
                "{} {} {}",
                lang.pick("i snitt", "on average"),
                distance(meters, lang),
                lang.pick("unna", "away")
            ));
        }
        ui.label(
            egui::RichText::new(stats.join(" · "))
                .small()
                .color(palette.ink_soft),
        );
    }

    /// Det som huskes som beste resultat: poengene i «Plasser», og ellers
    /// riktige på første forsøk. Det andre tallet er det meste som kunne
    /// vært oppnådd.
    pub fn score(&self) -> (usize, usize) {
        match self.points {
            Some((points, most)) => (points as usize, most as usize),
            None => (self.first_try, self.total),
        }
    }
}

pub enum Outcome {
    Playing,
    /// Spilleren vil tilbake dit runden ble valgt.
    Quit,
    /// Spilleren vil spille brettet en gang til. Se [`Game::round`].
    Again,
    /// Spilleren vil øve på det som ble feil.
    Retry(Drill),
    /// Spilleren vil ta neste øvingsrunde.
    More,
    /// Spilleren vil til forsiden.
    Home,
}

/// Det som skal huskes når spilleren har svart. Se [`Game::take_progress`].
pub enum Progress {
    /// Runden kan fortsette herfra.
    Unfinished {
        round: Box<Unfinished>,
        /// Spilleren har svart på et spørsmål, og ikke bare bommet eller latt
        /// toget kjøre forbi.
        answered: bool,
    },
    /// Runden er en øving. Den tas ikke opp igjen, for det som er igjen, står
    /// på øvingssiden.
    Drill,
    /// Det siste spørsmålet er besvart.
    Complete {
        summary: Summary,
        /// Runden fulgte den virkelige posisjonen.
        live: bool,
        /// Se [`Game::least_power`].
        least_power: u32,
    },
}

pub struct Game {
    /// Den minste effekten i kilowatt når brettet er snevret inn til de store
    /// kraftverkene, og ellers 0.
    pub least_power: u32,
    pack_index: usize,
    pack: Arc<Pack>,
    map: Arc<LoadedMap>,
    /// Terrenglagene til kartet, hvis det har noen.
    terrain: Option<Arc<LoadedTerrain>>,
    /// Høydene under kartet, hvis det har noen. Uten dem finnes bare 2D.
    heights: Option<Arc<Heights>>,
    /// Havet rundt, som tegnes i 3D.
    sea: Option<Arc<Sea>>,
    /// De finere høydene rundt det spilleren ser.
    near: Near,
    /// Hvor langt kartet er kommet fra 2D til 3D: 0 er flatt, 1 er hevet.
    /// `None` til første bilde er tegnet, for en runde begynner der spilleren
    /// har valgt.
    raised: Option<f32>,
    /// Lagene som var slått på sist fargene deres ble regnet ut, og hvor
    /// langt kartet var kommet mot 3D da.
    layers: Layers,
    veiled: f32,
    /// Flaten hver minste enhet hører til: forekomsten på brettets nivå,
    /// eller på bakgrunnsnivået når brettet spør om steder.
    group_of_unit: Arc<Vec<u32>>,
    /// Tonen til hver flate. Naboer har ulik tone.
    tints: Vec<u8>,
    /// Ruten brettet er laget for, tegnet oppå kartet.
    route: Option<Arc<Route>>,
    /// Reisen i «Reise», og hvor toget er på den.
    travel: Option<Travel>,
    /// Om brettet spør om steder og ikke flater.
    points: bool,
    /// Strekene brettet spør om, når det spør om streker som jernbanelinjer.
    lines: Option<Arc<LoadedLines>>,
    /// Om brettet spør om hendelser, som har et spørsmål og en tittel og ikke
    /// et navn. Severdighetene har navn.
    stories: bool,
    /// Flatene som hører til brettet og derfor får farge.
    area_in_board: Arc<Vec<bool>>,
    /// Midten av brikken hver minste enhet hører til når kartet samles:
    /// flaten den ligger i. Enheter utenfor brettet er ikke brikker.
    pieces: Arc<Vec<Option<[f32; 2]>>>,
    /// Der kartet samles fra, og avstanden derfra til ytterkanten av brettet.
    gather: ([f32; 2], f32),
    /// Hvor mye av skjermen som er kommet fram: 0 er tom, 1 er et ferdig
    /// kart med kortene på plass.
    presence: f32,
    /// Første bilde er tegnet. Det laster kartet opp, så klokken venter på det.
    warm: bool,
    /// Skjermen er på vei ut. Dette er det som kommer etter.
    leaving: Option<Outcome>,
    /// Runden er ferdig, og kartet står igjen med svarene på. Dette er
    /// tallene fra den.
    done: Option<Summary>,
    /// Det er mer å øve på i dag, etter denne runden.
    more: bool,
    /// Svarene som er notert i fremdriften.
    recorded: usize,
    /// Sekundene siden runden ble ferdig, mens brettet feirer det.
    cheer: Option<f32>,
    /// Forekomsten spilleren ser nærmere på etter runden.
    inspected: Option<u32>,
    /// Der nålene ble satt i «Plasser», per forekomst.
    placed: Vec<(u32, [f32; 2])>,
    /// Hvor sterkt kartet tegnes rundt brettet.
    fade: Arc<Fade>,
    /// Paletten kartet sist ble lastet opp med.
    uploaded_with: Option<&'static Palette>,
    in_board: Vec<bool>,
    feature_bounds: Vec<[f32; 4]>,
    /// Hvor stor hver forekomst er på kartet, i kartenheter.
    feature_size: Vec<f32>,
    board_bounds: [f32; 4],
    session: Session,
    states: Vec<FeatureState>,
    camera: Option<Camera>,
    camera_target: Option<Camera>,
    touches: Touches,
    touch_panning: bool,
    /// Farten kartet har når det slippes, og glidningen etterpå.
    glide: Glide,
    /// Trykket som pågår, stoppet et kart som gled. Det er ikke et svar.
    caught: bool,
    /// Det som beveger seg på kartet etter et trykk eller et svar.
    marks: Marks,
    /// Forekomsten spilleren sist trykket på, og kartpunktet trykket traff.
    /// Fargen flaten får, brer seg derfra.
    tapped: Option<(u32, [f32; 2])>,
    /// Der nålen står i «Plasser», og sekundene siden den ble satt der.
    /// Den kan flyttes til spilleren sier seg ferdig.
    pin: Option<([f32; 2], f32)>,
    /// Kameraet skal vise både nålen og stedet den skulle stått.
    pending_pair: Option<[[f32; 2]; 2]>,
    /// Utsnittet spilleren hadde da nålen ble satt. Det neste spørsmålet
    /// begynner der, så den som har gått nærmere for å treffe slipper å
    /// gjøre det på nytt.
    before_pair: Option<Camera>,
    /// Flagget eller våpenet til hver forekomst på brettets nivå.
    emblems: Vec<Option<Slot>>,
    /// Hva slags emblemer nivået har.
    emblem_kind: Option<Kind>,
    /// Meldingen nederst, og om den er god nytt.
    toast: Option<(String, bool)>,
    /// Forekomsten meldingen handler om. Emblemet dens står ved meldingen.
    toast_feature: Option<u32>,
    /// Navnet på forekomsten i meldingen, og fakta om den.
    trivia: Option<(String, String)>,
    /// Hendelsen det fortelles om under svaret.
    told: Option<u32>,
    /// Faktaene om forrige forekomst. De blir stående mens neste spørsmål
    /// stilles, så de kan leses uten at runden stopper opp.
    previous: Option<String>,
    advance_at: Option<f64>,
    text: String,
    typing: bool,
    started: Option<f64>,
    /// Sekundene som var spilt da runden ble tatt opp igjen.
    played: f64,
    /// Spilleren har svart siden sist framdriften ble hentet.
    progressed: bool,
    /// Spilleren har selv gitt et svar i denne runden.
    answered: bool,
    needs_upload: bool,
    /// Feltet mellom kortet øverst og kortet nederst i forrige bilde, eller
    /// ned til skjermkanten når svarkortet ikke fyller bredden. Gradtallene i
    /// gradnettet holder seg innenfor det.
    clear: Option<Rect>,
    /// Der knappen for 2D og 3D sto i forrige bilde. Gradtallene holder seg
    /// unna den.
    view_button: Option<Rect>,
    colors_dirty: bool,
    map_upload: u64,
    /// Fargene på kartet, og endringene som brer seg over det.
    recolor: Recolor,
    colors_upload: u64,
    /// Forekomsten omrisset er lagt rundt, og ringene i det.
    outlined: Option<u32>,
    outline: Arc<Vec<Ring>>,
    outline_upload: u64,
    terrain_colors: Arc<Vec<[u8; 4]>>,
    terrain_colors_upload: u64,
    terrain_upload: u64,
    pending_focus: Option<u32>,
    /// Kameraet skal tilbake til hele brettet.
    pending_overview: bool,
    /// Forekomsten kameraet sist ble flyttet til, og som «Sentrer» går
    /// tilbake til.
    focus: Option<u32>,
    minimap: Minimap,
}

/// Det kartet i en runde tegnes med i tillegg til flatene.
#[derive(Default)]
pub(crate) struct Ground {
    pub terrain: Option<Arc<LoadedTerrain>>,
    pub heights: Option<Arc<Heights>>,
    pub sea: Option<Arc<Sea>>,
}

/// Det en runde går langs: ruten brettet er laget for, og reisen herfra når
/// runden følger den virkelige posisjonen.
#[derive(Default)]
pub(crate) struct Along {
    pub route: Option<Arc<Route>>,
    pub live: Option<Journey>,
}

/// Toget eller bilen i «Reise». Strekningen det er på, er strekningen til
/// spørsmålet som stilles: fra stoppet før til stoppet det spørres om.
struct Travel {
    journey: Journey,
    /// Sekundene toget har kjørt på strekningen.
    clock: f32,
    /// Toget er framme ved stoppet det spørres om.
    arrived: bool,
    /// Kameraet følger toget til spilleren flytter kartet selv.
    follow: bool,
    /// Satt når toget følger den virkelige posisjonen og ikke en klokke.
    live: Option<Live>,
}

/// Der spilleren er på reisen, etter posisjonen fra enheten.
struct Live {
    /// Hvor langt langs reisen posisjonen er. Den går bare framover, så en
    /// posisjon som hopper litt tilbake ikke flytter toget.
    target: Option<f32>,
    /// Der toget på kartet er. Det glir mot `target`.
    shown: f32,
    /// Hvor langt fra streken den siste posisjonen var, i meter.
    away: f32,
}

impl Travel {
    /// Strekningen nummer `leg`, fra og til, som avstand langs reisen.
    fn leg(&self, leg: usize) -> (f32, f32) {
        let stops = &self.journey.stops;
        let last = stops.len() - 1;
        let from = stops[leg.min(last)].along;
        let to = stops[(leg + 1).min(last)].along;
        (from, to)
    }

    /// Sekundene strekningen nummer `leg` tar.
    fn seconds(&self, leg: usize) -> f32 {
        let (from, to) = self.leg(leg);
        let kilometers = (to - from) / 1000.0;
        (LEG_SECONDS.0 + kilometers.max(0.0).sqrt()).min(LEG_SECONDS.1)
    }

    /// Hvor toget er på strekningen nummer `leg`. Det setter fart fra stoppet
    /// og bremser inn mot det neste.
    fn along(&self, leg: usize) -> f32 {
        let (from, to) = self.leg(leg);
        if let Some(live) = &self.live {
            return live.shown.clamp(from, to);
        }
        let t = smooth(0.0, 1.0, self.clock / self.seconds(leg));
        from + (to - from) * t
    }
}

impl Game {
    pub fn new(
        pack_index: usize,
        pack: Arc<Pack>,
        Ground {
            terrain,
            heights,
            sea,
        }: Ground,
        config: SessionConfig,
        typing: bool,
        gallery: &Gallery,
        along: Along,
    ) -> Option<Self> {
        let Along { route, live } = along;
        let mut config = config;
        let board = pack.boards.get(config.board)?;
        let level = board.level;
        let area_level = pack.area_level(level);
        // Steder og streker ligger oppå flatene til et annet nivå.
        let overlaid = area_level != level;
        let lines = match pack.levels.get(level as usize)?.lines {
            true => Some(Arc::new(LoadedLines::from_pack(
                &pack,
                board.map as usize,
                level,
            )?)),
            false => None,
        };
        let points = overlaid && lines.is_none();
        let stories = {
            let features = &pack.levels.get(level as usize)?.features;
            board.features.iter().any(|&feature| {
                let story = features[feature as usize].facts.story.as_ref();
                story.is_some_and(Story::asks)
            })
        };
        let map = Arc::new(LoadedMap::from_pack(&pack, board.map as usize)?);
        let is_live = live.is_some();
        let journey = match (config.mode, live) {
            // Reisen herfra, funnet fra posisjonen. Se [`Locator`].
            (Mode::Journey, Some(live)) => Some(live),
            (Mode::Journey, None) => {
                board_journey(&pack, config.board, route.as_deref(), &map)
                    // En bane kan reises fra hvor som helst og begge veier. En
                    // rute går fra der den er planlagt fra.
                    .map(|journey| journey.trip(config.count, config.seed, route.is_none()))
            }
            _ => None,
        };
        if config.mode == Mode::Journey && journey.is_none() {
            // Uten en strek å reise langs er det navnene som er igjen.
            config.mode = Mode::Name;
        }
        let feature_count = pack.levels.get(level as usize)?.features.len();
        let area_count = pack.levels.get(area_level as usize)?.features.len();
        let group_of_unit: Vec<u32> = (0..map.unit_count)
            .map(|unit| pack.feature_of(area_level, unit).unwrap_or(u32::MAX))
            .collect();
        let anchors = pack
            .maps
            .get(board.map as usize)?
            .anchors
            .get(level as usize)?;

        let mut feature_bounds = vec![[f32::MAX, f32::MAX, f32::MIN, f32::MIN]; feature_count];
        if let Some(lines) = &lines {
            for (feature, bounds) in feature_bounds.iter_mut().enumerate() {
                *bounds = lines.bounds(feature as u32).unwrap_or(*bounds);
            }
        } else if points {
            // Et sted har ingen utstrekning.
            for (bounds, at) in feature_bounds.iter_mut().zip(anchors) {
                *bounds = [at[0], at[1], at[0], at[1]];
            }
        } else {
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
        }
        // En øygruppe kan strekke seg langt og likevel være prikker på
        // kartet. Størrelsen er derfor det minste av utstrekningen og siden i
        // et kvadrat med dobbelt så stort areal som flaten.
        let mut areas = vec![0.0f32; feature_count];
        let triangles: &[[u32; 3]] = if overlaid {
            &[]
        } else {
            map.indices.as_chunks::<3>().0
        };
        for triangle in triangles {
            let [a, b, c] = triangle.map(|index| map.positions[index as usize]);
            let unit = map.vertex_units[triangle[0] as usize] as usize;
            if let Some(area) = group_of_unit
                .get(unit)
                .and_then(|&feature| areas.get_mut(feature as usize))
            {
                *area +=
                    ((b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1])).abs() / 2.0;
            }
        }
        let feature_size = feature_bounds
            .iter()
            .zip(&areas)
            .map(|(bounds, area)| {
                let extent = (bounds[2] - bounds[0]).max(bounds[3] - bounds[1]);
                // En strek har ingen flate, og er så stor som den er lang.
                if lines.is_some() {
                    extent
                } else {
                    extent.min(2.0 * area.sqrt())
                }
            })
            .collect();

        let mut in_board = vec![false; feature_count];
        let mut area_in_board = vec![false; area_count];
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
            // På et stedbrett får flaten stedet ligger i farge. En strek går
            // gjennom mange flater.
            let area = if points {
                map.unit_at([bounds[0], bounds[1]])
                    .and_then(|unit| group_of_unit.get(unit as usize).copied())
            } else if overlaid {
                None
            } else {
                Some(feature)
            };
            if let Some(flag) = area.and_then(|area| area_in_board.get_mut(area as usize)) {
                *flag = true;
            }
        }
        if lines.is_some() || (points && area_level > 0) {
            // Bakgrunnen er en gruppering av hele datasettet, som fylkene i
            // Norge. Da hører alle flatene til brettet. Det gjør de også
            // bak streker.
            area_in_board.fill(true);
        } else if points && board.section == Section::Route {
            // Kommunene ruten går gjennom hører til brettet, også de som ikke
            // har noe stopp.
            let units = route
                .as_deref()
                .map(|route| crate::route::units_along(route, &map))
                .unwrap_or_default();
            for unit in units {
                let area = group_of_unit.get(unit as usize).copied();
                if let Some(on) = area.and_then(|area| area_in_board.get_mut(area as usize)) {
                    *on = true;
                }
            }
        } else if points {
            // Kommuner uten et sted, eller med stedet i fjæra, hører også til
            // brettet over fylket.
            let units = &pack.levels.get(area_level as usize)?.features;
            let whole: BTreeSet<u32> = units
                .iter()
                .zip(&area_in_board)
                .filter_map(|(unit, &on)| unit.parent.filter(|_| on))
                .collect();
            for (unit, on) in units.iter().zip(&mut area_in_board) {
                *on |= unit.parent.is_some_and(|parent| whole.contains(&parent));
            }
        }
        // Brettet er reisen, ikke stoppene utenfor den. En rute mellom
        // adresser begynner og slutter gjerne et stykke fra stoppene.
        let line = match (&journey, &route) {
            (Some(journey), _) => journey.path.as_slice(),
            (None, Some(route)) if route.addressed.contains(&true) => route.points.as_slice(),
            _ => &[],
        };
        if !line.is_empty() {
            board_bounds =
                line.iter()
                    .fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |bounds, point| {
                        [
                            bounds[0].min(point[0]),
                            bounds[1].min(point[1]),
                            bounds[2].max(point[0]),
                            bounds[3].max(point[1]),
                        ]
                    });
        }
        if overlaid {
            // Luft rundt de ytterste stedene.
            let pad =
                (board_bounds[2] - board_bounds[0]).max(board_bounds[3] - board_bounds[1]) * 0.08;
            board_bounds = [
                board_bounds[0] - pad,
                board_bounds[1] - pad,
                board_bounds[2] + pad,
                board_bounds[3] + pad,
            ];
        }

        // Kartet samles av flatene på brettet. Enhetene i en flate flytter
        // seg sammen, om midten av flaten.
        let mut area_bounds = vec![[f32::MAX, f32::MAX, f32::MIN, f32::MIN]; area_count];
        for (unit, &area) in group_of_unit.iter().enumerate() {
            if let Some(bounds) = area_bounds.get_mut(area as usize) {
                let unit_bounds = map.unit_bounds[unit];
                *bounds = [
                    bounds[0].min(unit_bounds[0]),
                    bounds[1].min(unit_bounds[1]),
                    bounds[2].max(unit_bounds[2]),
                    bounds[3].max(unit_bounds[3]),
                ];
            }
        }
        let pieces: Vec<Option<[f32; 2]>> = group_of_unit
            .iter()
            .map(|&area| {
                let [min_x, min_y, max_x, max_y] = *area_bounds.get(area as usize)?;
                area_in_board[area as usize]
                    .then_some([(min_x + max_x) / 2.0, (min_y + max_y) / 2.0])
            })
            .collect();
        let gather = (
            [
                (board_bounds[0] + board_bounds[2]) / 2.0,
                (board_bounds[1] + board_bounds[3]) / 2.0,
            ],
            (board_bounds[2] - board_bounds[0]).hypot(board_bounds[3] - board_bounds[1]) / 2.0,
        );

        let mut neighbors: Vec<(u32, u32)> = map
            .arcs
            .iter()
            .filter_map(|arc| match arc.sides {
                [Side::Unit(a), Side::Unit(b)] => Some((
                    *group_of_unit.get(a as usize)?,
                    *group_of_unit.get(b as usize)?,
                )),
                _ => None,
            })
            .collect();
        if neighbors.is_empty() {
            // Et kart med bare øyer har ingen grenser mellom flatene. Da
            // får øyer som ligger nær hverandre ulik farge.
            let [min_x, min_y, max_x, max_y] = map.bounds;
            let reach = (max_x - min_x).max(max_y - min_y) * ISLAND_REACH;
            neighbors = kart_core::tint::near(&area_bounds, reach);
        }
        let tints = kart_core::tint::color_graph(area_count, neighbors, 4);

        let fade = theme::fade(&map, board.section == Section::Nature, |unit| {
            group_of_unit
                .get(unit as usize)
                .and_then(|&area| area_in_board.get(area as usize))
                .is_some_and(|&in_board| in_board)
        });

        let emblems = gallery.slots(&pack, level);
        let emblem_kind = gallery.kind(&pack, level);
        let session = match &journey {
            Some(journey) => Session::journey(&pack, config, &journey.features(), &journey.behind)?,
            None => Session::new(&pack, config)?,
        };
        let pending_focus = first_focus(&session);
        Some(Self {
            least_power: 0,
            pack_index,
            map,
            terrain,
            heights,
            sea,
            near: Near::default(),
            raised: None,
            layers: Layers::default(),
            veiled: 0.0,
            group_of_unit: Arc::new(group_of_unit),
            tints,
            route,
            travel: journey.map(|journey| Travel {
                journey,
                clock: 0.0,
                arrived: false,
                follow: true,
                live: is_live.then_some(Live {
                    target: None,
                    shown: 0.0,
                    away: 0.0,
                }),
            }),
            points,
            lines,
            stories,
            area_in_board: Arc::new(area_in_board),
            pieces: Arc::new(pieces),
            gather,
            presence: 0.0,
            warm: false,
            leaving: None,
            fade: Arc::new(fade),
            uploaded_with: None,
            in_board,
            feature_bounds,
            feature_size,
            board_bounds,
            states: vec![FeatureState::Open; feature_count],
            session,
            pack,
            camera: None,
            camera_target: None,
            touches: Touches::default(),
            touch_panning: false,
            glide: Glide::default(),
            caught: false,
            marks: Marks::default(),
            tapped: None,
            pin: None,
            pending_pair: None,
            before_pair: None,
            emblems,
            emblem_kind,
            toast: None,
            toast_feature: None,
            trivia: None,
            previous: None,
            done: None,
            more: false,
            recorded: 0,
            cheer: None,
            inspected: None,
            placed: Vec::new(),
            advance_at: None,
            text: String::new(),
            // En hendelse har en tittel, ikke et navn å skrive.
            typing: typing && !stories,
            told: None,
            started: None,
            played: 0.0,
            progressed: false,
            answered: false,
            needs_upload: true,
            clear: None,
            view_button: None,
            colors_dirty: true,
            map_upload: 0,
            recolor: Recolor::default(),
            colors_upload: 0,
            outlined: None,
            outline: Arc::default(),
            outline_upload: 0,
            terrain_colors: Arc::default(),
            terrain_colors_upload: 0,
            terrain_upload: 0,
            pending_focus,
            pending_overview: false,
            focus: None,
            minimap: Minimap::new(board_bounds),
        })
    }

    /// Setter en ny runde dit en halvferdig runde var kommet, med svarene på
    /// kartet. Runden må være laget med oppsettet til den halvferdige.
    pub fn resume(mut self, saved: &Unfinished) -> Option<Self> {
        self.session = self.session.restore(&self.pack, &saved.session)?;
        for outcome in &self.session.outcomes {
            self.states[outcome.feature as usize] = match (outcome.solved, outcome.pin) {
                (true, None) => FeatureState::Solved {
                    misses: outcome.misses,
                },
                (true, Some(_)) => FeatureState::Solved { misses: 0 },
                (false, _) => FeatureState::Missed,
            };
        }
        let features = &self.pack.levels[self.session.level as usize].features;
        self.placed = saved
            .placed
            .iter()
            .filter_map(|(code, at)| {
                let mut answered = self.session.outcomes.iter().map(|outcome| outcome.feature);
                let feature = answered.find(|&feature| features[feature as usize].code == *code)?;
                Some((feature, *at))
            })
            .collect();
        self.pending_focus = first_focus(&self.session);
        // Svarene ble notert da de ble gitt.
        self.recorded = self.session.outcomes.len();
        self.played = saved.seconds;
        self.least_power = saved.least_power;
        Some(self)
    }

    /// Det som skal huskes, hvis spilleren har svart siden sist.
    pub fn take_progress(&mut self, lang: Lang, now: f64) -> Option<Progress> {
        if !std::mem::take(&mut self.progressed) {
            return None;
        }
        if self.session.complete() {
            return Some(Progress::Complete {
                summary: self.summary(lang, now),
                live: self.is_live(),
                least_power: self.least_power,
            });
        }
        if self.session.config.drill.is_some() {
            return Some(Progress::Drill);
        }
        let board = &self.pack.boards[self.session.config.board];
        let features = &self.pack.levels[self.session.level as usize].features;
        let code = |feature: u32| features[feature as usize].code.clone();
        let live = self.travel.iter().filter(|travel| travel.live.is_some());
        let round = Box::new(Unfinished {
            dataset: self.pack.meta.dataset.clone(),
            valid_from: self.pack.meta.valid_from.clone(),
            board: board.id.clone(),
            name: board.name.clone(),
            route: None,
            saved_route: None,
            typing: self.typing,
            least_power: self.least_power,
            seconds: self.seconds(now),
            placed: self
                .placed
                .iter()
                .map(|&(feature, at)| (code(feature), at))
                .collect(),
            live: live
                .flat_map(|travel| travel.journey.features())
                .map(code)
                .collect(),
            session: self.session.save(&self.pack),
        });
        Some(Progress::Unfinished {
            round,
            answered: self.answered,
        })
    }

    /// Om dette er den lagrede runden. Hver runde har sin egen rekkefølge.
    pub fn is_saved_as(&self, saved: &Unfinished) -> bool {
        let (meta, config) = (&self.pack.meta, &self.session.config);
        saved.session.seed == config.seed
            && saved.dataset == meta.dataset
            && saved.valid_from == meta.valid_from
            && saved.board == self.pack.boards[config.board].id
    }

    /// Viser svaret, og går videre fra det forrige først.
    #[cfg(test)]
    pub fn give_up(&mut self, now: f64) {
        if self.session.phase != Phase::Asking {
            self.next(Lang::Nb, now);
        }
        self.act(Action::Skip, Lang::Nb, now);
    }

    /// Trykker der det ikke er noe.
    #[cfg(test)]
    pub fn tap_nothing(&mut self, now: f64) {
        self.act(Action::Tap(None), Lang::Nb, now);
    }

    /// Sekundene som er spilt, også før runden ble tatt opp igjen.
    pub fn seconds(&self, now: f64) -> f64 {
        self.started.map_or(self.played, |started| now - started)
    }

    /// Kartpakken og oppsettet runden spilles med, så den kan spilles igjen.
    pub fn round(&self) -> (usize, &SessionConfig) {
        (self.pack_index, &self.session.config)
    }

    /// Noterer svarene som er gitt siden sist.
    pub fn record(&mut self, progress: &mut practice::Progress, today: u32) {
        let how = (self.session.config.mode, self.session.config.clue);
        let features = &self.pack.levels[self.session.level as usize].features;
        let entity = |feature: u32| features[feature as usize].entity.as_str();
        for outcome in &self.session.outcomes[self.recorded..] {
            let right = outcome.solved && outcome.misses == 0;
            let mistaken = outcome.mistaken.map(entity);
            progress.record(entity(outcome.feature), how, right, mistaken, today);
        }
        self.recorded = self.session.outcomes.len();
    }

    /// Lar spilleren gå rett til neste øvingsrunde når denne er ferdig.
    pub fn offer_more(&mut self) {
        self.more = true;
    }

    /// Det spilleren ikke fikk til på første forsøk. En reise går i
    /// rekkefølge, og kan ikke spørre om noen stopp for seg.
    fn mistakes(&self) -> Option<Drill> {
        let missed = |outcome: &&kart_core::game::Outcome| !outcome.solved || outcome.misses > 0;
        let missed: Vec<_> = self.session.outcomes.iter().filter(missed).collect();
        if missed.is_empty() || self.session.config.mode == Mode::Journey {
            return None;
        }
        Some(Drill {
            features: missed.iter().map(|outcome| outcome.feature).collect(),
            rivals: missed
                .iter()
                .filter_map(|outcome| Some((outcome.feature, outcome.mistaken?)))
                .collect(),
        })
    }

    /// Det en ferdig runde helst går videre til. Enter gjør det samme som
    /// knappen i aksentfargen.
    fn onward(&self) -> Outcome {
        match self.mistakes() {
            Some(drill) => Outcome::Retry(drill),
            None if self.more => Outcome::More,
            None => Outcome::Again,
        }
    }

    /// Ruten som tegnes på kartet. I «Plasser» ligger stedene langs den, så
    /// der ville streken røpet svaret.
    fn route(&self) -> Option<&Route> {
        let hidden = self.session.config.mode == Mode::Pin;
        self.route.as_deref().filter(|_| !hidden)
    }

    /// Posisjonen til enheten, som lengde- og breddegrad. Den flytter toget
    /// når runden følger den virkelige posisjonen.
    pub fn set_position(&mut self, geo: [f64; 2]) {
        let board = &self.pack.boards[self.session.config.board];
        let at = self.pack.maps[board.map as usize]
            .projection
            .to_map(geo[0], geo[1]);
        let Some(travel) = &mut self.travel else {
            return;
        };
        let (away, along) = travel.journey.locate(at);
        let Some(live) = &mut travel.live else {
            return;
        };
        live.away = away;
        if away > OFF_ROUTE {
            return;
        }
        if live.target.is_none() {
            live.shown = along;
        }
        live.target = Some(live.target.map_or(along, |target| target.max(along)));
    }

    /// Runden følger den virkelige posisjonen.
    pub fn is_live(&self) -> bool {
        self.travel
            .as_ref()
            .is_some_and(|travel| travel.live.is_some())
    }

    /// Hvor langt unna reisen spilleren er, i meter, når posisjonen er for
    /// langt fra den til å flytte toget.
    fn off_route(&self) -> Option<f32> {
        let live = self.travel.as_ref()?.live.as_ref()?;
        (live.away > OFF_ROUTE).then_some(live.away)
    }

    /// Toget er på vei til stoppet det spørres om. Da venter runden på det.
    fn travelling(&self) -> bool {
        self.travel.as_ref().is_some_and(|travel| !travel.arrived)
    }

    /// Hvor toget er nå.
    fn train(&self) -> Option<[f32; 2]> {
        let travel = self.travel.as_ref()?;
        Some(travel.journey.point_at(travel.along(self.session.current)))
    }

    /// Toget har vært på stoppet. Det gjelder stoppet reisen begynte på, og
    /// stoppet spilleren var kommet til da en halvferdig reise fortsatte, som
    /// det aldri ble spurt om.
    fn been_at(&self, feature: u32) -> bool {
        self.travel.as_ref().is_some_and(|travel| {
            let stops = travel.journey.stops.iter().take(self.session.current + 1);
            stops.into_iter().any(|stop| stop.feature == feature)
        })
    }

    /// Stoppet toget sist var på, mens det spørres om det neste.
    fn departed(&self) -> Option<u32> {
        let travel = self.travel.as_ref()?;
        Some(travel.journey.stops.get(self.session.current)?.feature)
    }

    /// Et sted som ikke vises på kartet før det er besvart: i «Plasser» ville
    /// nålen bare vært et valg mellom prikker, og på en reise skal stoppet
    /// komme som en overraskelse.
    fn hidden(&self, feature: u32) -> bool {
        let hides = match self.session.config.mode {
            Mode::Pin => true,
            Mode::Journey => !self.been_at(feature),
            _ => false,
        };
        hides && self.states[feature as usize] == FeatureState::Open
    }

    /// Spilleren svarer med et navn, valgt eller skrevet.
    fn naming(&self) -> bool {
        matches!(self.session.config.mode, Mode::Name | Mode::Journey)
    }

    /// Spørsmålet på en reise: et tog stopper på stasjoner, og en vei går
    /// forbi steder og inn i kommuner.
    fn next_question(&self, lang: Lang) -> &'static str {
        let level = &self.pack.levels[self.session.level as usize];
        match (
            self.route.is_some(),
            level.backdrop.is_some(),
            level.id.as_str(),
        ) {
            (false, ..) => lang.pick("Neste stopp?", "Next stop?"),
            (true, true, _) => lang.pick("Neste sted?", "Next place?"),
            (true, false, "kommune") => lang.pick("Neste kommune?", "Next municipality?"),
            (true, false, _) => lang.pick("Hvor kommer du inn?", "Where do you enter?"),
        }
    }

    /// Utsnittet som følger toget. Målestokken viser strekningen det er på.
    fn train_camera(&self, board_camera: &Camera) -> Option<Camera> {
        let travel = self.travel.as_ref()?;
        let leg = self.session.current;
        let (from, to) = travel.leg(leg);
        let pair = [travel.journey.point_at(from), travel.journey.point_at(to)];
        let mut camera = self.pair_camera(pair, board_camera);
        camera.scale *= 0.8;
        camera.center = self.train()?;
        Some(camera)
    }

    /// Hvor langt kortene med spørsmålet og svarene er glidd inn fra kanten.
    /// De kommer mens kartet samles, og går først ut.
    fn cards(&self) -> f32 {
        if self.leaving.is_some() {
            smooth(0.5, 1.0, self.presence)
        } else {
            ease_out((self.presence - 0.3) / 0.35)
        }
    }

    fn name(&self, lang: Lang, feature: u32) -> &str {
        lang.name(&self.pack.levels[self.session.level as usize].features[feature as usize].names)
    }

    /// Fortellingen om forekomsten, når den er en hendelse eller en
    /// severdighet.
    fn story(&self, feature: u32) -> Option<&Story> {
        let features = &self.pack.levels[self.session.level as usize].features;
        features[feature as usize].facts.story.as_ref()
    }

    /// Om forekomsten er en severdighet langs en vei. Den tegnes annerledes
    /// enn byene og tettstedene den står sammen med.
    fn waypoint(&self, feature: u32) -> bool {
        self.route.is_some() && self.story(feature).is_some()
    }

    /// Spørsmålet om forekomsten, når den er en hendelse. En severdighet har
    /// en fortelling, men spørres etter med navnet.
    fn question(&self, feature: u32) -> Option<&Story> {
        self.story(feature).filter(|story| story.asks())
    }

    /// Det svaret kalles i meldingen under kartet. En hendelse det ble spurt
    /// om med et spørsmål, svares med stedet. Ellers er det navnet.
    fn answer(&self, lang: Lang, feature: u32) -> &str {
        match (self.question(feature), self.session.config.mode) {
            (Some(story), Mode::Find) => lang.text(&story.place),
            _ => self.name(lang, feature),
        }
    }

    /// Viser det spillet vet om svaret: fortellingen om en hendelse, og
    /// ellers linjen med fakta.
    fn tell(&mut self, lang: Lang, feature: u32) {
        self.previous = None;
        if self.story(feature).is_some() {
            self.told = Some(feature);
            self.trivia = None;
        } else {
            self.trivia = self.trivia(lang, feature);
        }
    }

    fn trivia(&self, lang: Lang, feature: u32) -> Option<(String, String)> {
        let board = &self.pack.boards[self.session.config.board];
        let line = crate::trivia::line(&self.pack, &self.map, board, feature, lang)?;
        Some((self.name(lang, feature).to_string(), line))
    }

    /// Om brettet spør om noe som ligger oppå flatene: steder eller streker.
    /// Da står svarene på dem, og flatene bak har fargen sin hele runden.
    fn overlaid(&self) -> bool {
        self.points || self.lines.is_some()
    }

    fn anchor(&self, feature: u32) -> [f32; 2] {
        let board = &self.pack.boards[self.session.config.board];
        self.pack.maps[board.map as usize].anchors[self.session.level as usize][feature as usize]
    }

    fn board_camera(&self, viewport: [f32; 2]) -> Camera {
        // Kartet legges mellom spørsmålet øverst og svarene nederst.
        const BOTTOM: f32 = 150.0;
        // Kortet med et flagg eller våpen er høyere enn det med et navn.
        let top = match self.session.config.clue {
            Clue::Map => 86.0,
            Clue::Emblem => 104.0,
        };
        let [min_x, min_y, max_x, max_y] = self.board_bounds;
        let free = [
            viewport[0],
            (viewport[1] - top - BOTTOM).max(viewport[1] * 0.4),
        ];
        let mut camera = Camera::fit([min_x, min_y], [max_x, max_y], free);
        camera.viewport = viewport;
        camera.center[1] += (BOTTOM - top) / 2.0 / camera.scale;
        // Brettet ligger på en klode som er litt større enn visningen, så
        // det krummer svakt mot kantene.
        let radius = theme::GLOBE * (viewport[0] / 2.0).hypot(viewport[1] / 2.0);
        camera = camera.on_globe(radius);
        camera.lean = self.lean(viewport);
        // Et kart som lener seg, er lavere på skjermen, og det som er nærmest
        // er bredere. Da legges brettet til rette etter hjørnene sine.
        const ROUNDS: usize = 8;
        let middle = [free[0] / 2.0, top + free[1] / 2.0];
        for _ in 0..ROUNDS {
            if camera.tilt() <= 0.0 {
                break;
            }
            let corners = [
                [min_x, min_y],
                [max_x, min_y],
                [min_x, max_y],
                [max_x, max_y],
            ]
            .map(|corner| camera.map_to_screen(corner));
            let ends = |axis: usize| {
                let along = corners.map(|corner| corner[axis]);
                let low = along.into_iter().fold(f32::MAX, f32::min);
                (low, along.into_iter().fold(f32::MIN, f32::max))
            };
            let ((left, right), (above, below)) = (ends(0), ends(1));
            camera.pan([
                middle[0] - (left + right) / 2.0,
                middle[1] - (above + below) / 2.0,
            ]);
            let room = (free[0] / (right - left)).min(free[1] / (below - above)) * 0.95;
            camera.scale *= room.clamp(0.7, 1.4);
            camera = camera.on_globe(radius);
        }
        camera
    }

    fn lean(&self, viewport: [f32; 2]) -> Option<Lean> {
        self.heights.as_ref()?;
        theme::lean(&self.map, viewport, self.raised.unwrap_or(0.0))
    }

    /// Kameraet over terrenget, som stedene på kartet skal ses gjennom.
    fn ground<'a>(&'a self, camera: &'a Camera) -> Raised<'a> {
        let heights = self.heights.as_deref();
        Raised::new(camera, heights.map(|heights| (heights, &self.near)))
    }

    /// Utsnittet som viser `feature` med omgivelsene rundt.
    fn focus_camera(&self, feature: u32, board_camera: &Camera) -> Camera {
        let bounds = self.feature_bounds[feature as usize];
        let viewport = board_camera.viewport;
        if self.points {
            // Et sted har ingen størrelse å zoome etter.
            return Camera {
                center: [bounds[0], bounds[1]],
                scale: board_camera.scale * 2.0,
                ..*board_camera
            };
        }
        let mut target = Camera::fit([bounds[0], bounds[1]], [bounds[2], bounds[3]], viewport);
        target.scale = (target.scale * 0.3).clamp(board_camera.scale, board_camera.scale * 8.0);
        target.curve = board_camera.curve;
        target.lean = board_camera.lean;
        target
    }

    /// Utsnittet som viser både nålen og stedet den skulle stått.
    fn pair_camera(&self, [pin, place]: [[f32; 2]; 2], board_camera: &Camera) -> Camera {
        let viewport = board_camera.viewport;
        let min = [pin[0].min(place[0]), pin[1].min(place[1])];
        let max = [pin[0].max(place[0]), pin[1].max(place[1])];
        // De to skal stå godt innenfor feltet mellom kortene.
        let free = [viewport[0] * 0.6, viewport[1] * 0.35];
        let mut target = Camera::fit(min, max, free);
        target.viewport = viewport;
        target.scale = target
            .scale
            .clamp(board_camera.scale * 0.6, board_camera.scale * 8.0);
        target.curve = board_camera.curve;
        target.lean = board_camera.lean;
        target
    }

    fn feature_px(&self, camera: &Camera, feature: u32) -> f32 {
        self.feature_size[feature as usize] * camera.scale
    }

    /// Forekomsten et trykk treffer: først en ring, så flaten under fingeren.
    /// På et brett med streker er det den nærmeste streken eller ringen.
    fn pick(&self, camera: &Camera, screen: [f32; 2]) -> Option<u32> {
        let board = &self.pack.boards[self.session.config.board];
        let ground = self.ground(camera);
        let ring = board
            .features
            .iter()
            .filter(|&&feature| self.feature_px(camera, feature) < TINY_PX)
            .map(|&feature| {
                let at = ground.map_to_screen(self.anchor(feature));
                (feature, (at[0] - screen[0]).hypot(at[1] - screen[1]))
            })
            .filter(|(_, distance)| *distance <= RING_HIT)
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some(lines) = &self.lines {
            let near = board
                .features
                .iter()
                .map(|&feature| {
                    let distance = lines.features[feature as usize]
                        .iter()
                        .flat_map(|part| part.windows(2))
                        .map(|pair| {
                            let (from, to) =
                                (ground.map_to_screen(pair[0]), ground.map_to_screen(pair[1]));
                            segment_distance(screen, from, to)
                        })
                        .fold(f32::MAX, f32::min);
                    (feature, distance)
                })
                .filter(|(_, distance)| *distance <= LINE_HIT);
            return ring
                .into_iter()
                .chain(near)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(feature, _)| feature);
        }
        if ring.is_some() || self.points {
            return ring.map(|(feature, _)| feature);
        }
        let unit = self.map.unit_at(ground.screen_to_map(screen))?;
        self.group_of_unit
            .get(unit as usize)
            .copied()
            .filter(|&feature| feature != u32::MAX)
    }

    fn act(&mut self, action: Action, lang: Lang, now: f64) -> bool {
        let before = self.session.outcomes.len();
        let effects = self.session.handle(&self.pack, action);
        self.answered |= self.session.outcomes.len() > before;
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
                            self.answer(lang, feature)
                        )
                    };
                    self.toast = Some((text, true));
                    self.toast_feature = Some(feature);
                    self.tell(lang, feature);
                    // En fortelling skal leses. Da går spilleren videre selv.
                    self.advance_at = self.told.is_none().then_some(now + ADVANCE_SECONDS);
                    self.marks.solve(feature);
                }
                Effect::Pinned { feature, pin } => {
                    self.states[feature as usize] = if pin.close() {
                        FeatureState::Solved { misses: 0 }
                    } else {
                        FeatureState::Missed
                    };
                    let text = format!(
                        "{} {} · {} {}",
                        distance(pin.meters, lang),
                        lang.pick("unna", "away"),
                        pin.points,
                        lang.pick("poeng", "points")
                    );
                    self.toast = Some((text, pin.close()));
                    self.toast_feature = Some(feature);
                    self.tell(lang, feature);
                    let place = self.anchor(feature);
                    if pin.close() {
                        self.marks.solve(feature);
                    } else {
                        self.marks.reveal(feature);
                    }
                    if pin.points == FULL_POINTS {
                        self.marks.ping(place, Verdict::Right);
                    }
                    self.pending_pair = self.pin.map(|(at, _)| [at, place]);
                    self.placed.extend(self.pin.map(|(at, _)| (feature, at)));
                }
                Effect::Wrong { picked } => {
                    self.marks.wrong(picked);
                    let text = match (self.session.config.mode, picked) {
                        (Mode::Find, Some(picked)) => {
                            format!(
                                "{} {}",
                                lang.pick("Det var", "That was"),
                                self.answer(lang, picked)
                            )
                        }
                        (Mode::Find, None) => lang
                            .pick("Der er det ingenting", "Nothing there")
                            .to_string(),
                        (Mode::Name | Mode::Pin | Mode::Journey, _) => {
                            lang.pick("Feil", "Wrong").to_string()
                        }
                    };
                    self.toast = Some((text, false));
                    self.toast_feature = picked;
                    self.trivia = None;
                }
                Effect::Reveal { feature } => {
                    self.states[feature as usize] = FeatureState::Missed;
                    let text = format!(
                        "{} {}",
                        lang.pick("Riktig svar:", "The answer:"),
                        self.answer(lang, feature)
                    );
                    self.toast = Some((text, false));
                    self.toast_feature = Some(feature);
                    self.tell(lang, feature);
                    self.marks.reveal(feature);
                    // En nål som ikke ble satt, har ingen avstand å vise.
                    self.pin = None;
                }
                Effect::Focus { feature } => self.pending_focus = Some(feature),
                Effect::SaveProgress => self.progressed = true,
                Effect::Finished => finished = true,
            }
        }
        // På en reise kommer neste spørsmål når toget er fram.
        if self.travelling() {
            self.advance_at = None;
        }
        finished
    }

    fn next(&mut self, lang: Lang, now: f64) -> bool {
        self.advance_at = None;
        self.toast = None;
        self.toast_feature = None;
        // Fokuset fra forrige svar hører ikke til det nye spørsmålet.
        self.focus = None;
        self.marks.next();
        self.tapped = None;
        self.told = None;
        self.pin = None;
        self.previous = self
            .trivia
            .take()
            .map(|(name, line)| format!("{} {name} · {line}", lang.pick("Forrige:", "Previous:")));
        self.text.clear();
        // Svaret på et flagg eller våpen viste hvor forekomsten ligger. Det
        // neste spørsmålet begynner med hele brettet igjen.
        let config = &self.session.config;
        self.pending_overview = (config.mode, config.clue) == (Mode::Name, Clue::Emblem);
        // Svaret på en nål viste nålen og stedet sammen. Kameraet går
        // tilbake dit spilleren hadde det.
        if let Some(camera) = self.before_pair.take() {
            self.camera_target = Some(camera);
        }
        let finished = self.act(Action::Next, lang, now);
        // Toget kjører videre mot neste stopp.
        if let Some(travel) = &mut self.travel
            && !finished
        {
            travel.clock = 0.0;
            travel.arrived = false;
        }
        finished
    }

    /// Fargen til hver minste enhet, og til slutt omgivelsene. Med `plain`
    /// får flatene bare tonen sin, uten spørsmål og svar.
    fn colors(&self, palette: &Palette, plain: bool) -> Vec<[u8; 4]> {
        let asked = self.asked();
        let flashing = self.marks.flashing();
        let areas = &self.pack.levels[self.pack.area_level(self.session.level) as usize].features;
        let mut colors: Vec<[u8; 4]> = self
            .group_of_unit
            .iter()
            .map(|&feature| {
                if feature == u32::MAX {
                    return palette.outside_board;
                }
                if !self.area_in_board[feature as usize] {
                    // Vann utenfor brettet er gjennomsiktig, så det ser ut
                    // som havet rundt.
                    return if areas[feature as usize].water {
                        [0; 4]
                    } else {
                        palette.outside_board
                    };
                }
                let tint =
                    palette.tints[self.tints[feature as usize] as usize % palette.tints.len()];
                if plain {
                    // I minikartet er flatene små, så tonen trekkes mot
                    // kystfargen for å skille seg fra bakgrunnen.
                    return [0, 1, 2, 3].map(|channel| {
                        ((tint[channel] as u16 * 3 + palette.coast[channel] as u16 * 2) / 5) as u8
                    });
                }
                if self.overlaid() {
                    // Svarene vises på stedene og strekene, ikke på flatene
                    // bak.
                    return tint;
                }
                if flashing == Some(feature) {
                    return palette.wrong_flash;
                }
                if asked == Some(feature) {
                    return palette.highlight;
                }
                match self.states[feature as usize] {
                    FeatureState::Solved { misses: 0 } => palette.correct,
                    FeatureState::Solved { .. } => palette.correct_late,
                    FeatureState::Missed => palette.missed,
                    FeatureState::Open => tint,
                }
            })
            .collect();
        colors.push(palette.context);
        colors
    }

    /// Lysningen etter runden, slik rendereren vil ha den.
    fn glint(&self) -> Glint {
        let Some(age) = self.cheer else {
            return Glint::NONE;
        };
        let (origin, reach) = self.gather;
        let width = reach * CHEER_WIDTH;
        let left = 1.0 - (age / CHEER_SECONDS).clamp(0.0, 1.0);
        Glint {
            origin,
            // Fronten går forbi ytterkanten, så hele lyset kommer ut.
            radius: (reach + width) * (1.0 - left.powf(CHEER_SLOWING)),
            width,
            // Lyset dør ut mot slutten, så ingenting står igjen og lyser.
            strength: CHEER_LIGHT * (left / CHEER_FADING).min(1.0),
        }
    }

    /// Hvor mye større prikken eller ringen til `feature` er mens lysningen
    /// etter runden går forbi den.
    fn cheer_swell(&self, feature: u32) -> f32 {
        let Some(age) = self.cheer else {
            return 1.0;
        };
        let (origin, reach) = self.gather;
        let [x, y] = self.anchor(feature);
        // Prikken spretter når lyset er sterkest der den står.
        let width = reach * CHEER_WIDTH;
        let away = (x - origin[0]).hypot(y - origin[1]) + width * CHEER_PEAK;
        let part = (away / (reach + width)).clamp(0.0, 1.0);
        let arrival = CHEER_SECONDS * (1.0 - (1.0 - part).powf(1.0 / CHEER_SLOWING));
        let since = age - arrival;
        if (0.0..CHEER_POP).contains(&since) {
            1.0 + 0.8 * (std::f32::consts::PI * since / CHEER_POP).sin()
        } else {
            1.0
        }
    }

    /// Forekomsten som er uthevet fordi spilleren skal navngi den. Med et
    /// flagg eller våpen som spørsmål utheves ingenting.
    fn asked(&self) -> Option<u32> {
        let config = &self.session.config;
        match (config.mode, config.clue, self.session.phase) {
            (Mode::Name, Clue::Map, Phase::Asking) => {
                self.session.question().map(|question| question.feature)
            }
            _ => None,
        }
    }

    /// Flagget eller våpenet til en forekomst, klart til å tegnes.
    fn picture(&self, ctx: &egui::Context, gallery: &mut Gallery, feature: u32) -> Option<Picture> {
        let slot = (*self.emblems.get(feature as usize)?)?;
        gallery.picture(ctx, slot)
    }

    /// Stedet fargen til flaten `area` brer seg fra når den endres, og
    /// avstanden derfra til ytterkanten av flaten. Fargen kommer fra trykket
    /// når spilleren trykket på flaten, og ellers fra midten av den.
    fn flood_source(&self, area: u32) -> Option<([f32; 2], f32)> {
        // På et brett med steder eller streker står svarene på dem, og
        // flatene bak har fargen sin hele runden.
        if self.overlaid() || !self.in_board.get(area as usize).copied()? {
            return None;
        }
        let origin = match self.tapped {
            Some((tapped, at)) if tapped == area => at,
            _ => self.anchor(area),
        };
        let [min_x, min_y, max_x, max_y] = self.feature_bounds[area as usize];
        let reach = [min_x, max_x]
            .into_iter()
            .flat_map(|x| [min_y, max_y].map(|y| (x - origin[0]).hypot(y - origin[1])))
            .fold(0.0, f32::max);
        Some((origin, reach))
    }

    /// Ringene rundt flaten til `feature`, som omrisset tegnes langs.
    fn outline_of(&self, feature: u32) -> Vec<Ring> {
        // Et sted har ingen kant. Ringen rundt prikken gjør jobben der. En
        // strek uthever seg selv, se [`Self::tracks`].
        if self.overlaid() {
            return Vec::new();
        }
        outline::rings(&self.map.arcs, |unit| {
            self.group_of_unit.get(unit as usize) == Some(&feature)
        })
    }

    fn summary(&self, lang: Lang, now: f64) -> Summary {
        let board = &self.pack.boards[self.session.config.board];
        Summary {
            pack: self.pack_index,
            config: self.session.config.clone(),
            board_name: match self.session.config.drill {
                Some(_) => format!(
                    "{}: {}",
                    lang.pick("Øving", "Practice"),
                    lang.name(&board.name)
                ),
                None => lang.name(&board.name).to_string(),
            },
            first_try: self.session.first_try_correct(),
            total: self.session.outcomes.len(),
            seconds: self.seconds(now),
            points: (self.session.config.mode == Mode::Pin).then(|| self.session.points()),
            mean_meters: {
                let pins = self
                    .session
                    .outcomes
                    .iter()
                    .filter_map(|outcome| outcome.pin);
                let (sum, count) = pins.fold((0u64, 0u64), |(sum, count), pin| {
                    (sum + u64::from(pin.meters), count + 1)
                });
                (count > 0).then(|| (sum / count) as u32)
            },
        }
    }

    /// Runden er ferdig. Kartet går tilbake til hele brettet og blir stående.
    fn finish(&mut self, lang: Lang, now: f64) {
        self.done = Some(self.summary(lang, now));
        self.previous = None;
        self.before_pair = None;
        self.pending_overview = true;
    }

    /// Spilleren ser nærmere på en forekomst etter runden, eller på ingen.
    /// Kortet nederst forteller om den, og nålen står der den ble satt.
    fn inspect(&mut self, lang: Lang, feature: Option<u32>) {
        self.inspected = feature;
        self.trivia = None;
        self.told = None;
        if let Some(feature) = feature {
            self.tell(lang, feature);
        }
        self.pin = feature.and_then(|feature| {
            let placed = self.placed.iter().rev().find(|(of, _)| *of == feature)?;
            Some((placed.1, 0.0))
        });
    }

    /// Hvordan det gikk med en forekomst i runden, og om det er godt nytt.
    /// `None` er en forekomst runden ikke spurte om.
    fn verdict(&self, lang: Lang, feature: u32) -> (String, Option<bool>) {
        let outcomes = &self.session.outcomes;
        let Some(outcome) = outcomes.iter().find(|outcome| outcome.feature == feature) else {
            let text = lang.pick("Ikke med i runden", "Not in this round");
            return (text.to_string(), None);
        };
        let text = match (outcome.pin, outcome.solved, outcome.misses) {
            (Some(pin), ..) => format!(
                "{} {} · {} {}",
                distance(pin.meters, lang),
                lang.pick("unna", "away"),
                pin.points,
                lang.pick("poeng", "points")
            ),
            (None, true, 0) => lang
                .pick("Riktig på første forsøk", "Right on the first try")
                .to_string(),
            (None, true, misses) => format!(
                "{} {misses} {}",
                lang.pick("Riktig etter", "Right after"),
                match misses {
                    1 => lang.pick("feil", "miss"),
                    _ => lang.pick("feil", "misses"),
                }
            ),
            (None, false, _) => lang.pick("Ikke riktig", "Missed").to_string(),
        };
        (text, Some(outcome.solved))
    }

    /// `layers` er terrenglagene som er slått på i innstillingene, og `shown`
    /// om kartet vises i 2D eller 3D. Spilleren kan bytte på kartet.
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        lang: Lang,
        layers: Layers,
        shown: &mut View,
        gallery: &mut Gallery,
    ) -> Outcome {
        let ctx = ui.ctx().clone();
        let palette = theme::palette(&ctx);
        // Strekfargene ligger i geometrien, så et nytt utseende krever ny opplasting.
        if self
            .uploaded_with
            .is_some_and(|used| !std::ptr::eq(used, palette))
        {
            self.needs_upload = true;
        }
        let rect = ui.max_rect();
        let response = ui.allocate_rect(rect, Sense::click_and_drag());
        let viewport = [rect.width().max(1.0), rect.height().max(1.0)];
        let (now, dt) = ctx.input(|i| (i.time, i.stable_dt.min(0.1)));

        // Skjermen kommer fram når runden begynner, og går ut når den er over.
        let leaving = self.leaving.is_some();
        let step = motion::dt(&ctx);
        if leaving {
            self.presence = (self.presence - step / LEAVE_SECONDS).max(0.0);
            if self.presence <= 0.0
                && let Some(outcome) = self.leaving.take()
            {
                return outcome;
            }
        } else if self.warm {
            self.presence = (self.presence + step / ENTER_SECONDS).min(1.0);
        }
        self.warm = true;
        if self.presence < 1.0 {
            ctx.request_repaint();
        }
        // Tiden går fra spørsmålet kan leses.
        if self.presence >= 0.5 {
            self.started.get_or_insert(now - self.played);
        }
        // Det uthevede får streker rundt seg når kartet under er samlet.
        // Etter runden er det forekomsten spilleren ser nærmere på.
        let asked = match self.done {
            Some(_) => self.inspected,
            None => self.asked(),
        };
        self.marks.ask(asked.filter(|_| self.presence >= FOCUS_AT));
        let (pace, faded) = self.marks.advance(step);
        // Flaten som var rød etter et galt svar, får tilbake fargen sin.
        self.colors_dirty |= faded;
        // Nålen faller ned der spilleren trykket.
        let mut dropping = false;
        if let Some((_, age)) = &mut self.pin {
            dropping = *age < PIN_DROP;
            *age += step;
        }
        // Lysningen etter runden går over brettet. Prikkene ytterst spretter
        // ferdig etter at den er ute.
        if let Some(age) = &mut self.cheer {
            *age += step;
            if *age >= CHEER_SECONDS + CHEER_POP {
                self.cheer = None;
            }
            ctx.request_repaint();
        }
        if self.recolor.advance(step) || pace == Pace::Fast || dropping {
            ctx.request_repaint();
        } else if pace == Pace::Slow {
            ctx.request_repaint_after(std::time::Duration::from_secs_f32(SLOW_FRAME));
        }
        // Kartet reiser seg og legger seg når spilleren bytter mellom 2D og 3D.
        let target = match (&self.heights, *shown) {
            (Some(_), View::Raised) => 1.0,
            _ => 0.0,
        };
        let raised = self.raised.unwrap_or(target);
        let raised = raised + (target - raised).clamp(-step / RAISE_SECONDS, step / RAISE_SECONDS);
        self.raised = Some(raised);
        if raised != target {
            ctx.request_repaint();
        }
        let board_camera = self.board_camera(viewport);
        let mut camera = match self.camera {
            Some(mut camera) => {
                camera.viewport = viewport;
                camera.curve = board_camera.curve;
                camera.lean = board_camera.lean;
                camera
            }
            None => board_camera,
        };
        let (min_scale, max_scale) = (board_camera.scale * 0.6, board_camera.scale * 60.0);

        // Panorering og zoom. Egne bevegelser avbryter en animasjon.
        let local = |pos: egui::Pos2| [pos.x - rect.min.x, pos.y - rect.min.y];
        let middle = [viewport[0] / 2.0, viewport[1] / 2.0];
        let (pressed, held) = ctx.input(|i| (i.pointer.any_pressed(), i.pointer.any_down()));
        let (touch, finger, zoom, hover, wheel) = ctx.input(|i| {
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
                self.touches.update(&i.events, i.any_touches()),
                i.zoom_delta(),
                i.pointer.hover_pos(),
                wheel,
            )
        });
        // En berøring som har begynt å flytte kartet, beholder det til alle
        // fingrene er løftet. eframe slipper pekeren når en av flere fingre
        // løftes, så `dragged()` sier ikke lenger noe om fingeren som er igjen.
        let was_touch_panning = self.touch_panning;
        self.touch_panning = !leaving
            && self.touches.any()
            && (self.touch_panning || response.dragged() || touch.is_some());
        // Et kart på vei ut lar seg ikke flytte.
        let touch = touch.filter(|_| !leaving);
        let zoom = if leaving { 1.0 } else { zoom };
        let wheel = if leaving { Vec::new() } else { wheel };
        // En finger som kommer ned på et kart som glir, griper det. Kartet
        // glir heller ikke når kameraet er på vei et sted eller skjermen ut.
        let held = held || self.touches.any();
        if pressed && self.glide.moving() {
            self.caught = true;
        }
        if pressed || leaving || self.camera_target.is_some() {
            self.glide.stop();
        }
        let mut moved = false;
        if let Some(touch) = touch {
            // To fingre som slipper, lar kartet ligge.
            self.glide.stop();
            camera.pan([touch.translation_delta.x, touch.translation_delta.y]);
            camera.zoom_about(
                local(touch.center_pos),
                touch.zoom_delta,
                min_scale,
                max_scale,
            );
            moved = true;
        } else {
            // Med fingre på skjermen hopper pekeren når finger nummer to
            // kommer ned, så da følger kartet fingeren og ikke pekeren.
            if self.touch_panning {
                camera.pan([finger.x, finger.y]);
                self.glide.drag(finger, now);
                moved = true;
            } else if response.dragged() && !self.touches.any() && !leaving {
                let delta = response.drag_delta();
                camera.pan([delta.x, delta.y]);
                self.glide.drag(delta, now);
                moved = true;
            } else if !held && !leaving {
                // Kartet er sluppet, og glir videre med farten det hadde.
                let delta = self.glide.coast(now, dt);
                if delta != Vec2::ZERO {
                    camera.pan([delta.x, delta.y]);
                    moved = true;
                }
                if self.glide.moving() {
                    ctx.request_repaint();
                }
            }
            if zoom != 1.0 {
                self.glide.stop();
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
            if !wheel.is_empty() {
                self.glide.stop();
            }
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
            if let Some(travel) = &mut self.travel {
                travel.follow = false;
            }
        }

        // Et nytt spørsmål i «Hva heter dette?» flytter kameraet til området.
        if self.presence >= FOCUS_AT
            && let Some(feature) = self.pending_focus.take()
        {
            self.focus = Some(feature);
            self.camera_target = Some(self.focus_camera(feature, &board_camera));
        }
        if std::mem::take(&mut self.pending_overview) {
            self.camera_target = Some(board_camera);
        }
        // Kameraet følger toget mens runden pågår.
        if self.presence >= FOCUS_AT
            && self.done.is_none()
            && !leaving
            && self.travel.as_ref().is_some_and(|travel| travel.follow)
        {
            self.camera_target = self.train_camera(&board_camera);
        }
        if let Some(pair) = self.pending_pair.take() {
            self.before_pair = Some(camera);
            self.camera_target = Some(self.pair_camera(pair, &board_camera));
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
        // Det som tegnes: før kartet er samlet ses det litt lenger unna, på
        // en klode som krummer mer.
        let settled = smooth(0.0, 1.0, self.presence);
        let view = Camera {
            scale: camera.scale * egui::lerp(PULLED_BACK..=1.0, settled),
            curve: camera.curve * (1.0 + EXTRA_CURVE * (1.0 - settled)),
            // Kartet samles flatt, og lener seg når det er på plass.
            lean: camera.lean.map(|lean| Lean {
                raised: lean.raised * settled,
                ..lean
            }),
            ..camera
        };
        // Et kart i 2D trenger ikke høydene.
        if let Some(heights) = self.heights.as_ref().filter(|_| raised > 0.0)
            && self.near.follow(heights, &view, UNPACKED)
        {
            ctx.request_repaint();
        }
        // Spilleren har gått bort fra forekomsten når den ligger et stykke
        // fra midten eller utsnittet er mye større eller mindre.
        let home = match &self.travel {
            Some(_) => self.train_camera(&board_camera),
            None => self
                .focus
                .map(|feature| self.focus_camera(feature, &board_camera)),
        };
        let lost_train = self
            .travel
            .as_ref()
            .is_some_and(|travel| !travel.follow && self.done.is_none());
        let strayed = lost_train
            || self.camera_target.is_none()
                && self.travel.is_none()
                && home.is_some_and(|home| {
                    let at = camera.map_to_screen(home.center);
                    let offset = (at[0] - middle[0]).hypot(at[1] - middle[1]);
                    let zoomed = camera.scale / home.scale;
                    offset > viewport[0].min(viewport[1]) * 0.15 || !(0.5..=2.0).contains(&zoomed)
                });

        // Tastatur.
        let typing_now = self.typing && self.naming();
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
        if escape && !leaving {
            self.leaving = Some(Outcome::Quit);
        }

        let mut finished = false;
        let asking = self.session.phase == Phase::Asking && !leaving;
        let caught = self.caught;
        if !held {
            self.caught = false;
        }
        // Etter runden viser et trykk hvordan det gikk med forekomsten under
        // fingeren. Et trykk utenfor legger den bort igjen.
        if self.done.is_some()
            && !leaving
            && response.clicked()
            && !was_touch_panning
            && !caught
            && let Some(pos) = response.interact_pointer_pos()
        {
            let picked = self.pick(&view, local(pos)).filter(|&feature| {
                // Stedene det ikke ble spurt om i «Plasser», vises ikke.
                self.in_board[feature as usize] && !self.hidden(feature)
            });
            let at = self.ground(&view).screen_to_map(local(pos));
            let marked =
                picked.filter(|&feature| self.points || self.feature_px(&view, feature) < TINY_PX);
            self.marks.ping(
                marked.map_or(at, |feature| self.anchor(feature)),
                Verdict::Nothing,
            );
            self.inspect(lang, picked);
            ctx.request_repaint();
        }
        // Tasten som gikk videre fra siste svar skal ikke også starte på nytt,
        // så den gjelder først når lysningen er over.
        if self.done.is_some()
            && self.cheer.is_none()
            && !leaving
            && enter
            && ctx.memory(|memory| memory.focused().is_none())
        {
            self.leaving = Some(self.onward());
        }
        if asking
            && self.session.config.mode == Mode::Find
            && response.clicked()
            // Fingre som har flyttet kartet, skal ikke også regnes som et trykk.
            && !was_touch_panning
            // Et trykk som stoppet kartet, er heller ikke et svar.
            && !caught
            && let Some(pos) = response.interact_pointer_pos()
        {
            let picked = self
                .pick(&view, local(pos))
                .filter(|&feature| self.in_board[feature as usize]);
            let at = self.ground(&view).screen_to_map(local(pos));
            self.tapped = picked.map(|feature| (feature, at));
            let verdict = match picked {
                None => Verdict::Nothing,
                Some(_) if picked == self.session.question().map(|asked| asked.feature) => {
                    Verdict::Right
                }
                Some(_) => Verdict::Wrong,
            };
            // En forekomst med prikk eller ring svarer derfra, og en flate
            // der fingeren traff.
            let marked =
                picked.filter(|&feature| self.points || self.feature_px(&view, feature) < TINY_PX);
            self.marks
                .ping(marked.map_or(at, |feature| self.anchor(feature)), verdict);
            finished |= self.act(Action::Tap(picked), lang, now);
        }
        if asking
            && self.naming()
            && !typing_now
            && let Some(index) = digit
        {
            finished |= self.act(Action::Choose(index), lang, now);
        }
        if asking
            && self.session.config.mode == Mode::Pin
            && response.clicked()
            && !was_touch_panning
            && let Some(pos) = response.interact_pointer_pos()
        {
            // Nålen står der til spilleren sier seg ferdig. Et nytt trykk
            // flytter den.
            let at = self.ground(&view).screen_to_map(local(pos));
            self.pin = Some((at, 0.0));
            self.marks.ping(at, Verdict::Nothing);
            ctx.request_repaint();
        }
        // Toget kjører mot stoppet det spørres om. Kommer det fram før
        // svaret, vises svaret.
        if self.done.is_none()
            && !leaving
            && self.presence >= 1.0
            && let Some(travel) = &mut self.travel
            && !travel.arrived
        {
            let leg = self.session.current;
            let arrived = match &mut travel.live {
                // Toget glir mot posisjonen, og er framme når spilleren er det.
                Some(live) => {
                    let target = live.target.unwrap_or(live.shown);
                    live.shown += (target - live.shown) * (1.0 - (-step * LIVE_EASE).exp());
                    if (target - live.shown).abs() < 1.0 {
                        live.shown = target;
                    }
                    let (_, to) = travel.leg(leg);
                    target >= to - ARRIVED
                }
                None => {
                    let pace = match self.session.phase {
                        Phase::Asking => 1.0,
                        _ => HURRY,
                    };
                    let seconds = travel.seconds(leg);
                    travel.clock = (travel.clock + step * pace).min(seconds);
                    travel.clock >= seconds
                }
            };
            if arrived {
                travel.arrived = true;
                let late = self.session.phase == Phase::Asking;
                if late {
                    // Det var toget som kom, og ikke spilleren som svarte.
                    let answered = self.answered;
                    finished |= self.act(Action::Skip, lang, now);
                    self.answered = answered;
                }
                let dwell = if self.told.is_some() {
                    STORY_DWELL_SECONDS
                } else if late {
                    LATE_DWELL_SECONDS
                } else {
                    DWELL_SECONDS
                };
                self.advance_at = Some(now + dwell);
            }
            ctx.request_repaint();
        }
        if matches!(self.session.phase, Phase::Answered { .. }) && !leaving && !self.travelling() {
            let due = self.advance_at.is_some_and(|at| now >= at);
            // Mens spilleren skriver svarene, går bare det som venter på
            // spilleren videre med tasten, og det gjør en fortelling.
            let waits = self.advance_at.is_none() || self.told.is_some();
            if due || (enter && (!typing_now || waits)) {
                finished |= self.next(lang, now);
            } else if let Some(at) = self.advance_at {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64((at - now).max(0.0)));
            }
        }
        // Etter spørsmålet over, så tasten som setter nålen ikke også går
        // videre til neste spørsmål.
        // En knapp med tastaturfokus tar tasten selv.
        if asking
            && enter
            && ctx.memory(|memory| memory.focused().is_none())
            && self.session.config.mode == Mode::Pin
            && let Some((at, _)) = self.pin
        {
            finished |= self.act(Action::Pin(at), lang, now);
        }
        // Kartet. Fargen til terrenglagene følger paletten og innstillingene.
        let new_map = std::mem::take(&mut self.needs_upload);
        if new_map {
            self.uploaded_with = Some(palette);
            self.map_upload = next_upload();
            self.colors_dirty = true;
        }
        // Et brett med stasjoner viser jernbanen uansett.
        let layers = layers.on_board(&self.pack, self.session.config.board);
        let relayered = new_map || self.layers != layers;
        if let Some(terrain) = &self.terrain
            && (relayered || self.veiled != raised)
        {
            // Skyggene viser høydene i 3D, så høydetrinnene tones ut.
            self.veiled = raised;
            self.terrain_colors = Arc::new(theme::terrain_colors(
                palette,
                layers,
                terrain,
                1.0 - smooth(0.0, 1.0, raised),
            ));
            self.terrain_colors_upload = next_upload();
            if relayered {
                self.layers = layers;
                self.terrain_upload = next_upload();
            }
        }
        if std::mem::take(&mut self.colors_dirty) {
            let colors = self.colors(palette, false);
            if new_map {
                // Et nytt kart eller et nytt utseende er ingen bevegelse.
                self.recolor.set(colors);
            } else {
                let mut recolor = std::mem::take(&mut self.recolor);
                recolor.change(colors, &self.group_of_unit, |area| self.flood_source(area));
                self.recolor = recolor;
                ctx.request_repaint();
            }
            self.colors_upload = next_upload();
        }
        // Omrisset følger forekomsten som er uthevet. Det blir liggende når
        // ingen er det, for da tegnes det ikke.
        if let Some((feature, ..)) = self.marks.emphasis()
            && self.outlined != Some(feature)
        {
            self.outlined = Some(feature);
            self.outline = Arc::new(self.outline_of(feature));
            self.outline_upload = next_upload();
        }
        let clear = self.clear.map_or(rect, |clear| clear.intersect(rect));
        // I 3D dekker havet det som er under det. Da står gradtallene oppå.
        let sea = self.sea.clone().filter(|_| raised > 0.0);
        let labels = self.grid(ui, rect, clear, &view, palette, lang);
        let (under, over) = match sea {
            Some(_) => (Vec::new(), labels),
            None => (labels, Vec::new()),
        };
        let write = |labels: Vec<GridLabel>, over: f32| {
            let mut painter = ui.painter_at(rect);
            painter.set_opacity(smooth(0.0, 0.3, self.presence));
            for GridLabel { at, galley, ink } in labels {
                let color = palette.grid_text.lerp_to_gamma(palette.ink_soft, over);
                let color = palette.bg.lerp_to_gamma(color, ink);
                let color = color.gamma_multiply(1.0 - over * (1.0 - ink));
                painter.galley_with_override_text_color(at, galley, color);
            }
        };
        write(under, 0.0);
        let (origin, reach) = self.gather;
        ui.painter().add(egui_wgpu::Callback::new_paint_callback(
            rect,
            MapCallback {
                camera: view,
                gathering: Gathering {
                    origin,
                    reach,
                    amount: self.presence,
                },
                pieces: self.pieces.clone(),
                map: self.map.clone(),
                terrain: self.terrain.clone(),
                // Et kart i 2D trenger ikke høydene på skjermkortet.
                heights: self.heights.clone().filter(|_| raised > 0.0),
                sea,
                sea_style: theme::sea(
                    palette,
                    smooth(0.0, 1.0, raised),
                    theme::has_oceans(&self.pack),
                ),
                near: self.near.clone(),
                shading: theme::shading(palette, smooth(0.0, 1.0, raised)),
                fade: self.fade.clone(),
                group_of_unit: self.group_of_unit.clone(),
                area_in_board: self.area_in_board.clone(),
                palette,
                shore: self.pack.boards[self.session.config.board].section == Section::Nature,
                map_upload: self.map_upload,
                colors: self.recolor.colors(),
                colors_before: self.recolor.before(),
                colors_follow: self.recolor.follows(),
                colors_upload: self.colors_upload,
                floods: self.recolor.floods(),
                glint: self.glint(),
                outline: self.outline.clone(),
                outline_upload: self.outline_upload,
                outline_style: self.marks.outline(palette, self.presence),
                terrain_colors: self.terrain_colors.clone(),
                terrain_colors_upload: self.terrain_colors_upload,
                lines: self.layers,
                terrain_upload: self.terrain_upload,
            },
        ));

        write(over, smooth(0.0, 1.0, raised));
        self.overlays(ui, rect, &view, lang, palette);
        let safe = ctx.content_rect().intersect(rect);
        let (quit, prompt) = self.prompt(ui, safe, lang, palette, gallery);
        if quit && self.leaving.is_none() {
            self.leaving = Some(Outcome::Quit);
        }
        let (done, answers) = self.answers(ui, safe, lang, now, palette, gallery);
        finished |= done;
        // På en bred skjerm ses kartet på begge sider av svarkortet. Da står
        // lengdegradene langs skjermens nedre kant og går bak kortet, i stedet
        // for å flyte over det.
        let beside = safe.width() - answers.width() >= 2.0 * BESIDE_ANSWERS;
        self.clear = Some(Rect::from_min_max(
            pos2(safe.left(), prompt.bottom()),
            pos2(
                safe.right(),
                if beside { safe.bottom() } else { answers.top() },
            ),
        ));
        if strayed && !leaving && self.recenter(ui, answers, lang, palette) {
            self.camera_target = home;
            if let Some(travel) = &mut self.travel {
                travel.follow = true;
            }
            ctx.request_repaint();
        }

        self.view_button = None;
        if self.heights.is_some() {
            let (place, clicked) = self.switch_view(ui, answers, *shown, lang, palette);
            self.view_button = Some(place);
            if clicked && !leaving {
                *shown = shown.other();
                ctx.request_repaint();
            }
        }

        // Minikartet får fargene uten spørsmål og svar, så det ikke røper noe.
        // Prikken viser bare det som alt er markert på hovedkartet.
        let scene = minimap::Scene {
            safe,
            prompt,
            answers,
            map: &self.map,
            route: self
                .route
                .as_ref()
                .filter(|_| self.session.config.mode != Mode::Pin)
                .map(|route| route.points.as_slice()),
            marked: self.marks.marked().map(|(feature, emphasis)| {
                let color = match emphasis {
                    Emphasis::Asked => palette.spot,
                    Emphasis::Solved => palette.good,
                    Emphasis::Revealed => palette.bad,
                };
                (self.anchor(feature), color)
            }),
            camera: &view,
            // Minikartet følger ikke med ut.
            zoom: if leaving {
                0.0
            } else {
                camera.scale / board_camera.scale
            },
            palette,
        };
        let mut minimap = std::mem::replace(&mut self.minimap, Minimap::new(self.board_bounds));
        let go_to = minimap.show(ui, &scene, || self.colors(palette, true));
        self.minimap = minimap;
        if let Some(center) = go_to.filter(|_| !leaving) {
            // Et trykk eller drag i minikartet flytter utsnittet dit.
            self.camera = Some(Camera { center, ..camera });
            self.camera_target = None;
            self.glide.stop();
            ctx.request_repaint();
        }

        if finished && self.done.is_none() {
            self.finish(lang, now);
            self.cheer = Some(0.0);
            ctx.request_repaint();
        }
        Outcome::Playing
    }

    /// Bakgrunnen bak kartet: et svakt gradnett av lengde- og breddegrader, som
    /// følger kartet når det flyttes og zoomes. Hovedstrekene får gradtallet der
    /// de krysser venstre og nedre kant av `clear`, feltet kortene ikke dekker.
    /// Et gradtall som land ville dekket deler av, tegnes ikke. Gradnettet
    /// kommer først når skjermen kommer fram, og går sist ut.
    fn grid(
        &self,
        ui: &egui::Ui,
        rect: Rect,
        clear: Rect,
        camera: &Camera,
        palette: &Palette,
        lang: Lang,
    ) -> Vec<GridLabel> {
        /// Avstanden fra kanten av feltet til gradtallene.
        const EDGE: f32 = 8.0;
        let mut painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, palette.bg);
        painter.set_opacity(smooth(0.0, 0.3, self.presence));
        let mut lines = graticule::lines(camera, &self.map.projection, theme::GRID);
        // De svake strekene tegnes først, så de tydelige ligger hele oppå.
        lines.sort_by(|a, b| a.level.total_cmp(&b.level));
        let mut labels = Vec::new();
        for line in &lines {
            let points: Vec<egui::Pos2> = line
                .points
                .iter()
                .map(|point| pos2(rect.min.x + point[0], rect.min.y + point[1]))
                .collect();
            let stroke = Stroke::new(1.0, theme::grid_line(palette, line.level));
            // Gradtallet kommer i andre halvdel av veien mot hovedstrek, så det
            // ikke står dobbelt så mange tall en stund før rutene deles.
            let ink = ((line.level - (graticule::MAJOR - 0.5)) * 2.0).clamp(0.0, 1.0);
            if ink > 0.05
                && let Some(text) = grid_label(line, lang)
            {
                let font = FontId::proportional(9.5);
                let galley = painter.layout_no_wrap(text, font, palette.grid_text);
                // Breddegradene står langs venstre kant og lengdegradene langs
                // den nedre.
                let (axis, along) = match line.axis {
                    Axis::Parallel => (0, clear.left() + EDGE + galley.size().x / 2.0),
                    Axis::Meridian => (1, clear.bottom() - EDGE - galley.size().y / 2.0),
                };
                // Rundt en pol krysser en breddegrad kanten to steder, og
                // bare det ene trenger å ligge i feltet.
                let plate = points.windows(2).find_map(|pair| {
                    let (from, to) = (pair[0], pair[1]);
                    let (a, b) = (from[axis] - along, to[axis] - along);
                    let at =
                        ((a <= 0.0) != (b <= 0.0)).then(|| from + (to - from) * (a / (a - b)))?;
                    let plate = Rect::from_center_size(at, galley.size() + vec2(8.0, 2.0));
                    clear.contains_rect(plate).then_some(plate)
                });
                if let Some(plate) = plate {
                    labels.push((line.level, plate, galley, ink));
                }
            }
            if line.circle.is_some_and(|circle| circle != Circle::Equator) {
                painter.extend(egui::Shape::dashed_line(&points, stroke, 5.0, 4.0));
            } else {
                painter.add(egui::Shape::line(points, stroke));
            }
        }
        // Gradtallene bryter streken de står på. De sterkeste plasseres først,
        // og et tall som ville dekket et annet, faller bort.
        let ground = self.ground(camera);
        let covered = |at: egui::Pos2| {
            let point = ground.screen_to_map([at.x - rect.min.x, at.y - rect.min.y]);
            self.fade.at(point) > 8 && self.map.unit_at(point).is_some()
        };
        let mut placed: Vec<Rect> = self.view_button.into_iter().collect();
        let mut shown = Vec::new();
        for (_, plate, galley, ink) in labels.into_iter().rev() {
            let corners = [
                plate.left_top(),
                plate.right_top(),
                plate.center(),
                plate.left_bottom(),
                plate.right_bottom(),
            ];
            if placed.iter().any(|other| other.intersects(plate))
                || corners.into_iter().any(covered)
            {
                continue;
            }
            painter.rect_filled(plate, 0.0, palette.bg);
            let at = plate.center() - galley.size() / 2.0;
            shown.push(GridLabel { at, galley, ink });
            placed.push(plate.expand(6.0));
        }
        shown
    }

    /// Ringer rundt små enheter, prikker på steder og navnelapper på dem som
    /// er besvart. De kommer når kartet under dem er samlet.
    fn overlays(&self, ui: &egui::Ui, rect: Rect, camera: &Camera, lang: Lang, palette: &Palette) {
        let ground = self.ground(camera);
        let mut painter = ui.painter_at(rect);
        let shown = smooth(0.8, 1.0, self.presence);
        painter.set_opacity(shown);
        if let Some(route) = self.route() {
            let line: Vec<egui::Pos2> = route
                .points
                .iter()
                .map(|&point| {
                    let at = ground.map_to_screen(point);
                    pos2(rect.min.x + at[0], rect.min.y + at[1])
                })
                .collect();
            if self.travel.is_some() {
                // På en reise er ruten foran en svak strek, og det som er
                // kjørt tegnes oppå, se [`Self::journey_line`].
                painter.add(egui::Shape::line(
                    line.clone(),
                    Stroke::new(4.0, palette.card),
                ));
                painter.add(egui::Shape::line(line, Stroke::new(2.0, palette.ink_soft)));
            } else {
                // En lys kant under streken holder den synlig over alle farger.
                painter.add(egui::Shape::line(
                    line.clone(),
                    Stroke::new(5.0, palette.card),
                ));
                painter.add(egui::Shape::line(line, Stroke::new(2.5, palette.accent)));
            }
        }
        let place = |point: [f32; 2]| {
            let at = ground.map_to_screen(point);
            pos2(rect.min.x + at[0], rect.min.y + at[1])
        };
        if let Some(route) = self.route() {
            let ends = [route.points.first(), route.points.last()];
            for (index, point) in ends.into_iter().enumerate() {
                if let Some(&point) = point.filter(|_| route.addressed[index]) {
                    address(&painter, place(point), index == 1, palette);
                }
            }
        }
        self.tracks(&painter, rect, place, palette);
        let (asked, flashing) = (self.asked(), self.marks.flashing());
        let board = &self.pack.boards[self.session.config.board];
        // Forekomsten som vises fram med navnelapp og nål: det siste svaret,
        // og etter runden den spilleren ser nærmere på.
        let last = match self.done {
            Some(_) => self.inspected,
            None => self.session.outcomes.last().map(|outcome| outcome.feature),
        };
        // Lappene tegnes til slutt, så ingen prikk havner oppå en lapp.
        let mut plates = Vec::new();
        let pinning = self.session.config.mode == Mode::Pin;
        let journey = self.travel.is_some();
        self.journey_line(&painter, place, palette);
        let answered = matches!(self.session.phase, Phase::Answered { .. }) || self.done.is_some();
        // Streken fra nålen til stedet den skulle stått ligger under prikkene.
        if answered
            && let Some((pin, _)) = self.pin
            && let Some(feature) = last
        {
            let (from, to) = (place(pin), place(self.anchor(feature)));
            let age = self.marks.answered(feature).unwrap_or(PIN_LINE);
            let reached = from + (to - from) * ease_out(age / PIN_LINE);
            let color = match self.states[feature as usize] {
                FeatureState::Missed => palette.bad,
                _ => palette.good,
            };
            painter.line_segment([from, reached], Stroke::new(4.5, palette.card));
            painter.extend(egui::Shape::dashed_line(
                &[from, reached],
                Stroke::new(2.0, color),
                6.0,
                4.0,
            ));
        }
        // Det uthevede tegnes til slutt, så nabopunktene ikke dekker det.
        let (above, below): (Vec<u32>, Vec<u32>) = board
            .features
            .iter()
            .partition(|&&feature| self.marks.on_top(feature));
        let zoomed = camera.scale / self.board_camera([rect.width(), rect.height()]).scale;
        let near = smooth(DOT_ZOOM[0], DOT_ZOOM[1], zoomed);
        let dot_ring = egui::lerp(DOT_RING_RADIUS[0]..=DOT_RING_RADIUS[1], near);
        let dot_grown = egui::lerp(DOT_GROWN[0]..=DOT_GROWN[1], near);
        for feature in below.into_iter().chain(above) {
            // Stedene som ikke er besvart, vises ikke. Da ville nålen bare
            // vært et valg mellom prikker.
            if self.hidden(feature) {
                continue;
            }
            let at = place(self.anchor(feature));
            if !rect.expand(40.0).contains(at) {
                continue;
            }
            // Prikken og ringen rister etter et galt svar. Navnelappen står.
            let mark = at + vec2(self.marks.shift(feature), 0.0);
            // Prikken har en ring rundt seg som navnelappen må under.
            let mut ringed = false;
            let size = self.feature_px(camera, feature);
            let state = self.states[feature as usize];
            let state_color = match state {
                FeatureState::Open => palette.ink_soft,
                FeatureState::Solved { .. } => palette.good,
                FeatureState::Missed => palette.bad,
            };
            if self.points {
                let color = match state {
                    _ if flashing == Some(feature) => palette.bad,
                    _ if asked == Some(feature) => palette.spot,
                    FeatureState::Open => palette.ink,
                    _ => state_color,
                };
                ringed = self
                    .marks
                    .ring(&painter, feature, mark, dot_ring, near, palette);
                // Kanten i kortfargen skiller prikken fra flaten under.
                let radius = DOT_RADIUS
                    * egui::lerp(1.0..=dot_grown, self.marks.grown(feature))
                    * self.marks.swell(feature)
                    * self.cheer_swell(feature);
                let edge = Stroke::new(1.5, palette.card);
                if self.waypoint(feature) {
                    let reach = radius * DIAMOND_RADIUS / DOT_RADIUS;
                    let corners = vec![
                        mark - vec2(0.0, reach),
                        mark + vec2(reach, 0.0),
                        mark + vec2(0.0, reach),
                        mark - vec2(reach, 0.0),
                    ];
                    painter.add(egui::Shape::convex_polygon(corners, color, edge));
                } else {
                    painter.circle(mark, radius, color, edge);
                }
            } else if size < TINY_PX {
                let color = if flashing == Some(feature) {
                    palette.bad
                } else {
                    state_color
                };
                let radius = RING_RADIUS
                    * (0.75 + 0.25 * self.marks.swell(feature) * self.cheer_swell(feature));
                if !self
                    .marks
                    .ring(&painter, feature, mark, radius, 0.0, palette)
                {
                    painter.circle_stroke(mark, radius, Stroke::new(1.8, color));
                }
            }
            let answered = state != FeatureState::Open;
            // På en reise har alle stoppene toget har vært på, navnet sitt.
            let passed = journey && (answered || self.been_at(feature));
            if (answered && size > 46.0) || last == Some(feature) || passed {
                // Lappen har sin egen bakgrunn, så navnet kan leses uansett
                // hvilken farge flaten under har.
                let below = if self.points && !ringed {
                    vec2(0.0, DOT_RADIUS + 13.0)
                } else if self.points {
                    vec2(0.0, dot_ring + 13.0)
                } else if size < TINY_PX {
                    vec2(0.0, RING_RADIUS + 12.0)
                } else if self.lines.is_some() {
                    // Under streken, så den ikke dekkes av sitt eget navn.
                    vec2(0.0, LINE_WIDTH + 14.0)
                } else {
                    vec2(0.0, 0.0)
                };
                // Står nålen under stedet, går lappen over det, så nålen
                // ikke dekker navnet.
                let pin_below = self.pin.is_some_and(|(pin, _)| place(pin).y > at.y);
                let below = if pinning && last == Some(feature) && pin_below {
                    -below
                } else {
                    below
                };
                // Lappen til det siste svaret kommer fram nedenfra.
                let arrived = self.marks.arrived(feature);
                let below = below + vec2(0.0, 6.0 * (1.0 - arrived));
                let galley = painter.layout_no_wrap(
                    self.name(lang, feature).to_uppercase(),
                    FontId::proportional(10.5),
                    palette.ink,
                );
                let plate = Rect::from_center_size(at + below, galley.size() + vec2(10.0, 6.0));
                // En lang lapp nær kanten skyves inn, så hele kan leses.
                let inside = rect.shrink(6.0);
                let push =
                    (inside.min.x - plate.min.x).max(0.0) - (plate.max.x - inside.max.x).max(0.0);
                let plate = plate.translate(vec2(push, 0.0));
                plates.push((plate, galley, state_color, arrived));
            }
        }
        for (plate, galley, line, arrived) in plates {
            let mut painter = painter.clone();
            painter.set_opacity(shown * arrived);
            painter.rect(
                plate,
                theme::LABEL_RADIUS,
                palette.card,
                Stroke::new(1.0, line),
                egui::StrokeKind::Inside,
            );
            painter.galley(plate.center() - galley.size() / 2.0, galley, palette.ink);
        }
        self.marks.pings(&painter, place, palette);
        if let Some(train) = self.train() {
            let at = place(train);
            painter.circle(
                at,
                TRAIN_RADIUS + 3.0,
                palette.accent.gamma_multiply(0.25),
                Stroke::NONE,
            );
            painter.circle(
                at,
                TRAIN_RADIUS,
                palette.accent,
                Stroke::new(2.0, palette.card),
            );
            painter.circle_filled(at, 2.5, palette.card);
        }
        if let Some((at, age)) = self.pin {
            let color = match (answered, last.map(|feature| self.states[feature as usize])) {
                (true, Some(FeatureState::Missed)) => palette.bad,
                (true, Some(_)) => palette.good,
                _ => palette.accent,
            };
            let landed = ease_out(age / PIN_DROP);
            let mut painter = painter.clone();
            painter.set_opacity(shown * landed);
            pin(
                &painter,
                place(at) - vec2(0.0, 14.0 * (1.0 - landed)),
                color,
                palette,
            );
        }
    }

    /// Reisen på kartet: det toget har kjørt er en kraftig strek, og det som
    /// er igjen en tynn. Stoppene langs den vises ikke før toget er der.
    fn journey_line(
        &self,
        painter: &egui::Painter,
        place: impl Fn([f32; 2]) -> egui::Pos2,
        palette: &Palette,
    ) {
        let Some(travel) = &self.travel else {
            return;
        };
        let journey = &travel.journey;
        let reached = match self.done {
            Some(_) => journey.length(),
            None => travel.along(self.session.current),
        };
        let screen = |line: Vec<[f32; 2]>| line.into_iter().map(&place).collect::<Vec<_>>();
        // En rute er tegnet hele, se [`Self::overlays`]. Sporet foran toget
        // får en stiplet strek oppå.
        if self.route.is_none() {
            let ahead = screen(journey.stretch(reached, journey.length()));
            painter.add(egui::Shape::dashed_line(
                &ahead,
                Stroke::new(2.0, palette.ink_soft),
                5.0,
                4.0,
            ));
        }
        let behind = screen(journey.stretch(0.0, reached));
        painter.add(egui::Shape::line(
            behind.clone(),
            Stroke::new(6.0, palette.card),
        ));
        painter.add(egui::Shape::line(behind, Stroke::new(3.5, palette.accent)));
    }

    /// Strekene på et brett som spør om streker, som jernbanelinjer. Hver
    /// har fargen til svaret sitt. De som ikke er besvart ligger underst, og
    /// den uthevede øverst, med streker som vandrer langs den. `place` gir
    /// skjermpunktet til et kartpunkt.
    fn tracks(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        place: impl Fn([f32; 2]) -> egui::Pos2,
        palette: &Palette,
    ) {
        let Some(lines) = &self.lines else {
            return;
        };
        let board = &self.pack.boards[self.session.config.board];
        let (asked, flashing) = (self.asked(), self.marks.flashing());
        let frame = rect.expand(4.0 * LINE_WIDTH);
        let mut order: Vec<(u8, u32)> = board
            .features
            .iter()
            .map(|&feature| {
                let lifted = self.marks.line(feature).is_some()
                    || asked == Some(feature)
                    || flashing == Some(feature);
                let answered = self.states[feature as usize] != FeatureState::Open;
                (2 * u8::from(lifted) + u8::from(answered), feature)
            })
            .collect();
        order.sort_unstable();
        for (_, feature) in order {
            let color = match self.states[feature as usize] {
                _ if flashing == Some(feature) => palette.bad,
                _ if asked == Some(feature) => palette.accent,
                FeatureState::Open => palette.ink,
                FeatureState::Solved { .. } => palette.good,
                FeatureState::Missed => palette.bad,
            };
            let mark = self.marks.line(feature);
            // Streken blir bredere når den er uthevet, og når lysningen
            // etter runden går forbi den.
            let width = LINE_WIDTH
                * mark.map_or(1.0, |mark| mark.width)
                * (0.5 + 0.5 * self.cheer_swell(feature));
            // Den rister etter et galt svar, som en prikk.
            let shift = vec2(self.marks.shift(feature), 0.0);
            let parts: Vec<Vec<egui::Pos2>> = lines.features[feature as usize]
                .iter()
                .map(|part| part.iter().map(|&point| place(point) + shift).collect())
                .filter(|part: &Vec<egui::Pos2>| Rect::from_points(part).intersects(frame))
                .collect();
            let trace = mark.and_then(|mark| mark.trace);
            if let Some((_, shown)) = trace {
                let glow = color.gamma_multiply(LINE_GLOW_STRENGTH * shown);
                for part in &parts {
                    painter.add(egui::Shape::line(
                        part.clone(),
                        Stroke::new(width + LINE_GLOW, glow),
                    ));
                }
            }
            // Kanten i kortfargen skiller streken fra flatene og fra andre
            // streker den møter.
            for part in &parts {
                painter.add(egui::Shape::line(
                    part.clone(),
                    Stroke::new(width + 2.0 * LINE_CASING, palette.card),
                ));
            }
            for part in &parts {
                painter.add(egui::Shape::line(part.clone(), Stroke::new(width, color)));
            }
            if let Some((offset, shown)) = trace {
                let stroke = Stroke::new(width * 0.45, palette.card.gamma_multiply(shown));
                for part in &parts {
                    painter.extend(egui::Shape::dashed_line_with_offset(
                        part,
                        stroke,
                        &LINE_DASH[..1],
                        &LINE_DASH[1..],
                        offset,
                    ));
                }
            }
        }
    }

    /// Én strek per spørsmål: grønn for riktig, rød for feil, lys for det som står for tur.
    fn progress(&self, ui: &mut egui::Ui, palette: &Palette) {
        let total = self.session.questions.len();
        // Med mange spørsmål krymper både strekene og mellomrommene, så raden
        // aldri gjør kortet bredere enn skjermen.
        let step = (ui.available_width() / total.max(1) as f32).min(17.0);
        let gap = (step * 0.6).min(3.0);
        let width = step - gap;
        let (rect, _) =
            ui.allocate_exact_size(vec2((width + gap) * total as f32, 4.0), Sense::hover());
        // Streken til det siste svaret vokser et øyeblikk når svaret kommer.
        let answered = self.session.outcomes.len().checked_sub(1);
        let swell = self
            .marks
            .last_answer()
            .map_or(0.0, |age| 1.0 - ease_out(age / 0.5));
        for index in 0..total {
            let color = match self.session.outcomes.get(index) {
                Some(outcome) if outcome.solved && outcome.misses == 0 => palette.good,
                Some(_) => palette.bad,
                None if index == self.session.current => palette.ink,
                None => palette.card_line,
            };
            let left = rect.min.x + (width + gap) * index as f32;
            let grow = if answered == Some(index) { swell } else { 0.0 };
            ui.painter().rect_filled(
                Rect::from_min_size(pos2(left, rect.min.y), vec2(width, 4.0))
                    .expand2(vec2(1.0, 3.0) * grow),
                2.0,
                color,
            );
        }
    }

    /// Kortet øverst med spørsmålet. Gir `true` hvis spilleren vil tilbake, og
    /// hvor kortet står.
    fn prompt(
        &self,
        ui: &egui::Ui,
        safe: Rect,
        lang: Lang,
        palette: &Palette,
        gallery: &mut Gallery,
    ) -> (bool, Rect) {
        /// Plassen til flagget eller våpenet i kortet.
        const EMBLEM: egui::Vec2 = vec2(104.0, 64.0);
        let mut quit = false;
        let width = (safe.width() - 24.0).min(520.0);
        // Forekomsten det spørres om med flagg eller våpen. En forekomst uten
        // bilde spørres det om med navnet.
        let shown = self
            .session
            .question()
            .filter(|_| self.session.config.clue == Clue::Emblem)
            .and_then(|question| self.picture(ui.ctx(), gallery, question.feature));
        let arrived = self.cards();
        let slide = (1.0 - arrived) * CARD_SLIDE;
        let area = egui::Area::new(egui::Id::unique("prompt"))
            .fixed_pos(pos2(
                safe.center().x - width / 2.0,
                safe.min.y + 10.0 - slide,
            ))
            .fade_in(false)
            .show(ui.ctx(), |ui| {
                ui.multiply_opacity(arrived);
                theme::card(palette).show(ui, |ui| {
                    ui.set_width(width - 28.0);
                    ui.horizontal(|ui| {
                        if ui
                            .add(egui::Button::new("‹").min_size(vec2(theme::TOUCH, theme::TOUCH)))
                            .clicked()
                        {
                            quit = true;
                        }
                        ui.vertical(|ui| {
                            if let Some(summary) = &self.done {
                                summary.show(ui, lang, palette);
                                self.progress(ui, palette);
                                return;
                            }
                            if let Some(picture) = shown {
                                let beside = picture.fit(EMBLEM).x + ui.spacing().item_spacing.x;
                                ui.set_max_width((ui.available_width() - beside).max(0.0));
                            }
                            let total = self.session.questions.len();
                            let number = (self.session.current + 1).min(total);
                            let mut count = format!("{number} / {total}");
                            if self.session.config.mode == Mode::Pin {
                                count += &format!(
                                    " · {} {}",
                                    self.session.points().0,
                                    lang.pick("poeng", "points")
                                );
                            }
                            ui.label(theme::label(&count, palette.ink_soft));
                            let mode = self.session.config.mode;
                            match (mode, self.session.question()) {
                                (_, Some(_)) if shown.is_some() => {
                                    let flag = self.emblem_kind == Some(Kind::Flag);
                                    let text = match (mode, flag) {
                                        (Mode::Find | Mode::Pin, true) => lang.pick(
                                            "Hvor hører dette flagget hjemme?",
                                            "Where does this flag belong?",
                                        ),
                                        (Mode::Find | Mode::Pin, false) => lang.pick(
                                            "Hvor hører dette våpenet hjemme?",
                                            "Where does this coat of arms belong?",
                                        ),
                                        (Mode::Name | Mode::Journey, true) => lang
                                            .pick("Hvem har dette flagget?", "Whose flag is this?"),
                                        (Mode::Name | Mode::Journey, false) => lang.pick(
                                            "Hvem har dette våpenet?",
                                            "Whose coat of arms is this?",
                                        ),
                                    };
                                    ui.label(egui::RichText::new(text).strong().size(16.0));
                                }
                                (Mode::Find | Mode::Pin, Some(question))
                                    if self.question(question.feature).is_some() =>
                                {
                                    let story = self.question(question.feature);
                                    let text = story.map_or("", |story| lang.text(&story.question));
                                    ui.label(egui::RichText::new(text).strong().size(16.0));
                                }
                                (Mode::Name, Some(question))
                                    if self.question(question.feature).is_some() =>
                                {
                                    ui.label(
                                        egui::RichText::new(
                                            lang.pick("Hva skjedde her?", "What happened here?")
                                                .to_uppercase(),
                                        )
                                        .strong()
                                        .size(18.0),
                                    );
                                }
                                (Mode::Find | Mode::Pin, Some(question)) => {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.spacing_mut().item_spacing.x = 5.0;
                                        // En bane går et sted, den ligger ikke.
                                        ui.label(if self.lines.is_some() {
                                            lang.pick("Hvor går", "Where is")
                                        } else {
                                            lang.pick("Hvor ligger", "Where is")
                                        });
                                        ui.label(
                                            egui::RichText::new(
                                                format!("{}?", self.name(lang, question.feature))
                                                    .to_uppercase(),
                                            )
                                            .strong()
                                            .size(18.0),
                                        );
                                    });
                                }
                                (Mode::Name, Some(_)) => {
                                    ui.label(
                                        egui::RichText::new(
                                            lang.pick("Hva heter dette?", "What is this called?")
                                                .to_uppercase(),
                                        )
                                        .strong()
                                        .size(18.0),
                                    );
                                }
                                (Mode::Journey, Some(_)) => {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.spacing_mut().item_spacing.x = 5.0;
                                        ui.label(
                                            egui::RichText::new(
                                                self.next_question(lang).to_uppercase(),
                                            )
                                            .strong()
                                            .size(18.0),
                                        );
                                        if let Some(away) = self.off_route() {
                                            ui.label(theme::label(
                                                &format!(
                                                    "{} {} {}",
                                                    lang.pick("du er", "you are"),
                                                    distance(away.round() as u32, lang),
                                                    lang.pick("unna", "away")
                                                ),
                                                palette.bad,
                                            ));
                                        } else if let Some(from) = self.departed() {
                                            ui.label(theme::label(
                                                &format!(
                                                    "{} {}",
                                                    lang.pick("etter", "after"),
                                                    self.name(lang, from)
                                                ),
                                                palette.ink_soft,
                                            ));
                                        }
                                    });
                                }
                                _ => {}
                            }
                            self.progress(ui, palette);
                        });
                        if let Some(picture) = shown {
                            let layout = egui::Layout::right_to_left(egui::Align::Center);
                            ui.with_layout(layout, |ui| {
                                emblem::show(ui, picture, EMBLEM, palette);
                            });
                        }
                    });
                });
            });
        (quit, area.response.rect)
    }

    /// Fortellingen om en hendelse eller severdighet under svaret: stedet,
    /// hva som skjedde eller hva den er kjent for, og en lenke til kilden.
    fn story_ui(&self, ui: &mut egui::Ui, lang: Lang, palette: &Palette, feature: u32) {
        let Some(story) = self.story(feature) else {
            return;
        };
        let soft = |text: String| egui::RichText::new(text).small().color(palette.ink_soft);
        // I «Finn» står stedet til en hendelse alt i meldingen over, så lenge
        // runden varer. En severdighet svares med navnet.
        let mut where_and_when = Vec::new();
        if matches!(self.session.config.mode, Mode::Name | Mode::Pin)
            || self.done.is_some()
            || !story.asks()
        {
            where_and_when.push(lang.text(&story.place).to_string());
        }
        if let Some(year) = story.year {
            where_and_when.push(year.to_string());
        }
        if story.precision == Precision::Rough {
            where_and_when.push(lang.pick("omtrentlig sted", "approximate spot").to_string());
        }
        if !where_and_when.is_empty() {
            ui.label(soft(where_and_when.join(" · ")));
        }
        ui.label(lang.text(&story.text));
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.label(soft(lang.pick("Kilde:", "Source:").to_string()));
            let name = egui::RichText::new(&story.source.name)
                .small()
                .underline()
                .color(palette.accent);
            ui.add(
                egui::Hyperlink::from_label_and_url(name, &story.source.url).open_in_new_tab(true),
            );
        });
    }

    /// Knappen over svarene som fører kameraet tilbake til forekomsten: et
    /// sikte på en flate uten kant.
    fn recenter(&self, ui: &egui::Ui, answers: Rect, lang: Lang, palette: &Palette) -> bool {
        egui::Area::new(egui::Id::unique("recenter"))
            .pivot(Align2::RIGHT_BOTTOM)
            .fixed_pos(pos2(answers.max.x, answers.min.y - 8.0))
            .show(ui.ctx(), |ui| {
                let (rect, response) =
                    ui.allocate_exact_size(vec2(theme::TOUCH, theme::TOUCH), Sense::click());
                let response = response.on_hover_text(lang.pick("Sentrer", "Center"));
                let ink = if response.hovered() {
                    palette.accent
                } else {
                    palette.ink
                };
                // Flaten holder siktet synlig over alle farger i kartet.
                let painter = ui.painter();
                painter.rect_filled(rect, theme::BUTTON_RADIUS, palette.card);
                let (center, stroke) = (rect.center(), Stroke::new(1.5, ink));
                painter.circle_stroke(center, 7.0, stroke);
                painter.circle_filled(center, 2.0, ink);
                for direction in [
                    vec2(1.0, 0.0),
                    vec2(-1.0, 0.0),
                    vec2(0.0, 1.0),
                    vec2(0.0, -1.0),
                ] {
                    painter.line_segment(
                        [center + direction * 7.0, center + direction * 11.0],
                        stroke,
                    );
                }
                response.clicked()
            })
            .inner
    }

    /// Knappen som bytter mellom 2D og 3D. Den står over svarene til venstre,
    /// rett overfor «Sentrer», og viser det kartet bytter til. Gir også hvor den
    /// står.
    fn switch_view(
        &self,
        ui: &egui::Ui,
        answers: Rect,
        shown: View,
        lang: Lang,
        palette: &Palette,
    ) -> (Rect, bool) {
        let (text, hint) = match shown {
            View::Raised => ("2D", lang.pick("Vis kartet flatt", "Show the map flat")),
            View::Flat => (
                "3D",
                lang.pick("Vis kartet med fjell", "Show the map with mountains"),
            ),
        };
        egui::Area::new(egui::Id::unique("view"))
            .pivot(Align2::LEFT_BOTTOM)
            .fixed_pos(pos2(answers.min.x, answers.min.y - 8.0))
            .fade_in(false)
            .show(ui.ctx(), |ui| {
                ui.multiply_opacity(self.cards());
                let (rect, response) =
                    ui.allocate_exact_size(vec2(theme::TOUCH, theme::TOUCH), Sense::click());
                let ink = if crate::hot(ui, &response) {
                    palette.accent
                } else {
                    palette.ink
                };
                let painter = ui.painter();
                painter.rect_filled(rect, theme::BUTTON_RADIUS, palette.card);
                painter.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    text,
                    FontId::proportional(14.0),
                    ink,
                );
                response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, hint));
                (rect, response.on_hover_text(hint).clicked())
            })
            .inner
    }

    /// Svarene nederst. Gir `true` når runden er ferdig, og hvor kortet står.
    fn answers(
        &mut self,
        ui: &egui::Ui,
        safe: Rect,
        lang: Lang,
        now: f64,
        palette: &Palette,
        gallery: &mut Gallery,
    ) -> (bool, Rect) {
        let mut finished = false;
        let toast_picture = self
            .toast_feature
            .and_then(|feature| self.picture(ui.ctx(), gallery, feature));
        let width = (safe.width() - 24.0).min(520.0);
        let mut action = None;
        let mut go_next = false;
        let mut leave = None;
        let inspected = self.inspected.filter(|_| self.done.is_some());
        let inspected_picture =
            inspected.and_then(|feature| self.picture(ui.ctx(), gallery, feature));
        let arrived = self.cards();
        let slide = (1.0 - arrived) * CARD_SLIDE;
        // Kortet rister etter et galt svar og hopper etter et riktig.
        let nudge = self.marks.nudge();
        let area = egui::Area::new(egui::Id::unique("answers"))
            .pivot(Align2::CENTER_BOTTOM)
            .fixed_pos(pos2(safe.center().x, safe.max.y - 12.0 + slide) + nudge)
            .fade_in(false)
            .show(ui.ctx(), |ui| {
                ui.multiply_opacity(arrived);
                theme::card(palette).show(ui, |ui| {
                    ui.set_width(width - 28.0);
                    if let Some((text, good)) = &self.toast {
                        let color = if *good { palette.good } else { palette.bad };
                        ui.horizontal(|ui| {
                            if let Some(picture) = toast_picture {
                                emblem::show(ui, picture, vec2(36.0, 22.0), palette);
                            }
                            ui.label(egui::RichText::new(text).color(color));
                        });
                    }
                    if let Some(feature) = inspected {
                        let (text, good) = self.verdict(lang, feature);
                        let color = match good {
                            Some(true) => palette.good,
                            Some(false) => palette.bad,
                            None => palette.ink_soft,
                        };
                        ui.horizontal(|ui| {
                            if let Some(picture) = inspected_picture {
                                emblem::show(ui, picture, vec2(36.0, 22.0), palette);
                            }
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 2.0;
                                ui.label(egui::RichText::new(self.name(lang, feature)).strong());
                                ui.label(egui::RichText::new(text).color(color));
                            });
                        });
                    } else if self.done.is_some() {
                        ui.label(
                            egui::RichText::new(lang.pick(
                                "Trykk på kartet for å se nærmere",
                                "Tap the map for a closer look",
                            ))
                            .color(palette.ink_soft),
                        );
                    }
                    let facts = match (&self.trivia, &self.previous) {
                        (Some((_, line)), _) => Some(line),
                        (None, previous) => previous.as_ref(),
                    };
                    if let Some(facts) = facts {
                        ui.label(egui::RichText::new(facts).small().color(palette.ink_soft));
                    }
                    if let Some(feature) = self.told {
                        self.story_ui(ui, lang, palette, feature);
                    }
                    match self.session.phase {
                        Phase::Asking => match self.session.config.mode {
                            Mode::Find => {
                                if self.toast.is_none() {
                                    ui.label(
                                        egui::RichText::new(
                                            lang.pick("Trykk på kartet", "Tap the map"),
                                        )
                                        .color(palette.ink_soft),
                                    );
                                }
                                if ui
                                    .button(lang.pick("Vis svaret", "Show the answer"))
                                    .clicked()
                                {
                                    action = Some(Action::Skip);
                                }
                            }
                            Mode::Pin => {
                                let hint = match self.pin {
                                    None => lang.pick(
                                        "Trykk der du tror det ligger",
                                        "Tap where you think it is",
                                    ),
                                    Some(_) => lang.pick(
                                        "Trykk et annet sted for å flytte nålen",
                                        "Tap somewhere else to move the pin",
                                    ),
                                };
                                ui.label(egui::RichText::new(hint).color(palette.ink_soft));
                                ui.horizontal(|ui| {
                                    let label = egui::RichText::new(
                                        lang.pick("Sett nålen", "Place the pin"),
                                    )
                                    .color(palette.on_accent);
                                    let place = egui::Button::new(label).fill(palette.accent);
                                    if ui.add_enabled(self.pin.is_some(), place).clicked()
                                        && let Some((at, _)) = self.pin
                                    {
                                        action = Some(Action::Pin(at));
                                    }
                                    if ui
                                        .button(lang.pick("Vis svaret", "Show the answer"))
                                        .clicked()
                                    {
                                        action = Some(Action::Skip);
                                    }
                                });
                            }
                            Mode::Name | Mode::Journey if self.typing => {
                                ui.horizontal(|ui| {
                                    let field = ui.add(
                                        egui::TextEdit::singleline(&mut self.text)
                                            .hint_text(lang.pick("Skriv navnet", "Type the name"))
                                            .desired_width(width - 150.0),
                                    );
                                    crate::note_text_field(ui.ctx(), field.rect);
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
                            Mode::Name | Mode::Journey => {
                                let options = self
                                    .session
                                    .question()
                                    .map(|q| q.options.clone())
                                    .unwrap_or_default();
                                // Titlene på hendelser er lange, så de står
                                // under hverandre.
                                let columns = if self.stories { 1 } else { 2 };
                                let button_width = match columns {
                                    1 => width - 28.0,
                                    _ => (width - 28.0 - 10.0) / 2.0,
                                };
                                egui::Grid::new("options")
                                    .num_columns(columns)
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
                                            if (index + 1) % columns == 0 {
                                                ui.end_row();
                                            }
                                        }
                                    });
                            }
                        },
                        Phase::Answered { .. } => {
                            // En fortelling på en reise går videre av seg
                            // selv, men den som har lest den, slipper å vente.
                            let waits = self.advance_at.is_none() || self.told.is_some();
                            if waits && !self.travelling() {
                                let button = egui::Button::new(lang.pick("Neste", "Next"))
                                    .min_size(vec2(width - 28.0, theme::TOUCH));
                                if ui.add(button).clicked() {
                                    go_next = true;
                                }
                            }
                        }
                        Phase::Finished => {
                            ui.add_space(2.0);
                            let accented = |text: &str| {
                                egui::Button::new(
                                    egui::RichText::new(text).color(palette.on_accent),
                                )
                                .fill(palette.accent)
                            };
                            let mistakes = self.mistakes().map(|drill| drill.features.len());
                            if let Some(count) = mistakes {
                                let text = match count {
                                    1 => lang
                                        .pick(
                                            "ØV PÅ DEN DU BOMMET PÅ",
                                            "PRACTICE THE ONE YOU MISSED",
                                        )
                                        .to_string(),
                                    _ => format!(
                                        "{} {count} {}",
                                        lang.pick("ØV PÅ DE", "PRACTICE THE"),
                                        lang.pick("DU BOMMET PÅ", "YOU MISSED")
                                    ),
                                };
                                let size = vec2(width - 28.0, theme::TOUCH);
                                if ui.add(accented(&text).min_size(size)).clicked() {
                                    leave = Some(self.onward());
                                }
                            }
                            ui.horizontal(|ui| {
                                let gap = ui.spacing().item_spacing.x;
                                let size = vec2((width - 28.0 - gap) / 2.0, theme::TOUCH);
                                let home = egui::Button::new(lang.pick("TIL START", "HOME"));
                                if ui.add(home.min_size(size)).clicked() {
                                    leave = Some(Outcome::Home);
                                }
                                let text = match self.more {
                                    true => lang.pick("ØV VIDERE", "KEEP PRACTICING"),
                                    false => lang.pick("SPILL IGJEN", "PLAY AGAIN"),
                                };
                                let button = match mistakes {
                                    Some(_) => egui::Button::new(text),
                                    None => accented(text),
                                };
                                if ui.add(button.min_size(size)).clicked() {
                                    leave = Some(match self.more {
                                        true => Outcome::More,
                                        false => Outcome::Again,
                                    });
                                }
                            });
                        }
                    }
                });
            });
        if self.leaving.is_none() {
            self.leaving = leave;
        }
        // En runde på vei ut tar ikke imot flere svar.
        if self.leaving.is_some() {
            return (false, area.response.rect);
        }
        if let Some(action) = action {
            finished |= self.act(action, lang, now);
        }
        if go_next {
            finished |= self.next(lang, now);
        }
        (finished, area.response.rect)
    }
}

/// Adressen en rute begynner eller slutter på. Den er firkantet, så den ikke
/// ligner et sted det kan spørres om. Målet er fylt.
fn address(painter: &egui::Painter, at: egui::Pos2, goal: bool, palette: &Palette) {
    let mark = Rect::from_center_size(at, vec2(11.0, 11.0));
    let fill = match goal {
        true => palette.ink,
        false => palette.card,
    };
    painter.rect_filled(mark.expand(1.5), 2.0, palette.card);
    painter.rect(
        mark,
        1.0,
        fill,
        Stroke::new(2.0, palette.ink),
        egui::StrokeKind::Inside,
    );
}

/// Reisen på et brett, hele, langs ruten det er laget for hvis det har en.
pub(crate) fn board_journey(
    pack: &Pack,
    board: usize,
    route: Option<&Route>,
    map: &LoadedMap,
) -> Option<Journey> {
    let line = route.map(|route| route.points.as_slice());
    Journey::for_board(pack, board, line, map)
}

/// Forekomsten kameraet går til når runden begynner eller fortsetter: den det
/// spørres om, når den er uthevet på kartet.
fn first_focus(session: &Session) -> Option<u32> {
    match (session.config.mode, session.config.clue) {
        (Mode::Name, Clue::Map) => session.question().map(|question| question.feature),
        _ => None,
    }
}

/// Et tall med én desimal under ti, og ellers et helt tall.
fn decimal(value: f64, lang: Lang) -> String {
    if value < 9.95 {
        let tenths = (value * 10.0).round() as u64;
        format!("{}{}{}", tenths / 10, lang.pick(",", "."), tenths % 10)
    } else {
        format!("{}", value.round() as u64)
    }
}

/// En avstand slik den leses: meter under én kilometer, én desimal under ti,
/// og ellers hele kilometer.
pub(crate) fn distance(meters: u32, lang: Lang) -> String {
    match meters {
        0..1000 => format!("{meters} m"),
        1000..9950 => {
            let tenths = (meters + 50) / 100;
            format!("{}{}{} km", tenths / 10, lang.pick(",", "."), tenths % 10)
        }
        _ => {
            let km = (meters + 500) / 1000;
            if km < 10_000 {
                format!("{km} km")
            } else {
                // Tusenskillet er et hardt mellomrom på norsk.
                let between = lang.pick("\u{a0}", ",");
                format!("{}{between}{:03} km", km / 1000, km % 1000)
            }
        }
    }
}

/// En nål med spissen i `tip`.
fn pin(painter: &egui::Painter, tip: egui::Pos2, color: egui::Color32, palette: &Palette) {
    const HEAD: f32 = 7.0;
    let head = tip - vec2(0.0, 16.0);
    let body = |grow: f32, fill: egui::Color32| {
        painter.add(egui::Shape::convex_polygon(
            vec![
                tip + vec2(0.0, grow * 1.6),
                head + vec2(-HEAD * 0.82 - grow, HEAD * 0.55),
                head + vec2(HEAD * 0.82 + grow, HEAD * 0.55),
            ],
            fill,
            Stroke::NONE,
        ));
        painter.circle_filled(head, HEAD + grow, fill);
    };
    // Kanten i kortfargen skiller nålen fra kartet under.
    body(1.5, palette.card);
    body(0.0, color);
    painter.circle_filled(head, 2.6, palette.card);
}

/// Teksten på en hovedstrek: navnet når breddegraden har et, og ellers
/// gradtallet med himmelretning.
fn grid_label(line: &graticule::Line, lang: Lang) -> Option<String> {
    if let Some(circle) = line.circle {
        let name = match circle {
            Circle::Arctic => lang.pick("Polarsirkelen", "Arctic Circle"),
            Circle::Cancer => lang.pick("Krepsens vendekrets", "Tropic of Cancer"),
            Circle::Equator => lang.pick("Ekvator", "Equator"),
            Circle::Capricorn => lang.pick("Steinbukkens vendekrets", "Tropic of Capricorn"),
            Circle::Antarctic => lang.pick("Sørlige polarsirkel", "Antarctic Circle"),
        };
        return Some(name.to_uppercase());
    }
    let [degrees, minutes, seconds] = graticule::parts(line.degrees)?;
    let mut text = format!("{degrees}°");
    if minutes > 0 || seconds > 0 {
        text += &format!("{minutes:02}′");
    }
    if seconds > 0 {
        text += &format!("{seconds:02}″");
    }
    // Nullmeridianen og datolinjen ligger verken øst eller vest.
    let whole =
        [degrees, minutes, seconds] == [0, 0, 0] || [degrees, minutes, seconds] == [180, 0, 0];
    text += match (line.axis, line.degrees > 0.0) {
        (Axis::Meridian, _) if whole => "",
        (Axis::Meridian, true) => lang.pick("Ø", "E"),
        (Axis::Meridian, false) => lang.pick("V", "W"),
        (Axis::Parallel, true) => "N",
        (Axis::Parallel, false) => "S",
    };
    Some(text)
}

/// Et gradtall som er plassert.
struct GridLabel {
    at: egui::Pos2,
    galley: Arc<egui::Galley>,
    /// Hvor tydelig det er, fra 0 til 1.
    ink: f32,
}

/// Det rendereren sist lastet opp, som numre fra [`next_upload`].
#[derive(Clone, Default)]
struct Uploaded {
    /// Høydene som ligger på skjermkortet. De holdes i live her, så adressen
    /// ikke kan brukes om igjen av andre høyder.
    heights: Option<Arc<Heights>>,
    sea: Option<Arc<Sea>>,
    map: u64,
    colors: u64,
    outline: u64,
    terrain: u64,
    terrain_colors: u64,
}

struct MapCallback {
    camera: Camera,
    /// Hvor langt kartet er kommet i å samle seg.
    gathering: Gathering,
    /// Midten av brikken hver enhet hører til.
    pieces: Arc<Vec<Option<[f32; 2]>>>,
    map: Arc<LoadedMap>,
    terrain: Option<Arc<LoadedTerrain>>,
    heights: Option<Arc<Heights>>,
    near: Near,
    shading: Shading,
    sea: Option<Arc<Sea>>,
    sea_style: SeaStyle,
    fade: Arc<Fade>,
    /// Flaten hver enhet hører til. Grenser tegnes bare mellom ulike flater.
    group_of_unit: Arc<Vec<u32>>,
    /// Flatene som hører til brettet. Grenser utenfor dem tones ned.
    area_in_board: Arc<Vec<bool>>,
    /// Strekfargene ligger i geometrien, så paletten følger kartet.
    palette: &'static Palette,
    /// Enhetene er naturflater og får strandlinje mot landet rundt.
    shore: bool,
    map_upload: u64,
    colors: Arc<Vec<[u8; 4]>>,
    /// Fargene før den siste endringen, og endringen hver enhet følger.
    colors_before: Arc<Vec<[u8; 4]>>,
    colors_follow: Arc<Vec<u8>>,
    colors_upload: u64,
    /// Hvor langt fargeendringene er kommet.
    floods: [Flood; FLOODS],
    glint: Glint,
    /// Ringene rundt forekomsten som er uthevet, og hvordan de tegnes.
    outline: Arc<Vec<Ring>>,
    outline_upload: u64,
    outline_style: OutlineStyle,
    terrain_colors: Arc<Vec<[u8; 4]>>,
    terrain_colors_upload: u64,
    /// Lagene som er slått på, for veiene og jernbanen som vises. Fargene
    /// deres ligger i geometrien, som grensenes.
    lines: Layers,
    terrain_upload: u64,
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
        let uploaded = resources.get::<Uploaded>().cloned().unwrap_or_default();
        let new_heights = self.heights.as_ref().filter(|heights| {
            let last = uploaded.heights.as_ref();
            !last.is_some_and(|last| Arc::ptr_eq(last, heights))
        });
        let new_sea = self.sea.as_ref().filter(|sea| {
            let last = uploaded.sea.as_ref();
            !last.is_some_and(|last| Arc::ptr_eq(last, sea))
        });
        resources.insert(Uploaded {
            heights: new_heights.cloned().or(uploaded.heights),
            sea: new_sea.cloned().or(uploaded.sea),
            map: self.map_upload,
            colors: self.colors_upload,
            outline: self.outline_upload,
            terrain: self.terrain_upload,
            terrain_colors: self.terrain_colors_upload,
        });
        let Some(renderer) = resources.get_mut::<MapRenderer>() else {
            return Vec::new();
        };
        if let Some(heights) = new_heights {
            renderer.set_heights(device, queue, Some((heights, &self.map.projection)));
        }
        if self.heights.is_some() {
            renderer.set_near(device, queue, &self.near);
        }
        renderer.set_shading(self.shading);
        if new_sea.is_some() {
            renderer.set_sea(device, queue, new_sea.map(Arc::as_ref));
        }
        // Et kart uten dybder skal ikke få havet til det forrige.
        renderer.set_sea_style(match self.sea {
            Some(_) => self.sea_style,
            None => SeaStyle::NONE,
        });
        let new_map = uploaded.map != self.map_upload;
        if new_map {
            let group = |unit: u32| self.group_of_unit.get(unit as usize).copied();
            let in_board = |unit| {
                group(unit)
                    .and_then(|area| self.area_in_board.get(area as usize))
                    .is_some_and(|&in_board| in_board)
            };
            let piece = |unit: u32| self.pieces.get(unit as usize).copied().flatten();
            renderer.set_map(device, queue, &self.map, piece, |sides| {
                theme::line_style(self.palette, sides, group, in_board, self.shore)
            });
            // Rendereren deles av rundene, så et kart uten terrenglag må
            // fjerne dem forrige kart hadde.
            renderer.set_terrain(device, queue, self.terrain.as_deref());
            renderer.set_fade(device, queue, Some(&self.fade));
            // Lysningen etter runden faller bare på brettet.
            renderer.set_lit((0..self.group_of_unit.len() as u32).map(in_board).collect());
        }
        if new_map || uploaded.colors != self.colors_upload {
            renderer.set_color_change(
                queue,
                &self.colors,
                &self.colors_before,
                &self.colors_follow,
            );
        }
        // Et nytt kart har ikke omrisset fra det forrige.
        if new_map || uploaded.outline != self.outline_upload {
            renderer.set_outline(device, &self.outline);
        }
        renderer.set_floods(self.floods);
        renderer.set_glint(self.glint);
        renderer.set_outline_style(self.outline_style);
        if new_map || uploaded.terrain_colors != self.terrain_colors_upload {
            renderer.set_terrain_colors(queue, &self.terrain_colors);
        }
        if new_map || uploaded.terrain != self.terrain_upload {
            // Et kart uten veier fjerner dem forrige kart hadde.
            renderer.set_roads(
                device,
                self.terrain.as_deref(),
                |class| theme::road_style(self.palette, self.lines, class),
                theme::road_thinning(&self.map),
                theme::RAIL_TIES,
            );
        }
        renderer.set_gathering(self.gathering);
        renderer.set_camera(queue, &self.camera, screen.pixels_per_point);
        let size = self
            .camera
            .viewport
            .map(|side| (side * screen.pixels_per_point).round() as u32);
        // Gjennomsiktig bakgrunn, så rutenettet under synes.
        renderer.render_resolved(device, encoder, size, [0.0; 4]);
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

#[cfg(test)]
mod tests {
    use super::*;

    /// En runde på brettet med jernbanelinjene.
    fn railway_lines() -> Game {
        use crate::emblem::tests::folder;
        let packs = folder("packs", |bytes| Pack::decode(bytes).unwrap());
        let (pack, board) = packs
            .into_iter()
            .find_map(|pack| {
                let board = pack
                    .boards
                    .iter()
                    .position(|board| pack.levels[board.level as usize].lines)?;
                Some((pack, board))
            })
            .expect("ingen pakke har et brett med streker");
        let config = SessionConfig {
            board,
            mode: Mode::Find,
            clue: Clue::Map,
            count: None,
            seed: 1,
            choices: 4,
            strict_spelling: false,
            drill: None,
        };
        Game::new(
            0,
            Arc::new(pack),
            Ground::default(),
            config,
            false,
            &Gallery::new(vec![]),
            Along::default(),
        )
        .unwrap()
    }

    /// Hele fylket har farge på brettet med stedene i det, og ingen andre
    /// kommuner har det.
    #[test]
    fn a_board_of_places_colors_every_municipality_in_the_county() {
        use crate::emblem::tests::folder;
        let packs = folder("packs", |bytes| Pack::decode(bytes).unwrap());
        let find = |pack: &Pack| pack.boards.iter().position(|b| b.id == "steder-i-15");
        let (board, pack) = packs
            .into_iter()
            .find_map(|pack| Some((find(&pack)?, pack)))
            .unwrap();
        let config = SessionConfig {
            board,
            mode: Mode::Find,
            clue: Clue::Map,
            count: None,
            seed: 1,
            choices: 4,
            strict_spelling: false,
            drill: None,
        };
        let gallery = Gallery::new(vec![]);
        let along = Along::default();
        let game = Game::new(
            0,
            Arc::new(pack),
            Ground::default(),
            config,
            false,
            &gallery,
            along,
        )
        .unwrap();
        for (unit, &on) in game.pack.levels[0]
            .features
            .iter()
            .zip(game.area_in_board.iter())
        {
            assert_eq!(on, unit.code.starts_with("15"), "{}", unit.names.nb);
        }
    }

    /// Kommunene veien går gjennom har farge på brettet med stedene langs den,
    /// også når ingen av stoppene ligger i dem.
    #[test]
    fn a_road_colors_every_municipality_it_goes_through() {
        use crate::emblem::tests::folder;
        let packs: Vec<Arc<Pack>> = folder("packs", |bytes| Pack::decode(bytes).unwrap())
            .into_iter()
            .map(Arc::new)
            .collect();
        let mut planner = crate::route::Planner::new(&packs, None, &[]).unwrap();
        let mut pack = Pack::clone(&packs[planner.pack]);
        let level = pack.levels.iter().find(|l| l.id == crate::PLACE_LEVEL);
        let places = &level.unwrap().features;
        let code = |name: &str| {
            let mut towns = places.iter().filter(|place| crate::is_town(place));
            let town = towns.find(|place| place.names.nb == name);
            town.unwrap().code.clone()
        };
        let key = crate::route::Key::Places(code("Oslo"), code("Lillehammer"));
        planner.choose_key(&pack, &key, &[]);
        let route = planner.plan.as_ref().unwrap().route.clone();
        let boards = planner.boards(&pack);
        let [through, stops] = &boards[..] else {
            panic!("ruten har brett med kommuner og med steder");
        };
        let map = LoadedMap::from_pack(&pack, stops.map as usize).unwrap();
        let anchors = &pack.maps[stops.map as usize].anchors[stops.level as usize];
        let has_stop = |unit: u32| {
            let mut stops = stops.features.iter();
            stops.any(|&stop| map.unit_at(anchors[stop as usize]) == Some(unit))
        };
        assert!(through.features.iter().any(|&unit| !has_stop(unit)));

        let through = through.features.clone();
        pack.boards.push(stops.clone());
        let config = SessionConfig {
            board: pack.boards.len() - 1,
            mode: Mode::Find,
            clue: Clue::Map,
            count: None,
            seed: 1,
            choices: 4,
            strict_spelling: false,
            drill: None,
        };
        let along = Along {
            route: Some(route),
            live: None,
        };
        let gallery = Gallery::new(vec![]);
        let game = Game::new(
            0,
            Arc::new(pack),
            Ground::default(),
            config,
            false,
            &gallery,
            along,
        )
        .unwrap();
        for unit in through {
            let name = &game.pack.levels[0].features[unit as usize].names.nb;
            assert!(game.area_in_board[unit as usize], "{name}");
        }
        let colored = game.area_in_board.iter().filter(|&&on| on).count();
        assert!(colored < 20, "{colored} kommuner har farge");
    }

    #[test]
    fn a_tap_on_a_line_picks_it_and_a_tap_beside_every_line_picks_nothing() {
        let game = railway_lines();
        assert!(game.lines.is_some() && !game.points);
        let camera = game.board_camera([390.0, 844.0]);
        let board = &game.pack.boards[game.session.config.board];
        for &feature in &board.features {
            // Etikettpunktet står på streken, og en kort bane har ringen sin der.
            let on = camera.map_to_screen(game.anchor(feature));
            assert_eq!(game.pick(&camera, on), Some(feature));
            // Streken er så stor som den er lang, også uten flate.
            assert!(game.feature_size[feature as usize] > 5_000.0);
        }
        // Ute i havet er det langt til alle.
        let [min_x, min_y, ..] = game.board_bounds;
        let sea = camera.map_to_screen([min_x, min_y]);
        assert_eq!(game.pick(&camera, sea), None);
        // Flatene bak har fargen sin hele runden, og ingen av dem er svaret.
        assert!(game.outline_of(board.features[0]).is_empty());
        assert_eq!(game.flood_source(0), None);
    }

    /// Et trykk på en kommune i 3D treffer den, både når hele brettet vises og
    /// på nært hold der kartet lener seg mest.
    #[test]
    fn a_tap_on_a_raised_map_picks_the_municipality_that_is_seen_there() {
        use crate::emblem::tests::folder;
        use kart_core::terrain::Terrain;
        let packs = folder("packs", |bytes| Pack::decode(bytes).unwrap());
        let pack = packs
            .into_iter()
            .find(|pack| pack.meta.dataset == "norge")
            .unwrap();
        let heights = folder("terrain", |bytes| Terrain::decode(bytes).unwrap())
            .iter()
            .find_map(|terrain| {
                let region = terrain.region_for("norge", "norge")?;
                Heights::from_map(region.heights.as_ref()?)
            })
            .map(Arc::new);
        assert!(heights.is_some());
        let pack = Arc::new(pack);
        let boards = pack.boards.iter().enumerate();
        let boards: Vec<usize> = boards
            .filter(|(_, board)| board.id.starts_with("kommuner-i-"))
            .map(|(index, _)| index)
            .collect();
        let (mut tapped, mut hidden) = (0, 0);
        for board in boards {
            let config = SessionConfig {
                board,
                mode: Mode::Find,
                clue: Clue::Map,
                count: None,
                seed: 1,
                choices: 4,
                strict_spelling: false,
                drill: None,
            };
            let ground = Ground {
                heights: heights.clone(),
                ..Default::default()
            };
            let (gallery, along) = (Gallery::new(vec![]), Along::default());
            let mut game =
                Game::new(0, pack.clone(), ground, config, false, &gallery, along).unwrap();
            let flat = game.board_camera([390.0, 844.0]);
            assert_eq!(flat.tilt(), 0.0);
            game.raised = Some(1.0);
            let whole = game.board_camera([390.0, 844.0]);
            for &feature in &pack.boards[board].features {
                let anchor = game.anchor(feature);
                let near = Camera {
                    center: anchor,
                    scale: whole.scale * 6.0,
                    ..whole
                };
                assert!(near.tilt() > 0.5);
                for camera in [whole, near] {
                    let heights = heights.as_deref().unwrap();
                    game.near.follow(heights, &camera, usize::MAX);
                    let at = game.ground(&camera).map_to_screen(anchor);
                    let inside = (0.0..=390.0).contains(&at[0]) && (0.0..=844.0).contains(&at[1]);
                    assert!(inside, "{} er utenfor", game.name(Lang::Nb, feature));
                    tapped += 1;
                    // Et sted bak en rygg er skjult, og da er det ryggen
                    // spilleren trykker på.
                    hidden += usize::from(game.pick(&camera, at) != Some(feature));
                }
            }
        }
        assert!(tapped > 600);
        assert!(hidden * 100 <= tapped, "{hidden} av {tapped} trykk bommet");
    }

    #[test]
    fn short_times_get_one_decimal() {
        assert_eq!(decimal(6.54, Lang::Nb), "6,5");
        assert_eq!(decimal(0.04, Lang::En), "0.0");
        assert_eq!(decimal(9.96, Lang::Nb), "10");
        assert_eq!(decimal(42.4, Lang::En), "42");
    }

    #[test]
    fn distances_read_as_meters_then_tenths_then_whole_kilometers() {
        let read = |meters| distance(meters, Lang::Nb);
        assert_eq!(read(0), "0 m");
        assert_eq!(read(999), "999 m");
        assert_eq!(read(1000), "1,0 km");
        assert_eq!(read(9949), "9,9 km");
        assert_eq!(read(9950), "10 km");
        assert_eq!(read(291_400), "291 km");
        assert_eq!(read(12_345_678), "12\u{a0}346 km");
        assert_eq!(distance(2_340, Lang::En), "2.3 km");
        assert_eq!(distance(12_345_678, Lang::En), "12,346 km");
    }
}
