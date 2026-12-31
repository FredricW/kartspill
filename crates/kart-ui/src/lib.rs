//! Skjermer og komponenter. Kjenner egui, men ikke eframe eller plattformen.

mod brand;
mod emblem;
mod flood;
mod game;
mod glide;
mod home;
mod icon;
mod live;
mod marks;
mod minimap;
mod motion;
mod online;
mod power;
mod practice;
mod route;
mod sheet;
pub mod text;
pub mod theme;
mod touch;
mod trivia;
mod unfinished;

use std::collections::BTreeMap;
use std::sync::Arc;

use egui::vec2;
use kart_core::emblem::Emblems;
use kart_core::game::{Clue, Mode, SessionConfig};
use kart_core::heights::Heights;
use kart_core::journey::{Journey, Locator};
use kart_core::map::LoadedMap;
use kart_core::pack::{Pack, Section};
use kart_core::practice::{Drill, Progress, Set};
use kart_core::sea::Sea;
use kart_core::terrain::{LayerKind, LoadedTerrain, RoadClass, Terrain};
use serde::{Deserialize, Serialize};

pub use brand::{NAME, app_icon};
pub use kart_render::MapRenderer;
use motion::Entrance;
pub use online::Request;
use online::SavedRoute;
use power::Filtered;
use route::Key;
pub use route::{PLACE_LEVEL, SUGGESTED, is_town};
use sheet::Way;
use text::Lang;
use theme::{Appearance, Palette};
use unfinished::Unfinished;

/// Det som huskes mellom øktene.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub lang: Lang,
    pub appearance: Appearance,
    /// Antall spørsmål per runde. 0 betyr alle.
    pub count: usize,
    /// Skriv svaret i stedet for å velge blant fire.
    pub typing: bool,
    /// Brettene som sist ble spilt, nyeste først.
    pub recent: Vec<Recent>,
    /// Terrenglagene som tegnes oppå kartet.
    pub layers: Layers,
    /// Om kartet vises i 2D eller 3D.
    pub view: View,
    /// Kodene til stedene den siste ruten gikk mellom.
    pub route: Option<(String, String)>,
    /// Navnet på den siste ruten når den gikk mellom adresser.
    pub saved_route: Option<String>,
    /// Rutene som er hentet fra nettet, nyeste først.
    #[serde(deserialize_with = "online::lenient")]
    pub saved_routes: Vec<SavedRoute>,
    /// Den minste effekten kraftbrettene spør om, i kilowatt. 0 betyr alle.
    pub least_power: u32,
    /// Beste resultat per brett og modus: riktige på første forsøk og antall
    /// spørsmål, eller poengene i «Plasser» og det meste de kunne vært.
    pub best: BTreeMap<String, (usize, usize)>,
    /// Hvor godt spilleren kan hvert sted. Se [`kart_core::practice`].
    pub progress: Progress,
    /// Runden spilleren gikk ut av før den var ferdig.
    #[serde(deserialize_with = "unfinished::lenient")]
    pub unfinished: Option<Unfinished>,
    /// «Bruk posisjonen min» fra før «Underveis» ble en egen modus. Leses
    /// bare, se [`Settings::upgrade`].
    #[serde(rename = "live", skip_serializing)]
    was_live: bool,
}

impl Settings {
    /// Valget gjaldt alle reiser, så reisene som er husket ble «Underveis».
    fn upgrade(&mut self) {
        if std::mem::take(&mut self.was_live) {
            for recent in &mut self.recent {
                recent.live |= recent.mode == Mode::Journey;
            }
        }
    }
}

/// Et brett som nylig er spilt. Brettet huskes på datasettet og id-en, så
/// det finnes igjen når kartpakkene byttes ut.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recent {
    pub dataset: String,
    pub board: String,
    pub mode: Mode,
    /// Om runden spurte med flagg eller våpen.
    #[serde(default)]
    pub clue: Clue,
    /// Om reisen fulgte den virkelige posisjonen.
    #[serde(default)]
    pub live: bool,
}

/// Så mange brett forsiden husker.
const RECENT: usize = 3;

/// Hvordan kartet vises. Et kart uten høyder vises alltid flatt.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum View {
    /// 3D: fjellene får lys og skygge, og kartet lener seg bakover og hever
    /// dem når spilleren går nærmere.
    #[default]
    Raised,
    /// 2D: kartet ses rett ovenfra, med høydene i noen få trinn.
    Flat,
}

impl View {
    pub fn other(self) -> Self {
        match self {
            Self::Raised => Self::Flat,
            Self::Flat => Self::Raised,
        }
    }
}

/// Hvilke terrenglag som er slått på. Et lag vises på kartene som har det.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Layers {
    pub elevation: bool,
    /// Isbreene er det meste av landet der de finnes, så de er på til vanlig.
    pub ice: bool,
    pub forest: bool,
    pub urban: bool,
    /// Innsjøene. Brett som spør om innsjøer viser dem ikke, for der er de
    /// flatene spilleren skal finne.
    pub lakes: bool,
    pub rivers: bool,
    pub roads: Roads,
    /// Jernbanen. Brett som spør om stasjoner viser den uansett.
    pub rails: bool,
    /// Kraftnettet. Brett som spør om kraftverk viser det uansett.
    pub power: bool,
}

impl Default for Layers {
    fn default() -> Self {
        Self {
            elevation: true,
            ice: true,
            forest: false,
            urban: false,
            lakes: true,
            rivers: true,
            roads: Roads::default(),
            rails: false,
            power: false,
        }
    }
}

impl Layers {
    /// Om strekene i en klasse vises: veiene etter [`Roads`], og elvene,
    /// jernbanen og kraftnettet hver for seg.
    pub fn shows(self, class: RoadClass) -> bool {
        match class {
            RoadClass::Rail => self.rails,
            RoadClass::Power => self.power,
            RoadClass::River => self.rivers,
            class => self.roads.shows(class),
        }
    }

    /// Lagene et brett tegnes med. Et brett som spør om stasjoner viser
    /// alltid jernbanen, for stasjonene ligger langs den, og et brett som
    /// spør om kraftverk viser kraftnettet. Et brett som spør om innsjøer
    /// viser dem ikke som terreng: laget ville dekket flatene det spørres om,
    /// og vist innsjøer det ikke spørres om.
    pub fn on_board(self, pack: &Pack, board: usize) -> Self {
        let asks_about_lakes = pack
            .boards
            .get(board)
            .is_some_and(|board| home::Theme::of(pack, board) == Some(home::Theme::Lakes));
        Self {
            lakes: self.lakes && !asks_about_lakes,
            rails: self.rails || asks_about(pack, board, STATION_LEVEL),
            power: self.power || asks_about(pack, board, PLANT_LEVEL),
            ..self
        }
    }
}

/// Hvilke veier kartet viser. Hovedveiene er nok til å kjenne seg igjen, og
/// lar kartet være enkelt.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Roads {
    Off,
    #[default]
    Main,
    All,
}

impl Roads {
    /// Om veiene i en klasse vises. Elvene, jernbanen og kraftnettet er ingen
    /// vei.
    pub fn shows(self, class: RoadClass) -> bool {
        match (self, class) {
            (Self::Off, _) | (_, RoadClass::Rail | RoadClass::Power | RoadClass::River) => false,
            (Self::Main, class) => class == RoadClass::Main,
            (Self::All, _) => true,
        }
    }
}

/// Hvor tekstfeltene står denne framen, i eguis punkter.
///
/// Safari på iOS åpner bare tastaturet når et felt får fokus mens fingeren
/// slipper skjermen. egui gir fokus først i neste frame, så nettsiden må
/// selv vite om et trykk traff et tekstfelt. Se `platforms/web/index.html`.
#[derive(Clone, Default)]
pub struct TextFields(pub Vec<egui::Rect>);

/// Melder fra om et tekstfelt som er tegnet denne framen.
pub(crate) fn note_text_field(ctx: &egui::Context, rect: egui::Rect) {
    ctx.data_mut(|data| {
        data.get_temp_mut_or_default::<TextFields>(egui::Id::NULL)
            .0
            .push(rect);
    });
}

/// Om pekeren sist var en finger.
#[derive(Clone, Copy, Default)]
struct Touching(bool);

/// Husker om det siste som rørte skjermen var en finger eller en mus.
/// Plattformen sender pekerhendelser for begge, men berøringshendelser bare
/// for fingre.
fn note_pointer(ctx: &egui::Context) {
    let touching = ctx.input(|input| {
        let events = &input.raw.events;
        let touch = events
            .iter()
            .any(|event| matches!(event, egui::Event::Touch { .. }));
        let mouse = events.iter().any(|event| {
            matches!(
                event,
                egui::Event::PointerMoved(_) | egui::Event::PointerButton { .. }
            )
        });
        match (touch, mouse) {
            (true, _) => Some(true),
            (false, true) => Some(false),
            (false, false) => None,
        }
    });
    if let Some(touching) = touching {
        ctx.data_mut(|data| data.insert_temp(egui::Id::NULL, Touching(touching)));
    }
}

/// Om noe som kan trykkes skal løftes fram: det har fokus, eller musen er
/// over det.
///
/// En finger holder ikke over noe. Når den løftes etter rulling, står pekeren
/// igjen der den slapp et øyeblikk, og det som ligger under skal ikke blinke.
pub(crate) fn hot(ui: &egui::Ui, response: &egui::Response) -> bool {
    let touching = ui
        .data(|data| data.get_temp::<Touching>(egui::Id::NULL))
        .is_some_and(|touching| touching.0);
    response.has_focus() || (response.hovered() && !touching)
}

enum Screen {
    Home,
    /// Brettene i ett tema.
    Theme(home::Theme),
    /// Det som bør repeteres i dag.
    Practice,
    Settings,
    /// Runden venter på kartet sitt.
    Fetching(Round),
    /// En reise med den virkelige posisjonen venter på å vite hvor
    /// spilleren er.
    Locating(Box<live::Locating>),
    Game(Box<game::Game>),
}

/// Siden en runde ble valgt på, og som den går tilbake til.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Origin {
    Home,
    Theme(home::Theme),
    Practice,
}

/// Det som skal skje når skjermen som står nå har svunnet hen.
enum Pending {
    Show(Screen),
    Start(Round),
    /// Den halvferdige runden skal fortsette.
    Resume,
}

/// En runde som skal begynne: kartpakke, brett, modus og hva spilleren får
/// se.
#[derive(Clone)]
struct Round {
    pack: usize,
    board: usize,
    mode: Mode,
    clue: Clue,
    /// Satt når runden bare spør om noen av stedene på brettet.
    drill: Option<Arc<Drill>>,
    /// Reisen følger den virkelige posisjonen.
    live: bool,
    /// Sekundene runden har ventet på kartet sitt.
    waited: f32,
    /// Runden er den halvferdige i [`Settings::unfinished`], og ikke en ny.
    resumed: bool,
    /// Den minste effekten i kilowatt når brettet spilles en gang til. Ellers
    /// gjelder den spilleren har valgt.
    least: Option<u32>,
}

impl Round {
    fn new(pack: usize, board: usize, way: Way, clue: Clue) -> Self {
        Self {
            pack,
            board,
            mode: way.mode(),
            clue,
            drill: None,
            live: way == Way::Live,
            waited: 0.0,
            resumed: false,
            least: None,
        }
    }

    /// Runden på skjermen en gang til.
    fn again(game: &game::Game) -> Self {
        let (pack, config) = game.round();
        let way = Way::of(config.mode, game.is_live());
        Self {
            least: Some(game.least_power),
            ..Self::new(pack, config.board, way, config.clue)
        }
    }

    fn drill(self, drill: Option<Arc<Drill>>) -> Self {
        Self { drill, ..self }
    }
}

/// En av datafilene appen fikk da den startet: nummeret filen har blant
/// dem av samme slag, i rekkefølgen appen fikk dem.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum File {
    Pack(usize),
    Terrain(usize),
    Emblems(usize),
}

/// En datafil som har kommet etter at appen startet. Se [`App::await_data`].
pub enum Data {
    Pack(Pack),
    Terrain(Terrain),
    Emblems(Emblems),
}

/// Hva appen venter på av data. Tomt når alt er bygd inn.
#[derive(Default)]
struct Awaited {
    /// Filene som fortsatt bare er kataloger, per slag.
    packs: Vec<bool>,
    terrain: Vec<bool>,
    emblems: Vec<bool>,
    /// Filene som ikke kom.
    failed: Vec<File>,
    /// Spilleren vil prøve på nytt.
    retry: bool,
}

/// Så mange bilder tegnes før åpningen begynner. De første bruker tid på
/// skrift og skjermkort, og åpningen skal ikke gå mens de står.
const WARM_FRAMES: u8 = 3;

pub struct App {
    packs: Vec<Arc<Pack>>,
    awaited: Awaited,
    terrain: Vec<Terrain>,
    /// Høydene under kartet som sist ble spilt, og hvilket kart det var. Det
    /// tar tid å pakke dem ut, og neste runde er ofte på det samme.
    heights: Option<(String, Arc<Heights>, Option<Arc<Sea>>)>,
    gallery: emblem::Gallery,
    pub settings: Settings,
    screen: Screen,
    rounds_started: u64,
    themed: bool,
    /// Brettet arket med modusene er åpent for.
    sheet: Option<sheet::Sheet>,
    /// Siden spilleren kom fra, og går tilbake til når runden avbrytes.
    came_from: Origin,
    /// Dagen i dag, som et løpenummer. Se [`App::set_day`].
    day: u32,
    /// Rundene som bør øves på i dag. Se [`App::plan_practice`].
    sets: Vec<Set>,
    /// Ruteplanleggeren lages første gang veisiden vises.
    planner: Option<route::Planner>,
    planner_tried: bool,
    /// Plattformen kan hente adresser og ruter. Se [`App::offer_online`].
    online: bool,
    /// Åpningen, til den er ferdig.
    opening: Option<brand::Opening>,
    /// Bildene som er tegnet, opp til [`WARM_FRAMES`].
    frames: u8,
    /// Åpningen ble hoppet over med et trykk, og fingeren er ikke løftet.
    /// Forsiden tar ikke imot trykket.
    skipping: bool,
    /// Sekunder siden skjermen som står nå begynte å komme fram.
    shown: f32,
    /// Skjermen er på vei ut: det som kommer etter, og sekundene som er gått.
    leaving: Option<(Pending, f32)>,
    /// Posisjonen til enheten.
    device: live::Device,
    /// Spilleren har svart, og det er ikke lagret ennå.
    unsaved: bool,
}

impl App {
    /// `saved` er det [`App::save`] ga sist, hvis noe.
    pub fn new(
        packs: Vec<Pack>,
        terrain: Vec<Terrain>,
        emblems: Vec<Emblems>,
        saved: Option<&str>,
    ) -> Self {
        let mut settings: Settings = saved
            .and_then(|text| serde_json::from_str(text).ok())
            .unwrap_or_default();
        settings.upgrade();
        if saved.is_none() {
            settings.count = 10;
        }
        Self {
            packs: packs.into_iter().map(Arc::new).collect(),
            awaited: Awaited::default(),
            terrain,
            heights: None,
            gallery: emblem::Gallery::new(emblems),
            settings,
            screen: Screen::Home,
            rounds_started: 0,
            themed: false,
            sheet: None,
            came_from: Origin::Home,
            day: 0,
            sets: Vec::new(),
            planner: None,
            planner_tried: false,
            online: false,
            opening: Some(brand::Opening::default()),
            frames: 0,
            skipping: false,
            shown: 0.0,
            leaving: None,
            device: live::Device::default(),
            unsaved: false,
        }
    }

    /// Plattformen kan gi posisjonen til enheten. Da kan banene og
    /// veiene spilles «Underveis».
    pub fn offer_position(&mut self) {
        self.device.offered = true;
    }

    /// En ny posisjon fra enheten: lengde- og breddegrad, og hvor nøyaktig
    /// den er i meter.
    pub fn set_position(&mut self, lon: f64, lat: f64, accuracy: f32) {
        let number = self.device.last.map_or(1, |last| last.number + 1);
        self.device.last = Some(live::Position {
            geo: [lon, lat],
            accuracy,
            number,
        });
        self.device.denied = false;
    }

    /// Plattformen fikk ikke posisjonen, fordi spilleren sa nei eller
    /// enheten ikke kan.
    pub fn position_failed(&mut self) {
        self.device.denied = true;
    }

    /// Plattformen kan hente fra nettet når spilleren ber om en adresse eller
    /// en rute. Da kan veitemaet gå mellom adresser. Resten av spillet bruker
    /// det ikke.
    pub fn offer_online(&mut self) {
        self.online = true;
    }

    /// Det plattformen skal hente nå. Det er bare noe når spilleren nettopp
    /// har bedt om det.
    pub fn take_request(&mut self) -> Option<Request> {
        self.planner.as_mut()?.take_request()
    }

    /// Svaret på en forespørsel, uansett hvilken status det kom med, eller
    /// `None` når det ikke kom noe. En rute lagres med en gang.
    pub fn answer(&mut self, id: u64, answer: Option<&str>) {
        let planner = self.planner.as_mut();
        let Some(route) = planner.and_then(|planner| planner.answer(id, answer)) else {
            return;
        };
        let routes = &mut self.settings.saved_routes;
        routes.retain(|other| other.id != route.id);
        routes.insert(0, route);
        self.unsaved = true;
    }

    /// Glemmer en lagret rute, og det som er husket om den.
    fn forget_route(&mut self, id: &str) {
        let settings = &mut self.settings;
        settings.saved_routes.retain(|route| route.id != id);
        let on_it = |saved: &Option<String>| saved.as_deref() == Some(id);
        if on_it(&settings.saved_route) {
            settings.saved_route = None;
        }
        if let Some(round) = &settings.unfinished
            && on_it(&round.saved_route)
        {
            settings.unfinished = None;
        }
        let board = format!("vei-egen-{id}-");
        settings.best.retain(|key, _| !key.contains(&board));
        self.unsaved = true;
    }

    /// Appen trenger posisjonen nå. Plattformen bør bare følge den da, så
    /// batteriet spares.
    pub fn wants_position(&self) -> bool {
        match &self.screen {
            Screen::Locating(_) => true,
            Screen::Game(game) => game.is_live(),
            _ => false,
        }
    }

    /// Skjermen skal ikke låse seg nå. Det gjelder like lenge som appen følger
    /// posisjonen, for da ser spilleren på skjermen underveis på reisen.
    pub fn wants_awake(&self) -> bool {
        self.wants_position()
    }

    /// Sier at appen bare har fått katalogene: filene uten geometri og
    /// bilder. Menyene virker med dem. Resten kommer med [`App::deliver`], og
    /// en runde venter til kartet dens har kommet.
    pub fn await_data(&mut self) {
        self.awaited = Awaited {
            packs: vec![true; self.packs.len()],
            terrain: vec![true; self.terrain.len()],
            emblems: vec![true; self.gallery.files().len()],
            failed: Vec::new(),
            retry: false,
        };
    }

    /// Om appen fortsatt bare har katalogen til filen.
    fn awaits(&self, file: File) -> bool {
        let (awaited, index) = match file {
            File::Pack(index) => (&self.awaited.packs, index),
            File::Terrain(index) => (&self.awaited.terrain, index),
            File::Emblems(index) => (&self.awaited.emblems, index),
        };
        awaited.get(index).is_some_and(|wait| *wait)
    }

    /// Bytter en katalog med hele filen.
    pub fn deliver(&mut self, file: File, data: Data) {
        if !self.awaits(file) {
            return;
        }
        match (file, data) {
            (File::Pack(index), Data::Pack(pack)) => {
                self.packs[index] = Arc::new(pack);
                self.awaited.packs[index] = false;
            }
            (File::Terrain(index), Data::Terrain(terrain)) => {
                self.terrain[index] = terrain;
                self.awaited.terrain[index] = false;
            }
            (File::Emblems(index), Data::Emblems(emblems)) => {
                self.gallery.replace(index, emblems);
                self.awaited.emblems[index] = false;
            }
            _ => return,
        }
        self.awaited.failed.retain(|failed| *failed != file);
    }

    /// Sier at en fil ikke kom. En runde som venter på den, tilbyr et nytt
    /// forsøk.
    pub fn data_failed(&mut self, file: File) {
        if !self.awaited.failed.contains(&file) {
            self.awaited.failed.push(file);
        }
    }

    /// Om spilleren har bedt om et nytt forsøk siden sist det ble spurt.
    /// Da skal alle filene som ikke kom, hentes igjen.
    pub fn take_retry(&mut self) -> bool {
        let retry = std::mem::take(&mut self.awaited.retry);
        if retry {
            self.awaited.failed.clear();
        }
        retry
    }

    /// Om de første bildene fortsatt tegnes, så åpningen ikke har begynt.
    pub fn warming(&self) -> bool {
        self.frames < WARM_FRAMES
    }

    /// Lar åpningen fortsette der en lasteside slapp merket. `shown` er
    /// sekundene lastesiden viste det, og `turn` hvor langt kloden er dreid.
    pub fn carry_opening(&mut self, shown: f32, turn: f32) {
        if let Some(opening) = &mut self.opening {
            *opening = brand::Opening::carried(shown, turn);
        }
    }

    /// Filene en runde på brettet trenger, og som ikke har kommet.
    fn missing(&self, pack: usize, board: usize) -> Vec<File> {
        let mut files = vec![File::Pack(pack)];
        let pack = &self.packs[pack];
        let map = pack
            .boards
            .get(board)
            .and_then(|board| pack.maps.get(board.map as usize));
        if let Some(map) = map {
            let fits =
                |terrain: &Terrain| terrain.region_for(&pack.meta.dataset, &map.id).is_some();
            let terrain = self.terrain.iter().enumerate();
            files.extend(
                terrain
                    .filter(|(_, terrain)| fits(terrain))
                    .map(|(index, _)| File::Terrain(index)),
            );
        }
        files.extend(
            self.gallery
                .files_for(&pack.meta.dataset)
                .map(File::Emblems),
        );
        files.retain(|file| self.awaits(*file));
        files
    }

    /// Om alt en runde på brettet trenger, har kommet.
    fn ready(&self, pack: usize, board: usize) -> bool {
        self.missing(pack, board).is_empty()
    }

    /// Om en fil runden venter på, ikke kom.
    fn stuck(&self, pack: usize, board: usize) -> bool {
        let missing = self.missing(pack, board);
        self.awaited
            .failed
            .iter()
            .any(|file| missing.contains(file))
    }

    /// Skjermen en runde som ikke ble noe av, går tilbake til.
    fn back(&self) -> Screen {
        match self.came_from {
            Origin::Theme(theme) => Screen::Theme(theme),
            Origin::Practice => Screen::Practice,
            Origin::Home => Screen::Home,
        }
    }

    pub fn save(&self) -> String {
        serde_json::to_string(&self.settings).unwrap_or_default()
    }

    /// Om noe bør lagres med en gang, siden sist det ble spurt. Plattformen
    /// lagrer ellers bare av og til, og en app på mobil kan bli lukket når som
    /// helst.
    pub fn take_unsaved(&mut self) -> bool {
        std::mem::take(&mut self.unsaved)
    }

    /// Husker hvor langt runden er kommet, og resultatet når den er ferdig.
    /// `saved` sier om runden er den som alt er lagret. En annen runde mister
    /// ikke plassen før spilleren har svart på et spørsmål i den nye.
    fn note_progress(&mut self, progress: game::Progress, saved: bool) {
        match progress {
            game::Progress::Unfinished {
                mut round,
                answered,
            } => {
                if !saved && !answered && self.settings.unfinished.is_some() {
                    return;
                }
                // Et veibrett må legges på nytt når runden skal fortsette.
                let on_route = round
                    .pack(self.packs.iter().map(Arc::as_ref))
                    .map(|pack| &self.packs[pack])
                    .and_then(|pack| Some(&pack.boards[round.board(pack)?]))
                    .is_some_and(|board| board.section == Section::Route);
                if let Some(key) = self.laid_route().filter(|_| on_route) {
                    (round.route, round.saved_route) = key.remember();
                }
                self.settings.unfinished = Some(*round);
            }
            // Svarene er notert, og resten kommer igjen på øvingssiden.
            game::Progress::Drill => {}
            game::Progress::Complete {
                summary,
                live,
                least_power,
            } => {
                let config = &summary.config;
                // Noen få steder er ikke et resultat for hele brettet.
                if config.drill.is_none() {
                    let way = Way::of(config.mode, live);
                    let pack = &self.packs[summary.pack];
                    let key = best_key(pack, config.board, way, config.clue, least_power);
                    let (score, most) = summary.score();
                    let best = self.settings.best.entry(key).or_insert((0, most));
                    if most >= best.1 && score >= best.0 || most > best.1 {
                        *best = (score, most);
                    }
                }
                self.plan_practice();
                if self.came_from == Origin::Practice
                    && !self.sets.is_empty()
                    && let Screen::Game(game) = &mut self.screen
                {
                    game.offer_more();
                }
                if saved {
                    self.settings.unfinished = None;
                }
            }
        }
        self.unsaved = true;
    }

    /// Bakgrunnen før noe er tegnet.
    pub fn clear_color(&self, dark: bool) -> [f32; 4] {
        let palette = if dark { &theme::DARK } else { &theme::LIGHT };
        palette.bg.to_normalized_gamma_f32()
    }

    /// Fortsetter den halvferdige runden, når kartet dens har kommet. Lar den
    /// seg ikke fortsette, glemmes den. `live` er reisen som er igjen, når
    /// runden følger den virkelige posisjonen og appen har funnet den.
    fn resume(&mut self, live: Option<Journey>) {
        let Some(saved) = self.settings.unfinished.clone() else {
            self.screen = Screen::Home;
            return;
        };
        if self.try_resume(saved, live).is_none() {
            self.settings.unfinished = None;
            self.unsaved = true;
            self.restore_route();
            self.screen = Screen::Home;
        }
    }

    fn try_resume(&mut self, mut saved: Unfinished, live: Option<Journey>) -> Option<()> {
        let pack = saved.pack(self.packs.iter().map(Arc::as_ref))?;
        let way = saved.way();
        let round = |board| Round {
            resumed: true,
            ..Round::new(pack, board, way, saved.session.clue)
        };
        if let Some(route) = &saved.key() {
            if self.awaits(File::Pack(pack)) {
                // Ruten kan ikke legges før veinettet er her, så brettet
                // finnes ikke ennå. Det er pakken runden venter på.
                self.wait_for(round(usize::MAX));
                return Some(());
            }
            self.plan_route(route);
        }
        let board = saved.board(&self.packs[pack])?;
        if !self.ready(pack, board) {
            self.wait_for(round(board));
            return Some(());
        }
        let route = self.route_for(pack, board);
        match &live {
            Some(rest) => saved.pass_to(rest),
            None if way == Way::Live => {
                // Spilleren kan ha kommet langt siden runden ble lukket.
                if !self.device.offered {
                    return None;
                }
                let whole = self.whole_journey(pack, board, route.as_deref())?;
                let journey = saved.journey(&self.packs[pack], board, whole)?;
                let answered = saved.session.outcomes.len();
                // En posisjon fra før runden ble lukket, er for gammel.
                self.device.last = None;
                self.locate(round(board), Locator::onward(journey, answered));
                return Some(());
            }
            None => {}
        }
        let ground = self.ground_for(pack, board);
        let mut game = game::Game::new(
            pack,
            // Grensen kan være flyttet siden runden begynte.
            self.narrowed(pack, board, saved.least_power)?,
            ground,
            saved.session.config(board),
            saved.typing,
            &self.gallery,
            game::Along { route, live },
        )?
        .resume(&saved)?;
        if let Some(position) = self.device.last {
            game.set_position(position.geo);
        }
        self.remember(pack, board, way, saved.session.clue);
        self.screen = Screen::Game(Box::new(game));
        Some(())
    }

    /// Reisen på hele brettet, hvis det har en.
    fn whole_journey(
        &self,
        pack: usize,
        board: usize,
        route: Option<&kart_core::route::Route>,
    ) -> Option<Journey> {
        let pack = &self.packs[pack];
        let map = LoadedMap::from_pack(pack, pack.boards[board].map as usize)?;
        game::board_journey(pack, board, route, &map)
    }

    /// Lar runden vente til appen vet hvor på reisen spilleren er.
    fn locate(&mut self, round: Round, locator: Locator) {
        let pack = &self.packs[round.pack];
        let board = &pack.boards[round.board];
        let name = self.settings.lang.name(&board.name);
        // «Oslo–Bergen: steder» blir «Oslo–Bergen», og «Stasjoner på
        // Bergensbanen» blir «Bergensbanen».
        let name = name.split(": ").next().unwrap_or(name);
        let name = name.rsplit(" på ").next().unwrap_or(name).to_string();
        let projection = pack.maps[board.map as usize].projection;
        let locating = live::Locating::new(round, name, locator, projection);
        self.screen = Screen::Locating(Box::new(locating));
    }

    /// Lar runden vente på filene sine.
    fn wait_for(&mut self, round: Round) {
        // Et nytt trykk er et nytt forsøk.
        self.awaited.retry |= !self.awaited.failed.is_empty();
        self.screen = Screen::Fetching(round);
    }

    /// Ruten et brett er laget for, når det er et veibrett.
    fn route_for(&self, pack: usize, board: usize) -> Option<Arc<kart_core::route::Route>> {
        self.planner
            .as_ref()
            .and_then(|planner| planner.plan.as_ref())
            .filter(|_| self.packs[pack].boards[board].section == Section::Route)
            .map(|plan| plan.route.clone())
    }

    fn start(&mut self, round: Round, now: f64) {
        let Round {
            pack, board, mode, ..
        } = round;
        if !self.ready(pack, board) {
            self.wait_for(round);
            return;
        }
        let mode = playable(&self.packs[pack], board, mode);
        let route = self.route_for(pack, board);
        // En reise med den virkelige posisjonen begynner der spilleren er.
        if mode == Mode::Journey
            && round.live
            && self.device.offered
            && let Some(journey) = self.whole_journey(pack, board, route.as_deref())
        {
            self.locate(Round { mode, ..round }, Locator::new(journey));
            return;
        }
        self.launch(Round { mode, ..round }, route, None, now);
    }

    /// Lager runden og går til spillskjermen. `live` er reisen herfra når
    /// runden følger den virkelige posisjonen.
    fn launch(
        &mut self,
        round: Round,
        route: Option<Arc<kart_core::route::Route>>,
        live: Option<Journey>,
        now: f64,
    ) {
        let Round {
            pack,
            board,
            mode,
            clue,
            drill,
            ..
        } = round;
        let way = Way::of(mode, live.is_some());
        self.rounds_started += 1;
        let config = SessionConfig {
            board,
            mode,
            clue,
            count: (self.settings.count > 0).then_some(self.settings.count),
            // Klokken og en teller gir en ny rekkefølge hver runde.
            seed: now.to_bits() ^ self.rounds_started.wrapping_mul(0x9e37_79b9),
            choices: 4,
            strict_spelling: false,
            drill,
        };
        let ground = self.ground_for(pack, board);
        // Filteret snevrer inn brettet i en kopi av pakken. Da gjelder det
        // prikkene, svarene, utsnittet og plassen på brettet med en gang.
        let least = round.least.unwrap_or_else(|| {
            let least = self.least_on(pack, board);
            match &config.drill {
                // Det som skal øves på, er med selv om grensen er flyttet.
                Some(drill) => power::reaching(&self.packs[pack], board, least, drill),
                None => least,
            }
        });
        let Some(played) = self.narrowed(pack, board, least) else {
            self.screen = self.back();
            return;
        };
        if config.drill.is_none() {
            self.remember(pack, board, way, clue);
        }
        if let Some(mut game) = game::Game::new(
            pack,
            played,
            ground,
            config,
            self.settings.typing,
            &self.gallery,
            game::Along { route, live },
        ) {
            game.least_power = least;
            if let Some(position) = self.device.last {
                game.set_position(position.geo);
            }
            self.screen = Screen::Game(Box::new(game));
        } else if matches!(self.screen, Screen::Fetching(_) | Screen::Locating(_)) {
            // Kartet kom, men runden lot seg ikke lage. Da er det ingenting
            // mer å vente på.
            self.screen = self.back();
        }
    }

    /// Hva filteret for kraftverk gjør med et brett.
    fn filtered(&self, pack: usize, board: usize) -> Filtered {
        power::filter(&self.packs[pack], board, self.settings.least_power)
    }

    /// Grensen som snevrer inn et brett, i kilowatt, eller 0 når brettet er
    /// helt.
    fn least_on(&self, pack: usize, board: usize) -> u32 {
        match self.filtered(pack, board) {
            Filtered::Whole => 0,
            Filtered::Part(_) | Filtered::TooFew => self.settings.least_power,
        }
    }

    /// Pakken med brettet snevret inn til kraftverkene på minst `least`
    /// kilowatt. Gir `None` når det er for få av dem til en runde.
    fn narrowed(&self, pack: usize, board: usize, least: u32) -> Option<Arc<Pack>> {
        let mut played = self.packs[pack].clone();
        match power::filter(&played, board, least) {
            Filtered::Whole => {}
            Filtered::Part(kept) => Arc::make_mut(&mut played).boards[board].features = kept,
            Filtered::TooFew => return None,
        }
        Some(played)
    }

    /// Legger brettet først blant de sist spilte. Veibrettene lages på nytt
    /// for hver rute og huskes ikke.
    fn remember(&mut self, pack: usize, board: usize, way: Way, clue: Clue) {
        let pack = &self.packs[pack];
        let board = &pack.boards[board];
        if board.section == Section::Route {
            return;
        }
        let recent = Recent {
            dataset: pack.meta.dataset.clone(),
            board: board.id.clone(),
            mode: way.mode(),
            clue,
            live: way == Way::Live,
        };
        let list = &mut self.settings.recent;
        list.retain(|other| {
            (&other.dataset, &other.board, other.clue)
                != (&recent.dataset, &recent.board, recent.clue)
        });
        list.insert(0, recent);
        list.truncate(RECENT);
    }

    /// Terrenglagene og høydene til kartet et brett spilles på, pakket ut.
    /// De lastes selv om alt er slått av, for spilleren kan bytte til 3D på
    /// kartet.
    fn ground_for(&mut self, pack: usize, board: usize) -> game::Ground {
        let pack = &self.packs[pack];
        let region = pack
            .boards
            .get(board)
            .and_then(|board| pack.maps.get(board.map as usize))
            .and_then(|map| {
                let mut terrain = self.terrain.iter();
                terrain.find_map(|terrain| terrain.region_for(&pack.meta.dataset, &map.id))
            });
        let Some(region) = region else {
            return game::Ground::default();
        };
        let key = region.maps.join(" ");
        if self.heights.as_ref().is_none_or(|(of, ..)| *of != key) {
            let heights = region.heights.as_ref().and_then(Heights::from_map);
            let sea = region.depths.as_ref().and_then(Sea::from_map);
            self.heights = heights.map(|heights| (key, Arc::new(heights), sea.map(Arc::new)));
        }
        let (heights, sea) = match &self.heights {
            Some((_, heights, sea)) => (Some(heights.clone()), sea.clone()),
            None => (None, None),
        };
        game::Ground {
            terrain: LoadedTerrain::from_region(region).map(Arc::new),
            heights,
            sea,
        }
    }

    /// Feltene for fra og til på veisiden. Brettene for ruten legges i pakken
    /// med veinettet, så de vises og spilles som alle andre brett.
    /// Gir `true` når spilleren vil velge modus for ruten.
    fn route_panel(&mut self, ui: &mut egui::Ui, lang: Lang, palette: &Palette) -> bool {
        let mut changed = false;
        // Veinettet ligger i kartpakken, som kan være på vei.
        let roads = |pack: &Arc<Pack>| pack.maps.iter().any(|map| map.roads.is_some());
        if let Some(pack) = self.packs.iter().position(roads)
            && self.awaits(File::Pack(pack))
        {
            if self.awaited.failed.contains(&File::Pack(pack)) {
                let text = lang.pick(
                    "Fikk ikke hentet veinettet. Sjekk nettet og prøv igjen.",
                    "Could not fetch the road network. Check your connection and try again.",
                );
                ui.label(egui::RichText::new(text).color(palette.ink_soft));
                self.awaited.retry |= ui.button(lang.pick("PRØV IGJEN", "TRY AGAIN")).clicked();
            } else {
                ui.label(theme::label(
                    lang.pick("Henter veinettet …", "Fetching the road network …"),
                    palette.ink_soft,
                ));
            }
            return false;
        }
        if !self.planner_tried {
            self.planner_tried = true;
            self.planner = route::Planner::new(
                &self.packs,
                self.chosen_route().as_ref(),
                &self.settings.saved_routes,
            );
            changed = true;
        }
        let Some(planner) = &mut self.planner else {
            ui.label(theme::label(
                lang.pick("Ingen kart har veinett", "No map has a road network"),
                palette.ink_soft,
            ));
            return false;
        };
        let pack = self.packs[planner.pack].clone();
        let saved = &self.settings.saved_routes;
        let outcome = planner.ui(ui, &pack, saved, self.online, lang, palette);
        changed |= outcome.changed;
        if let Some(id) = &outcome.forget {
            self.forget_route(id);
        }
        if changed {
            self.lay_route();
            if let Some(route) = self.laid_route() {
                self.choose_route(route);
            }
        }
        outcome.play
    }

    /// Ruten som er lagt.
    fn laid_route(&self) -> Option<Key> {
        let plan = self.planner.as_ref()?.plan.as_ref()?;
        Some(plan.key.clone())
    }

    /// Ruten spilleren sist valgte på veisiden.
    fn chosen_route(&self) -> Option<Key> {
        Key::remembered(&self.settings.route, &self.settings.saved_route)
    }

    fn choose_route(&mut self, route: Key) {
        (self.settings.route, self.settings.saved_route) = route.remember();
    }

    /// Legger tilbake ruten spilleren valgte på veisiden, når en halvferdig
    /// runde har brukt en annen.
    fn restore_route(&mut self) {
        if let (Some(laid), Some(chosen)) = (self.laid_route(), self.chosen_route())
            && laid != chosen
        {
            self.plan_route(&chosen);
        }
    }

    /// Legger ruten mellom to steder, uten at den blir den spilleren har
    /// valgt på veisiden.
    fn plan_route(&mut self, route: &Key) {
        self.planner_tried = true;
        let saved = &self.settings.saved_routes;
        match &mut self.planner {
            Some(planner) => {
                let pack = self.packs[planner.pack].clone();
                planner.choose_key(&pack, route, saved);
            }
            None => self.planner = route::Planner::new(&self.packs, Some(route), saved),
        }
        self.lay_route();
    }

    /// Legger brettene for ruten i pakken med veinettet, i stedet for dem som
    /// var der.
    fn lay_route(&mut self) {
        let Some(planner) = &self.planner else {
            return;
        };
        let mut pack = (*self.packs[planner.pack]).clone();
        pack.boards.retain(|board| board.section != Section::Route);
        let boards = planner.boards(&pack);
        pack.boards.extend(boards);
        self.packs[planner.pack] = Arc::new(pack);
    }

    /// Flytter klokkene til åpningen og skjermbyttet ett bilde fram, og sier
    /// til sidene hvor de står.
    fn animate(&mut self, ctx: &egui::Context) {
        let dt = motion::dt(ctx);
        let (pressed, down) = ctx.input(|input| {
            let key = input
                .events
                .iter()
                .any(|event| matches!(event, egui::Event::Key { pressed: true, .. }));
            (input.pointer.any_pressed() || key, input.pointer.any_down())
        });
        if let Some(opening) = &mut self.opening {
            if self.frames >= WARM_FRAMES {
                let skip = pressed && !opening.revealing();
                self.skipping |= skip;
                opening.advance(dt, skip);
            } else {
                self.frames += 1;
            }
            if opening.done() {
                self.opening = None;
            }
        }
        self.skipping &= down;
        let hidden = self.opening.is_some_and(|opening| !opening.revealing());
        if !hidden {
            self.shown += dt;
        }
        let screen = ctx.content_rect();
        let entrance = Entrance {
            shown: self.shown,
            left: match &self.leaving {
                Some((_, gone)) => 1.0 - motion::smooth(0.0, motion::OUT, *gone),
                None => 1.0,
            },
            locked: hidden || self.skipping,
            top: screen.top(),
            height: screen.height(),
        };
        entrance.publish(ctx);
        if self.opening.is_some() || entrance.moving() {
            ctx.request_repaint();
        }
    }

    /// Øvingsrunden med dette nummeret blant dem som er klare i dag.
    fn practice_round(&mut self, index: usize) -> Option<Pending> {
        let set = self.sets.get(index)?.clone();
        self.came_from = Origin::Practice;
        let way = Way::of(set.mode, false);
        let round = Round::new(set.pack, set.board, way, set.clue);
        Some(Pending::Start(round.drill(Some(set.drill))))
    }

    /// Bytter skjerm med en gang.
    fn go(&mut self, pending: Pending, now: f64) {
        self.shown = 0.0;
        self.plan_practice();
        match pending {
            Pending::Show(screen) => {
                self.restore_route();
                self.screen = screen;
            }
            Pending::Start(round) => self.start(round, now),
            Pending::Resume => self.resume(None),
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        if !self.themed {
            theme::install(ui.ctx());
            theme::set_appearance(ui.ctx(), self.settings.appearance);
            self.themed = true;
        }
        ui.data_mut(|data| data.insert_temp(egui::Id::NULL, TextFields::default()));
        note_pointer(ui.ctx());
        self.animate(ui.ctx());
        let lang = self.settings.lang;
        let now = ui.input(|i| i.time);
        let mut next: Option<Pending> = None;
        // Spillskjermen går ut selv, så det som kommer etter den byttes inn
        // med en gang.
        let mut after_game: Option<Pending> = None;
        let mut progress = None;
        // Runden på skjermen er den som er lagret.
        let mut saved = false;

        match &mut self.screen {
            Screen::Home => match self.home(ui) {
                Some(Choice::Play(round)) => {
                    self.came_from = Origin::Home;
                    next = Some(Pending::Start(round));
                }
                Some(Choice::Resume) => {
                    self.came_from = Origin::Home;
                    next = Some(Pending::Resume);
                }
                Some(Choice::Settings) => next = Some(Pending::Show(Screen::Settings)),
                Some(Choice::Open(theme)) => next = Some(Pending::Show(Screen::Theme(theme))),
                Some(Choice::OpenPractice) => next = Some(Pending::Show(Screen::Practice)),
                Some(Choice::Practice(_) | Choice::Back) | None => {}
            },
            Screen::Practice => match self.practice_page(ui) {
                Some(Choice::Practice(index)) => next = self.practice_round(index),
                Some(Choice::Back) => next = Some(Pending::Show(Screen::Home)),
                _ => {}
            },
            Screen::Theme(theme) => {
                let theme = *theme;
                match self.theme_page(ui, theme) {
                    Some(Choice::Play(round)) => {
                        self.came_from = Origin::Theme(theme);
                        next = Some(Pending::Start(round));
                    }
                    Some(Choice::Back) => next = Some(Pending::Show(Screen::Home)),
                    _ => {}
                }
            }
            Screen::Settings => {
                if self.settings_page(ui) {
                    next = Some(Pending::Show(Screen::Home));
                }
            }
            Screen::Fetching(round) => {
                let round = round.clone();
                // Når det ikke gikk, står kloden stille.
                if !self.stuck(round.pack, round.board)
                    && let Screen::Fetching(round) = &mut self.screen
                {
                    round.waited += motion::dt(ui.ctx());
                }
                if self.ready(round.pack, round.board) {
                    // Spillskjermen kommer fram selv.
                    after_game = Some(match round.resumed {
                        true => Pending::Resume,
                        false => Pending::Start(round),
                    });
                } else if self.fetching_page(ui, round) {
                    next = Some(Pending::Show(self.back()));
                }
            }
            Screen::Locating(locating) => {
                let dt = motion::dt(ui.ctx());
                match locating.ui(ui, &self.device, lang, dt) {
                    live::Step::Wait => {}
                    live::Step::Cancel => next = Some(Pending::Show(self.back())),
                    live::Step::Ready(journey) => {
                        let round = locating.round.clone();
                        if round.resumed {
                            self.resume(Some(journey));
                        } else {
                            let route = self.route_for(round.pack, round.board);
                            self.launch(round, route, Some(journey), now);
                        }
                        ui.ctx().request_repaint();
                    }
                }
            }
            Screen::Game(game) => {
                if let Some(position) = self.device.last
                    && position.accuracy <= live::WORST_ACCURACY
                {
                    game.set_position(position.geo);
                }
                let settings = &mut self.settings;
                let before = settings.view;
                let outcome = game.ui(
                    ui,
                    lang,
                    settings.layers,
                    &mut settings.view,
                    &mut self.gallery,
                );
                self.unsaved |= settings.view != before;
                // Svarene noteres når de gis, så en avbrutt runde også teller.
                game.record(&mut self.settings.progress, self.day);
                progress = game.take_progress(lang, now);
                // Tiden går også mens spilleren tenker.
                if let Some(round) = &mut self.settings.unfinished
                    && game.is_saved_as(round)
                {
                    saved = true;
                    round.seconds = game.seconds(now);
                    self.unsaved |= matches!(outcome, game::Outcome::Quit);
                }
                match outcome {
                    game::Outcome::Playing => {}
                    game::Outcome::Quit => {
                        after_game = Some(Pending::Show(self.back()));
                    }
                    game::Outcome::Again => {
                        let drill = game.round().1.drill.clone();
                        after_game = Some(Pending::Start(Round::again(game).drill(drill)));
                    }
                    game::Outcome::Retry(drill) => {
                        let drill = Some(Arc::new(drill));
                        after_game = Some(Pending::Start(Round::again(game).drill(drill)));
                    }
                    game::Outcome::More => {
                        after_game = self
                            .practice_round(0)
                            .or(Some(Pending::Show(Screen::Practice)));
                    }
                    game::Outcome::Home => after_game = Some(Pending::Show(Screen::Home)),
                }
            }
        }

        if let Some(progress) = progress {
            self.note_progress(progress, saved);
        }
        if let Some(pending) = after_game {
            self.leaving = None;
            self.go(pending, now);
            ui.ctx().request_repaint();
            return;
        }
        // Et valg som gjøres mens skjermen alt er på vei ut, teller ikke.
        if self.leaving.is_none() {
            self.leaving = next.map(|pending| (pending, 0.0));
            if self.leaving.is_some()
                && let Some(sheet) = &mut self.sheet
            {
                sheet.slide.leave();
            }
        }
        if let Some((_, gone)) = &mut self.leaving {
            *gone += motion::dt(ui.ctx());
            // Arket glir helt ned før skjermen under byttes.
            if *gone >= motion::OUT
                && self.sheet.is_none()
                && let Some((pending, _)) = self.leaving.take()
            {
                self.go(pending, now);
            }
            ui.ctx().request_repaint();
        }
    }

    /// Siden som står mens en runde venter på kartet sitt: merket som
    /// dreier, og en vei tilbake. Gir `true` når spilleren avbryter.
    fn fetching_page(&mut self, ui: &mut egui::Ui, round: Round) -> bool {
        let palette = theme::palette(ui.ctx());
        let lang = self.settings.lang;
        let full = ui.max_rect();
        ui.painter().rect_filled(full, 0.0, palette.bg);
        let safe = ui.ctx().content_rect().intersect(full);
        let width = (safe.width() - 32.0).min(320.0);
        let radius = (safe.width().min(safe.height()) * 0.12).clamp(32.0, 56.0);
        let top = safe.center().y - radius - safe.height() * 0.1;
        let rect = egui::Rect::from_min_max(
            egui::pos2(safe.center().x - width / 2.0, top),
            egui::pos2(safe.center().x + width / 2.0, safe.max.y - 8.0),
        );
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
        Entrance::of(ui.ctx()).apply(&mut child, rect.top());
        let failed = self.stuck(round.pack, round.board);
        let mut cancel = false;
        child.vertical_centered(|ui| {
            let (mark, _) =
                ui.allocate_exact_size(vec2(2.0 * radius, 2.0 * radius), egui::Sense::hover());
            brand::waiting(ui.painter(), mark.center(), radius, palette, round.waited);
            ui.add_space(20.0);
            if failed {
                let text = lang.pick(
                    "Fikk ikke hentet kartet. Sjekk nettet og prøv igjen.",
                    "Could not fetch the map. Check your connection and try again.",
                );
                ui.label(egui::RichText::new(text).color(palette.ink_soft));
            } else {
                let text = lang.pick("Henter kartet …", "Fetching the map …");
                ui.label(theme::label(text, palette.ink_soft));
            }
            ui.add_space(16.0);
            let size = vec2(ui.available_width(), theme::TOUCH + 4.0);
            if failed
                && ui
                    .add(
                        egui::Button::new(
                            egui::RichText::new(lang.pick("PRØV IGJEN", "TRY AGAIN"))
                                .color(palette.on_accent),
                        )
                        .fill(palette.accent)
                        .min_size(size),
                    )
                    .clicked()
            {
                self.awaited.retry = true;
            }
            cancel = ui
                .add(egui::Button::new(lang.pick("AVBRYT", "CANCEL")).min_size(size))
                .clicked();
        });
        cancel |= ui.input(|input| input.key_pressed(egui::Key::Escape));
        if !failed {
            ui.ctx().request_repaint();
        }
        cancel
    }

    /// «Bare Norge» når bare noen av settene med terrenglag har et lag som
    /// `has` kjenner igjen, og `None` når alle eller ingen har det.
    fn only_in(&self, has: impl Fn(&Terrain) -> bool, lang: Lang) -> Option<String> {
        let (with, without): (Vec<_>, Vec<_>) =
            self.terrain.iter().partition(|terrain| has(terrain));
        if with.is_empty() || without.is_empty() {
            return None;
        }
        let names: Vec<String> = with
            .iter()
            .map(|terrain| lang.name(&terrain.name).to_string())
            .collect();
        Some(format!(
            "{} {}",
            lang.pick("Bare", "Only"),
            list(&names, lang.pick("og", "and"))
        ))
    }

    /// Innstillingene. Gir `true` når spilleren vil tilbake til start.
    fn settings_page(&mut self, ui: &mut egui::Ui) -> bool {
        let lang = self.settings.lang;
        let palette = theme::palette(ui.ctx());
        let mut back = ui.input(|i| i.key_pressed(egui::Key::Escape));
        let mut column = Column::new(ui, palette, "settings");
        column.head(ui, |ui| {
            let title = lang.pick("Innstillinger", "Settings");
            back |= home::head(ui, palette, lang, None, title);
        });
        column.scroll(ui, |ui| {
            if self.terrain.iter().any(Terrain::has_heights) {
                ui.label(theme::label(lang.pick("Kart", "Map"), palette.ink_soft));
                theme::card(palette).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let views = [(View::Raised, "3D"), (View::Flat, "2D")];
                    let name = lang.pick("Visning", "View");
                    if let Some(view) = choice(ui, palette, name, self.settings.view, &views) {
                        self.settings.view = view;
                    }
                    let about = lang.pick(
                        "I 3D har fjellene lys og skygge, og kartet lener seg bakover når du går nærmere. Du kan også bytte på kartet.",
                        "In 3D the mountains have light and shadow, and the map leans back as you zoom in. You can also switch on the map.",
                    );
                    ui.label(egui::RichText::new(about).small().color(palette.ink_soft));
                });
                ui.add_space(4.0);
            }
            ui.label(theme::label(
                lang.pick("Kartlag", "Map layers"),
                palette.ink_soft,
            ));
            theme::card(palette).show(ui, |ui| {
                ui.set_width(ui.available_width());
                // Høydelagene ligger oppå hverandre, så prøven viser tre trinn.
                let [r, g, b, a] = palette.relief;
                let relief: Vec<[u8; 4]> = (1..=3)
                    .map(|steps| {
                        let clear = (1.0 - a as f32 / 255.0).powi(steps);
                        [r, g, b, ((1.0 - clear) * 255.0).round() as u8]
                    })
                    .collect();
                // Trinnene står i dataene, så teksten følger dem.
                let mut steps = vec![
                    lang.pick(
                        "Fjell og daler i noen få trinn, når kartet vises i 2D",
                        "Mountains and valleys in a few steps, when the map is shown in 2D",
                    )
                    .to_string(),
                ];
                steps.extend(self.terrain.iter().map(|terrain| {
                    let heights: Vec<String> = terrain
                        .elevation_steps()
                        .iter()
                        .map(u16::to_string)
                        .collect();
                    format!(
                        "{}: {} m",
                        lang.name(&terrain.name),
                        list(&heights, lang.pick("og", "and"))
                    )
                }));
                let has_ice = |terrain: &Terrain| terrain.has(LayerKind::Ice);
                let ice = self
                    .only_in(has_ice, lang)
                    .unwrap_or_else(|| lang.pick("Der landet er dekket av is", "Where ice covers the land").to_string());
                let has_forest = |terrain: &Terrain| terrain.has(LayerKind::Forest);
                let forest = self.only_in(has_forest, lang).unwrap_or_else(|| {
                    lang.pick("Der det vokser skog", "Where forest grows")
                        .to_string()
                });
                let urban = lang
                    .pick(
                        "Tettbebyggelse og storbyer",
                        "Built-up areas and large cities",
                    )
                    .to_string();
                let has_lakes = |terrain: &Terrain| terrain.has(LayerKind::Lake);
                let lakes = self.only_in(has_lakes, lang).unwrap_or_else(|| {
                    lang.pick(
                        "Vises ikke når brettet spør om innsjøer",
                        "Hidden when the board asks about lakes",
                    )
                    .to_string()
                });
                let rivers = self.only_in(Terrain::has_rivers, lang).unwrap_or_else(|| {
                    lang.pick("De største elvene", "The largest rivers")
                        .to_string()
                });
                let layers = &mut self.settings.layers;
                let rows = [
                    (
                        &mut layers.elevation,
                        relief.as_slice(),
                        lang.pick("Høyde", "Elevation"),
                        steps,
                    ),
                    (
                        &mut layers.ice,
                        &[palette.ice],
                        lang.pick("Isbreer", "Glaciers"),
                        vec![ice],
                    ),
                    (
                        &mut layers.lakes,
                        &[palette.water],
                        lang.pick("Innsjøer", "Lakes"),
                        vec![lakes],
                    ),
                    (
                        &mut layers.rivers,
                        &[palette.water],
                        lang.pick("Elver", "Rivers"),
                        vec![rivers],
                    ),
                    (
                        &mut layers.forest,
                        &[palette.forest],
                        lang.pick("Skog", "Forest"),
                        vec![forest],
                    ),
                    (
                        &mut layers.urban,
                        &[palette.urban],
                        lang.pick("Byer og tettsteder", "Towns and built-up areas"),
                        vec![urban],
                    ),
                ];
                // Forklaringen står tett under laget den hører til.
                ui.spacing_mut().item_spacing.y = 3.0;
                for (index, (shown, veils, name, about)) in rows.into_iter().enumerate() {
                    if index > 0 {
                        ui.add_space(10.0);
                    }
                    switch(ui, palette, name, shown, veils);
                    for line in about {
                        ui.label(egui::RichText::new(line).small().color(palette.ink_soft));
                    }
                }
                // Veiene har tre valg, så de får en rad med valg og ingen bryter.
                if self.terrain.iter().any(Terrain::has_roads) {
                    ui.add_space(10.0);
                    let roads = [
                        (Roads::Off, lang.pick("Av", "Off")),
                        (Roads::Main, lang.pick("Hovedveier", "Main roads")),
                        (Roads::All, lang.pick("Alle", "All")),
                    ];
                    let name = lang.pick("Veier", "Roads");
                    let current = self.settings.layers.roads;
                    if let Some(picked) = choice(ui, palette, name, current, &roads) {
                        self.settings.layers.roads = picked;
                    }
                    let about = self.only_in(Terrain::has_roads, lang).unwrap_or_else(|| {
                        lang.pick(
                            "Hovedveier er europa- og riksveier i Norge og de største veiene ellers",
                            "Main roads are European and national roads in Norway and the largest roads elsewhere",
                        )
                        .to_string()
                    });
                    ui.label(egui::RichText::new(about).small().color(palette.ink_soft));
                }
                if self.terrain.iter().any(Terrain::has_rails) {
                    ui.add_space(10.0);
                    let name = lang.pick("Jernbane", "Railways");
                    let rails = &mut self.settings.layers.rails;
                    switch(ui, palette, name, rails, &[palette.rail]);
                    let about = self.only_in(Terrain::has_rails, lang).unwrap_or_else(|| {
                        lang.pick("Sporene det går tog på", "The tracks trains run on")
                            .to_string()
                    });
                    ui.label(egui::RichText::new(about).small().color(palette.ink_soft));
                }
                if self.terrain.iter().any(Terrain::has_power) {
                    ui.add_space(10.0);
                    let name = lang.pick("Kraftnett", "Power grid");
                    let power = &mut self.settings.layers.power;
                    switch(ui, palette, name, power, &[palette.power]);
                    let about = self.only_in(Terrain::has_power, lang).unwrap_or_else(|| {
                        lang.pick("De største kraftledningene", "The largest power lines")
                            .to_string()
                    });
                    ui.label(egui::RichText::new(about).small().color(palette.ink_soft));
                }
            });

            ui.add_space(4.0);
            ui.label(theme::label(
                lang.pick("Generelt", "General"),
                palette.ink_soft,
            ));
            theme::card(palette).show(ui, |ui| {
                ui.set_width(ui.available_width());
                let appearances = [
                    (Appearance::System, "Auto"),
                    (Appearance::Light, lang.pick("Lys", "Light")),
                    (Appearance::Dark, lang.pick("Mørk", "Dark")),
                ];
                let name = lang.pick("Utseende", "Appearance");
                let current = self.settings.appearance;
                if let Some(appearance) = choice(ui, palette, name, current, &appearances) {
                    self.settings.appearance = appearance;
                    theme::set_appearance(ui.ctx(), appearance);
                }
                let langs = [(Lang::Nb, "Norsk"), (Lang::En, "English")];
                let name = lang.pick("Språk", "Language");
                if let Some(value) = choice(ui, palette, name, lang, &langs) {
                    self.settings.lang = value;
                }
            });

            ui.add_space(4.0);
            ui.label(theme::label(
                lang.pick("Kartdata", "Map data"),
                palette.ink_soft,
            ));
            theme::card(palette).show(ui, |ui| {
                ui.set_width(ui.available_width());
                for line in self.sources() {
                    ui.label(egui::RichText::new(line).small().color(palette.ink_soft));
                }
            });
        });
        back
    }

    /// Kildene til kartene, terrenglagene og emblemene, én linje per kilde
    /// med navn, opphav og lisens. Flere pakker bruker samme kilde. Den
    /// nevnes én gang.
    fn sources(&self) -> Vec<String> {
        let packs = self.packs.iter().flat_map(|pack| &pack.meta.sources);
        let terrain = self.terrain.iter().flat_map(|terrain| &terrain.sources);
        let emblems = self.gallery.files().iter().flat_map(|file| &file.sources);
        let mut lines: Vec<String> = Vec::new();
        for source in packs.chain(terrain).chain(emblems) {
            let line = format!(
                "{} · {} · {}",
                source.name, source.attribution, source.license
            );
            if !lines.contains(&line) {
                lines.push(line);
            }
        }
        if self.online {
            lines.extend(online::SOURCES.map(String::from));
        }
        lines
    }
}

/// Høyden på en rad med en innstilling, og på valgene i den.
const ROW: f32 = 30.0;
/// Avstanden mellom valgene i en rad.
const CHIP_GAP: f32 = 4.0;
/// Luften rundt teksten i et valg.
const CHIP_PADDING: egui::Vec2 = vec2(10.0, 6.0);
/// Ett felt i en fargeprøve.
const SWATCH: egui::Vec2 = vec2(18.0, 16.0);

/// Én innstilling på en rad: navnet til venstre og valget til høyre.
///
/// Valget fylles inn fra høyre, så det som skal stå ytterst legges til først.
/// Et navn som ikke får plass ved siden av valget, brytes over flere linjer.
fn setting<N, C>(
    ui: &mut egui::Ui,
    name: impl FnOnce(&mut egui::Ui) -> N,
    control: impl FnOnce(&mut egui::Ui) -> C,
) -> (N, C) {
    egui::Sides::new()
        .height(ROW)
        .shrink_left()
        .wrap()
        .show(ui, name, control)
}

/// En innstilling med noen få valg, der det gjeldende er fylt. Gir valget
/// spilleren trykket på. Er det for trangt til at navnet får plass ved siden
/// av valgene, står det over dem.
fn choice<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    palette: &Palette,
    name: &str,
    current: T,
    choices: &[(T, &str)],
) -> Option<T> {
    let gaps = CHIP_GAP * choices.len().saturating_sub(1) as f32;
    let widths = choices.iter().map(|(_, label)| chip_width(ui, label));
    let width = gaps + widths.sum::<f32>();
    let mut picked = None;
    // Valgene står i et felt med kjent bredde. Da kan de legges inn fra
    // venstre selv om feltet står til høyre, og tabulatoren følger
    // leseretningen.
    let chips = |ui: &mut egui::Ui| {
        let layout = egui::Layout::left_to_right(egui::Align::Center);
        ui.allocate_ui_with_layout(vec2(width, ROW), layout, |ui| {
            ui.spacing_mut().item_spacing.x = CHIP_GAP;
            for &(value, label) in choices {
                if chip(ui, palette, current == value, label) {
                    picked = Some(value);
                }
            }
        });
    };
    let beside = text_width(ui, name).ceil() + ui.spacing().item_spacing.x + width;
    if beside <= ui.available_width() {
        setting(
            ui,
            |ui| {
                ui.label(name);
            },
            chips,
        );
    } else {
        ui.label(name);
        let row = vec2(ui.available_width(), ROW);
        let layout = egui::Layout::right_to_left(egui::Align::Center);
        ui.allocate_ui_with_layout(row, layout, chips);
    }
    picked
}

/// En innstilling som er av eller på. `veils` gir en fargeprøve etter navnet.
/// Et trykk på navnet slår også av og på.
fn switch(ui: &mut egui::Ui, palette: &Palette, name: &str, on: &mut bool, veils: &[[u8; 4]]) {
    let (pressed, ()) = setting(
        ui,
        |ui| {
            if !veils.is_empty() {
                // Navnet brytes før fargeprøven, så begge får plass.
                let sample = SWATCH.x * veils.len() as f32 + ui.spacing().item_spacing.x;
                ui.set_max_width((ui.available_width() - sample).max(0.0));
            }
            let label = egui::Label::new(name)
                .selectable(false)
                .sense(egui::Sense::CLICK);
            let pressed = ui.add(label).clicked();
            if !veils.is_empty() {
                swatch(ui, palette, veils);
            }
            pressed
        },
        |ui| toggle(ui, palette, on, name),
    );
    if pressed {
        *on = !*on;
    }
}

/// Bryteren i en innstilling som er av eller på. Skjermlesere får `name`.
fn toggle(ui: &mut egui::Ui, palette: &Palette, on: &mut bool, name: &str) {
    const TRACK: egui::Vec2 = vec2(44.0, 24.0);
    let (rect, mut response) = ui.allocate_exact_size(vec2(TRACK.x, ROW), egui::Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let (enabled, state) = (ui.is_enabled(), *on);
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Switch, enabled, state, name));
    if !ui.is_rect_visible(rect) {
        return;
    }
    // Knotten glir over når bryteren slås av eller på.
    let slide = ui.ctx().animate_bool_responsive(response.id, *on);
    let track = egui::Rect::from_center_size(rect.center(), TRACK);
    let radius = TRACK.y / 2.0;
    let fill = egui::Color32::TRANSPARENT.lerp_to_gamma(palette.accent, slide);
    let line = palette.card_line.lerp_to_gamma(palette.accent, slide);
    ui.painter().rect(
        track,
        radius,
        fill,
        egui::Stroke::new(1.0, line),
        egui::StrokeKind::Inside,
    );
    let x = egui::lerp((track.left() + radius)..=(track.right() - radius), slide);
    let knob = palette.ink_soft.lerp_to_gamma(palette.on_accent, slide);
    ui.painter()
        .circle_filled(egui::pos2(x, track.center().y), radius - 4.0, knob);
    if response.has_focus() {
        ui.painter().rect_stroke(
            track.expand(2.0),
            radius + 2.0,
            egui::Stroke::new(1.0, palette.accent),
            egui::StrokeKind::Outside,
        );
    }
}

/// En oppramsing i løpende tekst: «a, b og c».
fn list(items: &[String], and: &str) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [first @ .., last] => format!("{} {and} {last}", first.join(", ")),
    }
}

/// Det spilleren kan velge på forsiden og temasidene.
enum Choice {
    Play(Round),
    /// Fortsett den halvferdige runden.
    Resume,
    Settings,
    /// Siden med brettene i et tema.
    Open(home::Theme),
    /// Siden for øving.
    OpenPractice,
    /// Øvingsrunden med dette nummeret.
    Practice(usize),
    /// Tilbake til forsiden.
    Back,
}

/// En liten prøve på et kartlag: flatetonen med lagets farge oppå, ett felt
/// per farge.
fn swatch(ui: &mut egui::Ui, palette: &Palette, veils: &[[u8; 4]]) {
    let size = vec2(SWATCH.x * veils.len() as f32, SWATCH.y);
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let [r, g, b, _] = palette.tints[0];
    ui.painter()
        .rect_filled(rect, 3.0, egui::Color32::from_rgb(r, g, b));
    for (index, veil) in veils.iter().enumerate() {
        let left = rect.min.x + SWATCH.x * index as f32;
        let field = egui::Rect::from_min_size(egui::pos2(left, rect.min.y), SWATCH);
        let [r, g, b, a] = *veil;
        let radius = egui::CornerRadius {
            nw: if index == 0 { 3 } else { 0 },
            sw: if index == 0 { 3 } else { 0 },
            ne: if index + 1 == veils.len() { 3 } else { 0 },
            se: if index + 1 == veils.len() { 3 } else { 0 },
        };
        ui.painter().rect_filled(
            field,
            radius,
            egui::Color32::from_rgba_unmultiplied(r, g, b, a),
        );
    }
    ui.painter().rect_stroke(
        rect,
        3.0,
        egui::Stroke::new(1.0, palette.card_line),
        egui::StrokeKind::Inside,
    );
}

/// Et lite valg i en rad. Det valgte er fylt med aksentfargen.
fn chip(ui: &mut egui::Ui, palette: &Palette, selected: bool, text: &str) -> bool {
    let (fill, ink, line) = if selected {
        (palette.accent, palette.on_accent, palette.accent)
    } else {
        (egui::Color32::TRANSPARENT, palette.ink, palette.card_line)
    };
    let width = chip_width(ui, text);
    ui.scope(|ui| {
        ui.spacing_mut().button_padding = CHIP_PADDING;
        let button = egui::Button::new(theme::label(text, ink))
            .fill(fill)
            .stroke(egui::Stroke::new(1.0, line))
            .corner_radius(6)
            .min_size(vec2(width, ROW));
        ui.add(button).clicked()
    })
    .inner
}

/// Bredden på et valg med denne teksten. Den regnes ut på forhånd, så en rad
/// med valg vet hvor bred den blir før den tegnes.
fn chip_width(ui: &egui::Ui, text: &str) -> f32 {
    let text = theme::label(text, egui::Color32::PLACEHOLDER);
    (text_width(ui, text) + 2.0 * CHIP_PADDING.x)
        .ceil()
        .max(34.0)
}

/// Bredden på en tekst satt på én linje.
fn text_width(ui: &egui::Ui, text: impl Into<egui::WidgetText>) -> f32 {
    let wrap = Some(egui::TextWrapMode::Extend);
    let galley = text
        .into()
        .into_galley(ui, wrap, f32::INFINITY, egui::TextStyle::Body);
    galley.size().x
}

/// Om brettet spør om steder, og ikke flater eller streker. Bare steder kan
/// få en nål.
fn has_places(pack: &Pack, board: usize) -> bool {
    pack.boards
        .get(board)
        .and_then(|board| pack.levels.get(board.level as usize))
        .is_some_and(|level| level.backdrop.is_some() && !level.lines)
}

/// Nivåene i en pakke med jernbanestasjoner og jernbanelinjer.
const STATION_LEVEL: &str = "stasjon";
const RAILWAY_LEVEL: &str = "bane";

/// Nivået med kraftverkene.
const PLANT_LEVEL: &str = "kraftverk";

/// Nivået med severdighetene. Linjen med fakta om en kommune eller by nevner
/// dem som ligger der.
const LANDMARK_LEVEL: &str = "landemerke";

/// Om brettet spør om forekomstene på nivået `level`.
fn asks_about(pack: &Pack, board: usize, level_id: &str) -> bool {
    pack.boards
        .get(board)
        .and_then(|board| pack.levels.get(board.level as usize))
        .is_some_and(|level| level.id == level_id)
}

/// Modusen et brett spilles i når spilleren har valgt `mode`. En flate eller
/// en strek har ikke ett sted å måle avstanden til, så et slikt brett spilles
/// som «Finn» når «Plasser» er valgt. Et brett uten en bane eller vei som
/// stedene ligger langs, spilles som «Hva heter dette?» når «Reise» er valgt,
/// og som «Finn» når det ikke spør om steder.
fn playable(pack: &Pack, board: usize, mode: Mode) -> Mode {
    match mode {
        Mode::Pin if !has_places(pack, board) => Mode::Find,
        Mode::Journey if !Journey::possible(pack, board) => match has_places(pack, board) {
            true => Mode::Name,
            false => Mode::Find,
        },
        mode => mode,
    }
}

/// Navnet et resultat huskes på. Et brett filteret har snevret inn til
/// kraftverkene på minst `least` kilowatt har sin egen rekord, for det er en
/// annen oppgave. Et helt brett har 0.
fn best_key(pack: &Pack, board: usize, way: Way, clue: Clue, least: u32) -> String {
    let mode = match way {
        Way::Find => "find",
        Way::Name => "name",
        Way::Pin => "pin",
        Way::Journey => "journey",
        Way::Live => "live",
    };
    // Å kjenne igjen et flagg er noe annet enn å finne landet.
    let clue = match clue {
        Clue::Map => "",
        Clue::Emblem => "/emblem",
    };
    let least = match least {
        0 => String::new(),
        _ => format!("/{least}kW"),
    };
    format!(
        "{}@{}/{}/{mode}{clue}{least}",
        pack.meta.dataset, pack.meta.valid_from, pack.boards[board].id
    )
}

/// Den smale kolonnen midt på skjermen som sidene står i. Et hode kan stå
/// fast øverst mens resten ruller.
pub(crate) struct Column {
    rect: egui::Rect,
    width: f32,
    id: egui::Id,
    /// Hvor siden er i å komme fram eller gå ut.
    entrance: Entrance,
}

impl Column {
    /// Maler bakgrunnen og finner kolonnen. `salt` skiller rullingen på
    /// sidene fra hverandre, så hver side husker sitt eget sted.
    pub(crate) fn new(
        ui: &egui::Ui,
        palette: &Palette,
        salt: impl std::hash::Hash + std::fmt::Debug,
    ) -> Self {
        let full = ui.max_rect();
        ui.painter().rect_filled(full, 0.0, palette.bg);
        let safe = ui.ctx().content_rect().intersect(full);
        let width = (safe.width() - 32.0).min(560.0);
        // En side på vei fram står litt under plassen sin.
        let entrance = Entrance::of(ui.ctx());
        let top = safe.min.y + 16.0 + entrance.rise();
        let rect = egui::Rect::from_min_max(
            egui::pos2(safe.center().x - width / 2.0, top),
            egui::pos2(safe.center().x + width / 2.0, safe.max.y - 8.0),
        );
        Self {
            rect,
            width,
            id: egui::Id::unique(("column", salt)),
            entrance,
        }
    }

    /// Innhold som står fast øverst. Resten av kolonnen begynner under det.
    pub(crate) fn head(&mut self, ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(self.rect));
        self.entrance.apply(&mut child, self.rect.top());
        child.set_width(self.width);
        add(&mut child);
        self.rect.min.y = child.min_rect().max.y + child.spacing().item_spacing.y;
    }

    /// Resten av kolonnen, med rulling.
    pub(crate) fn scroll(self, ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
        // Rullefeltet ligger oppå høyre kant av rulleområdet og tar trykkene
        // der. Det får plass i margen, så valgene ytterst i kolonnen går fri.
        let area = self
            .rect
            .with_max_x(self.rect.max.x + ui.spacing().scroll.bar_width);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area));
        self.entrance.apply(&mut child, self.rect.top());
        egui::ScrollArea::vertical()
            .id_salt(self.id)
            .auto_shrink(false)
            .show(&mut child, |ui| {
                ui.set_width(self.width);
                add(ui);
                ui.add_space(24.0);
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Kjører én frame med disse hendelsene og sier om noe midt på skjermen
    /// ville blitt løftet fram.
    fn frame(ctx: &egui::Context, events: Vec<egui::Event>) -> bool {
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(200.0, 200.0));
        let input = egui::RawInput {
            screen_rect: Some(screen),
            events,
            ..Default::default()
        };
        let mut lifted = false;
        let mut output = ctx.run_ui(input, |ui| {
            note_pointer(ui.ctx());
            let (_, response) = ui.allocate_exact_size(vec2(200.0, 200.0), egui::Sense::click());
            lifted = hot(ui, &response);
        });
        // Ingen tegner i testen, så teksturene trengs ikke.
        output.textures_delta.clear();
        lifted
    }

    fn press(key: egui::Key) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }
    }

    fn button(pos: egui::Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }
    }

    fn touch(pos: egui::Pos2, phase: egui::TouchPhase) -> egui::Event {
        egui::Event::Touch {
            device_id: egui::TouchDeviceId(0),
            id: egui::TouchId(0),
            phase,
            pos,
            force: None,
        }
    }

    /// Kjører appen i så mange sekunder, med `events` i første bilde.
    fn run(
        app: &mut App,
        ctx: &egui::Context,
        time: &mut f64,
        seconds: f64,
        events: Vec<egui::Event>,
    ) {
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(390.0, 844.0));
        let mut events = Some(events);
        for _ in 0..(seconds * 60.0).round() as usize {
            *time += 1.0 / 60.0;
            let input = egui::RawInput {
                screen_rect: Some(screen),
                time: Some(*time),
                events: events.take().unwrap_or_default(),
                ..Default::default()
            };
            ctx.run_ui(input, |ui| app.ui(ui)).textures_delta.clear();
        }
    }

    #[test]
    fn the_opening_plays_once_and_a_press_cuts_it_short() {
        let (ctx, mut time) = (egui::Context::default(), 0.0);
        let mut app = App::new(Vec::new(), Vec::new(), Vec::new(), None);
        run(&mut app, &ctx, &mut time, 1.0, Vec::new());
        assert!(app.opening.is_some());
        run(&mut app, &ctx, &mut time, 1.5, Vec::new());
        assert!(app.opening.is_none());

        // Et trykk tidlig i åpningen går rett til slutten av den, og
        // forsiden tar ikke imot trykket.
        let (ctx, mut time) = (egui::Context::default(), 0.0);
        let mut app = App::new(Vec::new(), Vec::new(), Vec::new(), None);
        run(&mut app, &ctx, &mut time, 0.3, Vec::new());
        let pos = egui::pos2(195.0, 400.0);
        run(&mut app, &ctx, &mut time, 0.1, vec![button(pos, true)]);
        assert!(app.skipping);
        run(&mut app, &ctx, &mut time, 0.6, vec![button(pos, false)]);
        assert!(app.opening.is_none() && !app.skipping);
        assert!(matches!(app.screen, Screen::Home));
    }

    #[test]
    fn a_board_of_lines_is_found_and_named_but_never_pinned() {
        use crate::emblem::tests::folder;
        let packs = folder("packs", |bytes| Pack::decode(bytes).unwrap());
        let mut lines = 0;
        for pack in &packs {
            for (index, board) in pack.boards.iter().enumerate() {
                if !pack.levels[board.level as usize].lines {
                    continue;
                }
                assert!(!has_places(pack, index));
                assert_eq!(playable(pack, index, Mode::Pin), Mode::Find);
                assert_eq!(playable(pack, index, Mode::Name), Mode::Name);
                // Banene står sammen med stasjonene på forsiden.
                assert_eq!(home::Theme::of(pack, board), Some(home::Theme::Stations));
                lines += 1;
            }
        }
        assert!(lines > 0, "ingen brett spør om streker");
    }

    #[test]
    fn a_board_shows_the_lines_its_places_belong_to_whatever_the_settings_say() {
        use crate::emblem::tests::folder;
        let packs = folder("packs", |bytes| Pack::decode(bytes).unwrap());
        let off = Layers {
            elevation: false,
            ice: false,
            lakes: false,
            rivers: false,
            roads: Roads::Off,
            ..Layers::default()
        };
        let (mut stations, mut plants) = (0, 0);
        for pack in &packs {
            for board in 0..pack.boards.len() {
                let shown = off.on_board(pack, board);
                assert_eq!(shown.rails, asks_about(pack, board, STATION_LEVEL));
                assert_eq!(shown.power, asks_about(pack, board, PLANT_LEVEL));
                // Ingenting annet slås på.
                assert_eq!(
                    Layers {
                        rails: false,
                        power: false,
                        ..shown
                    },
                    off
                );
                stations += usize::from(shown.rails);
                plants += usize::from(shown.power);
            }
        }
        assert!(stations > 0, "ingen brett spør om stasjoner");
        assert!(plants > 0, "ingen brett spør om kraftverk");
        // Den som har slått jernbanen på, ser den på alle brett.
        let on = Layers { rails: true, ..off };
        assert!(on.on_board(&packs[0], 0).rails);
        assert!(on.shows(RoadClass::Rail) && !on.shows(RoadClass::Main));
    }

    #[test]
    fn a_board_that_asks_about_lakes_does_not_draw_them_as_terrain() {
        use crate::emblem::tests::folder;
        let packs = folder("packs", |bytes| Pack::decode(bytes).unwrap());
        let on = Layers::default();
        assert!(on.lakes && on.rivers);
        let (mut hidden, mut shown) = (0, 0);
        for pack in &packs {
            for (index, board) in pack.boards.iter().enumerate() {
                let layers = on.on_board(pack, index);
                assert!(layers.rivers);
                let level = &pack.levels[board.level as usize];
                let asks = pack.meta.dataset == "norge-natur" && board.id.starts_with("innsjoer");
                assert_eq!(layers.lakes, !asks, "{} på {}", board.id, level.id);
                hidden += usize::from(!layers.lakes);
                shown += usize::from(layers.lakes);
            }
        }
        assert!(hidden > 0 && shown > 0);
        // Den som har slått innsjøene av, ser dem ikke noe sted.
        let off = Layers { lakes: false, ..on };
        assert!(!off.on_board(&packs[0], 0).lakes);
        assert!(on.shows(RoadClass::River));
        let off = Layers {
            rivers: false,
            roads: Roads::All,
            ..on
        };
        assert!(!off.shows(RoadClass::River));
    }

    #[test]
    fn a_round_waits_for_its_map_and_starts_when_it_has_come() {
        use crate::emblem::tests::folder;
        let packs = folder("packs", |bytes| Pack::decode(bytes).unwrap());
        let terrain = folder("terrain", |bytes| Terrain::decode(bytes).unwrap());
        let emblems = folder("emblems", |bytes| Emblems::decode(bytes).unwrap());
        let mut app = App::new(
            packs.iter().map(Pack::catalog).collect(),
            terrain.iter().map(Terrain::catalog).collect(),
            emblems.iter().map(Emblems::catalog).collect(),
            None,
        );
        app.await_data();

        // Menyene virker med katalogene alene.
        let (ctx, mut time) = (egui::Context::default(), 0.0);
        run(&mut app, &ctx, &mut time, 3.0, Vec::new());
        assert!(matches!(app.screen, Screen::Home));

        let round = Round::new(0, 0, Way::Find, Clue::default());
        app.leaving = Some((Pending::Start(round), 0.0));
        run(&mut app, &ctx, &mut time, 1.0, Vec::new());
        assert!(matches!(app.screen, Screen::Fetching(_)));

        // En fil runden ikke trenger, stanser den ikke. En den trenger, gjør
        // det, til spilleren ber om et nytt forsøk.
        app.data_failed(File::Pack(1));
        assert!(!app.stuck(0, 0));
        app.data_failed(File::Pack(0));
        run(&mut app, &ctx, &mut time, 0.1, Vec::new());
        assert!(app.stuck(0, 0) && !app.take_retry());
        app.awaited.retry = true;
        assert!(app.take_retry() && !app.stuck(0, 0));

        // Runden venter på sitt eget kart, og ikke på de andre.
        for (index, file) in terrain.into_iter().enumerate() {
            app.deliver(File::Terrain(index), Data::Terrain(file));
        }
        for (index, file) in emblems.into_iter().enumerate() {
            app.deliver(File::Emblems(index), Data::Emblems(file));
        }
        let mut packs = packs.into_iter().enumerate();
        let first = packs.next().unwrap();
        for (index, pack) in packs {
            app.deliver(File::Pack(index), Data::Pack(pack));
        }
        run(&mut app, &ctx, &mut time, 0.5, Vec::new());
        assert!(matches!(app.screen, Screen::Fetching(_)));
        app.deliver(File::Pack(first.0), Data::Pack(first.1));
        run(&mut app, &ctx, &mut time, 0.5, Vec::new());
        assert!(matches!(app.screen, Screen::Game(_)));
    }

    /// Spiller fylkene med tastaturet, alltid med det første alternativet,
    /// og øver på det som ble feil, først med en gang og så dagen etter.
    #[test]
    fn mistakes_can_be_practised_at_once_and_come_back_the_next_day() {
        use crate::emblem::tests::folder;
        let packs = folder("packs", |bytes| Pack::decode(bytes).unwrap());
        let (pack, board) = packs
            .iter()
            .enumerate()
            .find_map(|(index, pack)| {
                let board = pack.boards.iter().position(|board| board.id == "fylker")?;
                Some((index, board))
            })
            .unwrap();
        let mut app = App::new(packs, Vec::new(), Vec::new(), None);
        app.set_day(100);
        let (ctx, mut time) = (egui::Context::default(), 0.0);
        run(&mut app, &ctx, &mut time, 3.0, Vec::new());
        let play = |app: &mut App, time: &mut f64| {
            for _ in 0..12 {
                run(app, &ctx, time, 1.0, vec![press(egui::Key::Num1)]);
                run(app, &ctx, time, 1.0, vec![press(egui::Key::Enter)]);
            }
        };
        let drill = |app: &App| match &app.screen {
            Screen::Game(game) => game.round().1.drill.clone(),
            _ => panic!("ingen runde"),
        };

        let round = Round::new(pack, board, Way::Name, Clue::Map);
        app.leaving = Some((Pending::Start(round), 0.0));
        run(&mut app, &ctx, &mut time, 3.0, Vec::new());
        assert!(drill(&app).is_none());
        // Ett svar er notert med en gang, også om runden avbrytes her.
        run(&mut app, &ctx, &mut time, 0.1, vec![press(egui::Key::Num1)]);
        let (solid, learning) = app.settings.progress.tally();
        assert_eq!((solid, learning), (0, 1));

        // Enter går videre fra runden til øvingen på feilene, og tilbake til
        // øving så lenge noe er feil.
        for _ in 0..3 {
            play(&mut app, &mut time);
        }
        assert!(drill(&app).is_some());
        let (_, learning) = app.settings.progress.tally();
        assert_eq!(learning, 10, "øvingen spør om noe runden ikke spurte om");
        // En øving er verken et resultat eller et brett å fortsette på.
        assert_eq!((app.settings.best.len(), app.settings.recent.len()), (1, 1));

        run(
            &mut app,
            &ctx,
            &mut time,
            1.0,
            vec![press(egui::Key::Escape)],
        );
        assert!(matches!(app.screen, Screen::Home));
        assert_eq!(app.due(), 0);
        app.set_day(101);
        let due = app.due();
        assert!(due > 0 && due <= 10);
        // Fremdriften overlever at appen lukkes.
        let saved: Settings = serde_json::from_str(&app.save()).unwrap();
        assert_eq!(saved.progress, app.settings.progress);

        let next = app.practice_round(0).unwrap();
        app.leaving = Some((next, 0.0));
        run(&mut app, &ctx, &mut time, 3.0, Vec::new());
        assert_eq!(drill(&app).unwrap().features.len(), due);
        run(
            &mut app,
            &ctx,
            &mut time,
            1.0,
            vec![press(egui::Key::Escape)],
        );
        assert!(matches!(app.screen, Screen::Practice));
    }

    fn all_packs() -> Vec<Pack> {
        crate::emblem::tests::folder("packs", |bytes| Pack::decode(bytes).unwrap())
    }

    /// Går ut av runden og lukker appen, og åpner den igjen med det som ble
    /// lagret.
    fn reopen(app: &App) -> App {
        App::new(all_packs(), Vec::new(), Vec::new(), Some(&app.save()))
    }

    fn game(app: &mut App) -> &mut game::Game {
        match &mut app.screen {
            Screen::Game(game) => game,
            _ => panic!("appen er ikke i en runde"),
        }
    }

    /// Kodene til Oslo og Bergen, som en rute går mellom.
    fn oslo_bergen(pack: &Pack) -> Key {
        let mut levels = pack.levels.iter();
        let level = levels.find(|level| level.id == route::PLACE_LEVEL).unwrap();
        let code = |name: &str| {
            let mut places = level.features.iter();
            let place = places.find(|place| place.names.nb == name && route::is_town(place));
            place.unwrap().code.clone()
        };
        Key::Places(code("Oslo"), code("Bergen"))
    }

    #[test]
    fn a_code_is_found_once_on_every_board() {
        for pack in all_packs() {
            for board in &pack.boards {
                let features = &pack.levels[board.level as usize].features;
                let mut codes: Vec<&String> = board
                    .features
                    .iter()
                    .map(|&feature| &features[feature as usize].code)
                    .collect();
                codes.sort();
                codes.dedup();
                assert_eq!(codes.len(), board.features.len(), "{}", board.id);
            }
        }
    }

    /// Spiller litt av en runde, lukker appen, og sjekker at runden er den
    /// samme når den fortsetter.
    fn leave_and_resume(mut app: App, round: Round) {
        let (ctx, mut time) = (egui::Context::default(), 0.0);
        run(&mut app, &ctx, &mut time, 3.0, Vec::new());
        app.leaving = Some((Pending::Start(round), 0.0));
        run(&mut app, &ctx, &mut time, 2.0, Vec::new());
        // Uten et svar er det ingenting å fortsette på.
        assert!(app.settings.unfinished.is_none() && !app.take_unsaved());
        game(&mut app).give_up(time);
        run(&mut app, &ctx, &mut time, 0.1, Vec::new());
        assert!(app.take_unsaved());
        let left = app.settings.unfinished.clone().unwrap();
        assert_eq!(left.session.outcomes.len(), 1);

        let mut app = reopen(&app);
        assert_eq!(app.settings.unfinished.as_ref(), Some(&left));
        let (ctx, mut time) = (egui::Context::default(), 0.0);
        run(&mut app, &ctx, &mut time, 3.0, Vec::new());
        app.leaving = Some((Pending::Resume, 0.0));
        run(&mut app, &ctx, &mut time, 2.0, Vec::new());
        let total = left.session.questions.len();
        for answered in 2..=total {
            game(&mut app).give_up(time);
            run(&mut app, &ctx, &mut time, 0.1, Vec::new());
            match &app.settings.unfinished {
                Some(now) => {
                    assert_eq!(now.session.outcomes.len(), answered);
                    assert_eq!(now.session.questions, left.session.questions);
                    assert_eq!((&now.board, &now.route), (&left.board, &left.route));
                    assert!(now.seconds > left.seconds);
                }
                None => assert_eq!(answered, total),
            }
        }
        // Resultatet gjelder hele runden, og det er ingenting igjen av den.
        assert!(app.settings.unfinished.is_none() && app.take_unsaved());
        assert!(app.settings.best.values().any(|&(_, most)| most >= total));
    }

    #[test]
    fn a_round_goes_on_after_the_app_is_closed() {
        for way in [Way::Find, Way::Name, Way::Pin, Way::Journey] {
            let packs = all_packs();
            // Et brett med stasjoner kan spilles i alle modusene.
            let (pack, board) = packs
                .iter()
                .enumerate()
                .find_map(|(index, pack)| {
                    let mut boards = 0..pack.boards.len();
                    let board = boards.find(|&board| Journey::possible(pack, board))?;
                    Some((index, board))
                })
                .unwrap();
            let app = App::new(packs, Vec::new(), Vec::new(), Some(r#"{"count":4}"#));
            leave_and_resume(app, Round::new(pack, board, way, Clue::Map));
        }
    }

    /// Brettet med dette navnet i Norge-pakken.
    fn in_norway(packs: &[Pack], id: &str) -> (usize, usize) {
        let mut packs = packs.iter().enumerate();
        packs
            .find_map(|(index, pack)| {
                let board = pack.boards.iter().position(|board| board.id == id)?;
                Some((index, board))
            })
            .unwrap()
    }

    #[test]
    fn a_drill_leaves_the_unfinished_round_alone_and_answers_count_once() {
        let (mut app, ctx, mut time, first) = with_a_second_round(Way::Find);
        assert_eq!(app.settings.progress.tally(), (0, 1));
        app.set_day(100);
        app.take_unsaved();
        let drill = app.sets[0].drill.clone();
        let (pack, board) = (app.sets[0].pack, app.sets[0].board);
        let round = Round::new(pack, board, Way::Find, Clue::Map).drill(Some(drill));
        app.start(round, time);
        run(&mut app, &ctx, &mut time, 3.0, Vec::new());
        game(&mut app).give_up(time);
        run(&mut app, &ctx, &mut time, 0.1, Vec::new());
        assert!(app.take_unsaved());
        assert_eq!(app.settings.unfinished.as_ref(), Some(&first));

        // Svaret fra før runden ble lukket, noteres ikke en gang til.
        let before = app.settings.progress.clone();
        app.set_day(101);
        app.go(Pending::Resume, time);
        run(&mut app, &ctx, &mut time, 3.0, Vec::new());
        assert_eq!(app.settings.progress, before);
    }

    #[test]
    fn a_plant_below_the_limit_can_still_be_practised() {
        let packs = all_packs();
        let (pack, board) = in_norway(&packs, "kraftverk-i-46");
        let saved = Some(r#"{"least_power":500000}"#);
        let mut app = App::new(packs, Vec::new(), Vec::new(), saved);
        let features = app.packs[pack].boards[board].features[..3].to_vec();
        let drill = Drill {
            features: features.clone(),
            rivals: Default::default(),
        };
        let round = Round::new(pack, board, Way::Find, Clue::Map);
        app.launch(round.drill(Some(Arc::new(drill))), None, None, 0.0);
        let least = game(&mut app).least_power;
        let played = app.narrowed(pack, board, least).unwrap();
        let kept = &played.boards[board].features;
        assert!(features.iter().all(|feature| kept.contains(feature)));
    }

    #[test]
    fn a_narrowed_round_keeps_its_limit_when_the_slider_is_moved() {
        let packs = all_packs();
        let (pack, board) = in_norway(&packs, "kraftverk-i-46");
        let saved = Some(r#"{"count":4,"least_power":20000}"#);
        let mut app = App::new(packs, Vec::new(), Vec::new(), saved);
        let (ctx, mut time) = (egui::Context::default(), 0.0);
        run(&mut app, &ctx, &mut time, 3.0, Vec::new());
        app.leaving = Some((
            Pending::Start(Round::new(pack, board, Way::Name, Clue::Map)),
            0.0,
        ));
        run(&mut app, &ctx, &mut time, 2.0, Vec::new());
        game(&mut app).give_up(time);
        run(&mut app, &ctx, &mut time, 0.1, Vec::new());
        assert_eq!(
            app.settings.unfinished.as_ref().unwrap().least_power,
            20_000
        );

        // Med en høyere grense er noen av kraftverkene i runden for små.
        app.settings.least_power = 500_000;
        let mut app = reopen(&app);
        let (ctx, mut time) = (egui::Context::default(), 0.0);
        run(&mut app, &ctx, &mut time, 3.0, Vec::new());
        app.leaving = Some((Pending::Resume, 0.0));
        run(&mut app, &ctx, &mut time, 2.0, Vec::new());
        for _ in 0..3 {
            game(&mut app).give_up(time);
            run(&mut app, &ctx, &mut time, 0.1, Vec::new());
        }
        assert!(app.settings.unfinished.is_none());
        let key = app.settings.best.keys().next().unwrap();
        assert!(key.ends_with("/kraftverk-i-46/name/20000kW"), "{key}");
    }

    #[test]
    fn a_board_the_limit_leaves_too_small_does_not_start() {
        let packs = all_packs();
        let (pack, board) = in_norway(&packs, "kraftverk-i-39");
        let saved = Some(r#"{"least_power":10000}"#);
        let mut app = App::new(packs, Vec::new(), Vec::new(), saved);
        let round = Round::new(pack, board, Way::Find, Clue::Map);
        app.launch(round, None, None, 0.0);
        assert!(matches!(app.screen, Screen::Home));
        assert!(app.settings.recent.is_empty());
    }

    #[test]
    fn a_journey_along_a_road_goes_on_when_the_route_is_laid_again() {
        let saved = Some(r#"{"count":4}"#);
        let mut app = App::new(all_packs(), Vec::new(), Vec::new(), saved);
        let pack = route::Planner::new(&app.packs, None, &[]).unwrap().pack;
        let ends = oslo_bergen(&app.packs[pack]);
        app.plan_route(&ends);
        let boards = &app.packs[pack].boards;
        let board = boards
            .iter()
            .rposition(|board| board.section == Section::Route)
            .unwrap();
        leave_and_resume(app, Round::new(pack, board, Way::Journey, Clue::Map));
    }

    /// En app med en lagret runde på et brett med stasjoner, og en ny runde i
    /// gang på det samme brettet.
    fn with_a_second_round(way: Way) -> (App, egui::Context, f64, Unfinished) {
        let saved = Some(r#"{"count":4}"#);
        let mut app = App::new(all_packs(), Vec::new(), Vec::new(), saved);
        let possible =
            |pack: &Arc<Pack>| (0..pack.boards.len()).find(|&board| Journey::possible(pack, board));
        let mut packs = app.packs.iter().enumerate();
        let (pack, board) = packs
            .find_map(|(index, pack)| Some((index, possible(pack)?)))
            .unwrap();
        let (ctx, mut time) = (egui::Context::default(), 0.0);
        app.start(Round::new(pack, board, Way::Find, Clue::Map), time);
        run(&mut app, &ctx, &mut time, 3.0, Vec::new());
        game(&mut app).give_up(time);
        run(&mut app, &ctx, &mut time, 0.1, Vec::new());
        app.go(Pending::Show(Screen::Home), time);
        let first = app.settings.unfinished.clone().unwrap();
        if way == Way::Live {
            let map = app.packs[pack].boards[board].map as usize;
            let map = LoadedMap::from_pack(&app.packs[pack], map).unwrap();
            let journey = game::board_journey(&app.packs[pack], board, None, &map);
            assert!(journey.is_some());
            app.launch(Round::new(pack, board, way, Clue::Map), None, journey, time);
        } else {
            app.start(Round::new(pack, board, way, Clue::Map), time);
        }
        run(&mut app, &ctx, &mut time, 3.0, Vec::new());
        (app, ctx, time, first)
    }

    /// Svarer på ett spørsmål på en reise med den virkelige posisjonen, lukker
    /// appen og åpner den igjen. Gir appen mens den venter på posisjonen.
    fn leave_a_live_journey(
        mut app: App,
        pack: usize,
        board: usize,
    ) -> (App, egui::Context, f64, Unfinished) {
        let (ctx, mut time) = (egui::Context::default(), 0.0);
        run(&mut app, &ctx, &mut time, 3.0, Vec::new());
        let route = app.route_for(pack, board);
        let journey = app.whole_journey(pack, board, route.as_deref()).unwrap();
        let legs = journey.stops.len() - 1;
        app.launch(
            Round::new(pack, board, Way::Live, Clue::Map),
            route,
            Some(journey),
            time,
        );
        run(&mut app, &ctx, &mut time, 3.0, Vec::new());
        game(&mut app).give_up(time);
        run(&mut app, &ctx, &mut time, 0.1, Vec::new());
        assert!(app.take_unsaved());
        let left = app.settings.unfinished.clone().unwrap();
        assert_eq!(
            (left.way(), left.session.questions.len()),
            (Way::Live, legs)
        );

        let mut app = reopen(&app);
        app.offer_position();
        let (ctx, mut time) = (egui::Context::default(), 0.0);
        run(&mut app, &ctx, &mut time, 3.0, Vec::new());
        app.leaving = Some((Pending::Resume, 0.0));
        run(&mut app, &ctx, &mut time, 1.0, Vec::new());
        assert!(matches!(app.screen, Screen::Locating(_)) && app.wants_position());
        (app, ctx, time, left)
    }

    /// Setter posisjonen til stopp nummer `stop` på den lagrede reisen.
    fn stand_at(app: &mut App, pack: usize, left: &Unfinished, stop: usize) {
        let board = left.board(&app.packs[pack]).unwrap();
        let route = app.route_for(pack, board);
        let whole = app.whole_journey(pack, board, route.as_deref()).unwrap();
        let journey = left.journey(&app.packs[pack], board, whole).unwrap();
        let at = journey.point_at(journey.stops[stop].along);
        let map = app.packs[pack].boards[board].map as usize;
        let [lon, lat] = app.packs[pack].maps[map].projection.to_geo(at);
        app.set_position(lon, lat, 10.0);
    }

    #[test]
    fn a_live_journey_goes_on_where_the_player_has_come_to() {
        // Kommunene og stedene langs en vei, og stasjonene på en bane.
        let mut app = App::new(all_packs(), Vec::new(), Vec::new(), None);
        let pack = route::Planner::new(&app.packs, None, &[]).unwrap().pack;
        let ends = oslo_bergen(&app.packs[pack]);
        app.plan_route(&ends);
        let boards = &app.packs[pack].boards;
        let on_road = |board: &usize| boards[*board].section == Section::Route;
        let mut played: Vec<usize> = (0..boards.len()).filter(on_road).collect();
        played.extend(
            (0..boards.len())
                .find(|board| !on_road(board) && Journey::possible(&app.packs[pack], *board)),
        );
        assert!(played.len() >= 3);
        for board in played {
            let mut app = App::new(all_packs(), Vec::new(), Vec::new(), None);
            app.plan_route(&ends);
            let (mut app, ctx, mut time, left) = leave_a_live_journey(app, pack, board);
            // En posisjon langt fra reisen er ikke nok.
            app.set_position(25.0, 71.0, 10.0);
            run(&mut app, &ctx, &mut time, 0.5, Vec::new());
            assert!(matches!(app.screen, Screen::Locating(_)));

            // Spilleren har passert stopp to og tre mens appen var lukket.
            stand_at(&mut app, pack, &left, 3);
            run(&mut app, &ctx, &mut time, 2.0, Vec::new());
            assert!(game(&mut app).is_live());
            game(&mut app).give_up(time);
            run(&mut app, &ctx, &mut time, 0.1, Vec::new());
            let now = app.settings.unfinished.clone().unwrap();
            assert_eq!(now.route, left.route);
            assert_eq!(now.session.outcomes.len(), 2);
            let questions = &left.session.questions;
            assert_eq!(now.session.questions[0], questions[0]);
            assert_eq!(now.session.questions[1..], questions[3..]);

            // Runden kan forlates og fortsette en gang til.
            app.go(Pending::Show(Screen::Home), time);
            app.go(Pending::Resume, time);
            stand_at(&mut app, pack, &now, 1);
            run(&mut app, &ctx, &mut time, 1.0, Vec::new());
            game(&mut app).give_up(time);
            run(&mut app, &ctx, &mut time, 0.1, Vec::new());
            let later = app.settings.unfinished.as_ref().unwrap();
            assert_eq!(later.session.outcomes.len(), 3);
            assert_eq!(later.session.questions, now.session.questions);
        }
    }

    #[test]
    fn a_live_journey_past_the_last_stop_is_kept() {
        let packs = all_packs();
        let (pack, board) = packs
            .iter()
            .enumerate()
            .find_map(|(index, pack)| {
                let mut boards = 0..pack.boards.len();
                Some((index, boards.find(|&b| Journey::possible(pack, b))?))
            })
            .unwrap();
        let app = App::new(packs, Vec::new(), Vec::new(), None);
        let (mut app, ctx, mut time, left) = leave_a_live_journey(app, pack, board);
        stand_at(&mut app, pack, &left, left.live.len() - 1);
        run(&mut app, &ctx, &mut time, 0.5, Vec::new());
        assert!(matches!(app.screen, Screen::Locating(_)));
        assert_eq!(app.settings.unfinished, Some(left));
    }

    #[test]
    fn a_live_journey_takes_the_place_with_the_first_answer() {
        let (mut app, ctx, mut time, first) = with_a_second_round(Way::Live);
        assert!(game(&mut app).is_live());
        assert_eq!(app.settings.unfinished, Some(first));
        game(&mut app).give_up(time);
        run(&mut app, &ctx, &mut time, 0.1, Vec::new());
        let now = app.settings.unfinished.as_ref().unwrap();
        assert_eq!((now.way(), now.session.outcomes.len()), (Way::Live, 1));
        while app.settings.best.is_empty() {
            assert!(time < 600.0);
            game(&mut app).give_up(time);
            run(&mut app, &ctx, &mut time, 0.1, Vec::new());
        }
        assert!(app.settings.unfinished.is_none());
    }

    #[test]
    fn a_new_round_takes_the_place_with_the_first_answer() {
        let (mut app, ctx, mut time, first) = with_a_second_round(Way::Find);
        game(&mut app).tap_nothing(time);
        run(&mut app, &ctx, &mut time, 0.1, Vec::new());
        assert_eq!(app.settings.unfinished.as_ref(), Some(&first));
        game(&mut app).give_up(time);
        run(&mut app, &ctx, &mut time, 0.1, Vec::new());
        let now = app.settings.unfinished.as_ref().unwrap();
        assert_ne!(now.session.seed, first.session.seed);
        assert_eq!(now.session.outcomes.len(), 1);
    }

    #[test]
    fn a_train_that_passes_a_station_is_no_answer() {
        let (mut app, ctx, mut time, first) = with_a_second_round(Way::Journey);
        // Toget kjører hele banen uten at spilleren gjør noe.
        while app.settings.best.is_empty() {
            assert!(time < 600.0);
            run(&mut app, &ctx, &mut time, 1.0, Vec::new());
        }
        assert_eq!(app.settings.unfinished, Some(first));
    }

    #[test]
    fn the_time_spent_thinking_counts() {
        let (mut app, ctx, mut time, _) = with_a_second_round(Way::Find);
        game(&mut app).give_up(time);
        run(&mut app, &ctx, &mut time, 0.1, Vec::new());
        let answered = app.settings.unfinished.as_ref().unwrap().seconds;
        run(&mut app, &ctx, &mut time, 20.0, Vec::new());
        let left = app.settings.unfinished.as_ref().unwrap().seconds;
        assert!((left - answered - 20.0).abs() < 0.1);
    }

    #[test]
    fn a_resumed_road_round_gives_the_chosen_route_back() {
        let saved = Some(r#"{"count":4}"#);
        let mut app = App::new(all_packs(), Vec::new(), Vec::new(), saved);
        let pack = route::Planner::new(&app.packs, None, &[]).unwrap().pack;
        let ends = oslo_bergen(&app.packs[pack]);
        let Key::Places(from, to) = &ends else {
            unreachable!()
        };
        let back = Key::Places(to.clone(), from.clone());
        app.plan_route(&ends);
        let last = app.packs[pack].boards.len() - 1;
        let (ctx, mut time) = (egui::Context::default(), 0.0);
        app.start(Round::new(pack, last, Way::Find, Clue::Map), time);
        run(&mut app, &ctx, &mut time, 3.0, Vec::new());
        game(&mut app).give_up(time);
        run(&mut app, &ctx, &mut time, 0.1, Vec::new());
        app.go(Pending::Show(Screen::Home), time);

        // Spilleren velger en annen rute, og fortsetter så runden.
        app.choose_route(back.clone());
        app.plan_route(&back);
        app.go(Pending::Resume, time);
        run(&mut app, &ctx, &mut time, 1.0, Vec::new());
        game(&mut app).give_up(time);
        run(&mut app, &ctx, &mut time, 0.1, Vec::new());
        assert_eq!(app.laid_route(), Some(ends.clone()));
        let round = app.settings.unfinished.as_ref().unwrap();
        assert_eq!((round.session.outcomes.len(), round.key()), (2, Some(ends)));
        assert_eq!(app.chosen_route().as_ref(), Some(&back));

        app.go(Pending::Show(Screen::Home), time);
        assert_eq!(app.laid_route(), Some(back));
    }

    /// På web finnes ikke veibrettet før veinettet er hentet.
    #[test]
    fn a_resumed_road_round_waits_for_the_road_network() {
        let saved = Some(r#"{"count":4}"#);
        let mut app = App::new(all_packs(), Vec::new(), Vec::new(), saved);
        let pack = route::Planner::new(&app.packs, None, &[]).unwrap().pack;
        let ends = oslo_bergen(&app.packs[pack]);
        app.plan_route(&ends);
        let last = app.packs[pack].boards.len() - 1;
        let (ctx, mut time) = (egui::Context::default(), 0.0);
        app.start(Round::new(pack, last, Way::Find, Clue::Map), 0.0);
        run(&mut app, &ctx, &mut time, 3.0, Vec::new());
        game(&mut app).give_up(time);
        run(&mut app, &ctx, &mut time, 0.1, Vec::new());

        let catalogs = all_packs().iter().map(Pack::catalog).collect();
        let mut app = App::new(catalogs, Vec::new(), Vec::new(), Some(&app.save()));
        app.await_data();
        let (ctx, mut time) = (egui::Context::default(), 0.0);
        run(&mut app, &ctx, &mut time, 3.0, Vec::new());
        app.leaving = Some((Pending::Resume, 0.0));
        run(&mut app, &ctx, &mut time, 1.0, Vec::new());
        assert!(matches!(app.screen, Screen::Fetching(_)));
        for (index, pack) in all_packs().into_iter().enumerate() {
            app.deliver(File::Pack(index), Data::Pack(pack));
        }
        run(&mut app, &ctx, &mut time, 1.0, Vec::new());
        game(&mut app);
    }

    #[test]
    fn a_round_that_no_longer_fits_is_forgotten_and_the_rest_is_kept() {
        let mut app = App::new(all_packs(), Vec::new(), Vec::new(), Some(r#"{"count":4}"#));
        let (ctx, mut time) = (egui::Context::default(), 0.0);
        app.start(Round::new(0, 0, Way::Find, Clue::Map), 0.0);
        run(&mut app, &ctx, &mut time, 2.0, Vec::new());
        game(&mut app).give_up(time);
        run(&mut app, &ctx, &mut time, 0.1, Vec::new());
        app.settings.unfinished.as_mut().unwrap().session.questions[2].feature = "?".into();
        app.go(Pending::Resume, time);
        assert!(matches!(app.screen, Screen::Home));
        assert!(app.settings.unfinished.is_none());

        // En runde som ikke lar seg lese, tar ikke med seg innstillingene.
        let saved = r#"{"count":7,"unfinished":{"dataset":"verden","session":3}}"#;
        let app = App::new(Vec::new(), Vec::new(), Vec::new(), Some(saved));
        assert_eq!(app.settings.count, 7);
        assert!(app.settings.unfinished.is_none());
    }

    #[test]
    fn escape_closes_the_sheet_before_it_leaves_the_theme() {
        use crate::emblem::tests::folder;
        let packs = folder("packs", |bytes| Pack::decode(bytes).unwrap());
        let mut app = App::new(packs, Vec::new(), Vec::new(), None);
        let (ctx, mut time) = (egui::Context::default(), 0.0);
        run(&mut app, &ctx, &mut time, 3.0, Vec::new());
        let theme = home::Theme::Stations;
        app.screen = Screen::Theme(theme);
        app.sheet = Some(sheet::Sheet::new(theme, 0, 0));
        run(&mut app, &ctx, &mut time, 0.5, Vec::new());
        let escape = |pressed| egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        let press = || vec![escape(true), escape(false)];
        // Arket er på vei ned litt til, og siden under blir stående.
        run(&mut app, &ctx, &mut time, 0.1, press());
        assert!(app.sheet.is_some_and(|sheet| sheet.slide.leaving()));
        run(&mut app, &ctx, &mut time, 0.4, Vec::new());
        assert!(app.sheet.is_none() && matches!(app.screen, Screen::Theme(_)));
        run(&mut app, &ctx, &mut time, 0.5, press());
        assert!(matches!(app.screen, Screen::Home));
    }

    #[test]
    fn a_page_on_its_way_out_opens_no_sheet() {
        let mut app = App::new(Vec::new(), Vec::new(), Vec::new(), None);
        let sheet = sheet::Sheet::new(home::Theme::Counties, 0, 0);
        app.leaving = Some((Pending::Show(Screen::Settings), 0.0));
        app.open(sheet);
        assert!(app.sheet.is_none());
        app.leaving = None;
        app.open(sheet);
        assert!(app.sheet.is_some());
    }

    #[test]
    fn the_sheet_hides_the_text_fields_of_the_page() {
        use crate::emblem::tests::folder;
        let packs = folder("packs", |bytes| Pack::decode(bytes).unwrap());
        let mut app = App::new(packs, Vec::new(), Vec::new(), None);
        let (ctx, mut time) = (egui::Context::default(), 0.0);
        run(&mut app, &ctx, &mut time, 3.0, Vec::new());
        app.screen = Screen::Theme(home::Theme::Route);
        run(&mut app, &ctx, &mut time, 0.5, Vec::new());
        let fields = || {
            ctx.data(|data| data.get_temp::<TextFields>(egui::Id::NULL))
                .unwrap()
                .0
                .len()
        };
        assert!(fields() > 0);
        app.open(sheet::Sheet::new(home::Theme::Counties, 0, 0));
        run(&mut app, &ctx, &mut time, 0.5, Vec::new());
        assert_eq!(fields(), 0);
    }

    #[test]
    fn an_old_choice_to_use_the_position_follows_the_journeys() {
        let recent = |mode| format!(r#"{{"dataset":"d","board":"b","mode":"{mode}"}}"#);
        let saved = format!(
            r#"{{"live":true,"recent":[{},{}]}}"#,
            recent("Journey"),
            recent("Find")
        );
        let app = App::new(Vec::new(), Vec::new(), Vec::new(), Some(&saved));
        let live: Vec<bool> = app.settings.recent.iter().map(|r| r.live).collect();
        assert_eq!(live, [true, false]);
        // En reise med klokke som spilles senere, blir ikke gjort om.
        let mut again: serde_json::Value = serde_json::from_str(&app.save()).unwrap();
        assert!(again.as_object_mut().unwrap().remove("live").is_none());
    }

    #[test]
    fn a_round_starts_when_the_sheet_is_down() {
        use crate::emblem::tests::folder;
        let packs = folder("packs", |bytes| Pack::decode(bytes).unwrap());
        let mut app = App::new(packs, Vec::new(), Vec::new(), None);
        let (ctx, mut time) = (egui::Context::default(), 0.0);
        run(&mut app, &ctx, &mut time, 3.0, Vec::new());
        app.sheet = Some(sheet::Sheet::new(home::Theme::Counties, 0, 0));
        run(&mut app, &ctx, &mut time, 0.5, Vec::new());
        // Skjermen er på vei bort, og arket med den.
        let round = Round::new(0, 0, Way::Find, Clue::default());
        app.leaving = Some((Pending::Start(round), 0.0));
        app.sheet.as_mut().unwrap().slide.leave();
        run(&mut app, &ctx, &mut time, 0.15, Vec::new());
        assert!(app.sheet.is_some() && matches!(app.screen, Screen::Home));
        run(&mut app, &ctx, &mut time, 0.15, Vec::new());
        assert!(app.sheet.is_none() && !matches!(app.screen, Screen::Home));
    }

    #[test]
    fn a_live_journey_is_remembered_apart_from_a_timed_one() {
        use crate::emblem::tests::folder;
        let packs = folder("packs", |bytes| Pack::decode(bytes).unwrap());
        let (pack, board) = packs
            .iter()
            .enumerate()
            .find_map(|(index, pack)| {
                let board = (0..pack.boards.len()).find(|&b| Journey::possible(pack, b))?;
                Some((index, board))
            })
            .unwrap();
        let key = |way| best_key(&packs[pack], board, way, Clue::Map, 0);
        assert_ne!(key(Way::Journey), key(Way::Live));
        let mut app = App::new(packs.clone(), Vec::new(), Vec::new(), None);
        app.remember(pack, board, Way::Live, Clue::Map);
        let app = App::new(packs, Vec::new(), Vec::new(), Some(&app.save()));
        let recent = &app.settings.recent[0];
        assert_eq!(Way::of(recent.mode, recent.live), Way::Live);
    }

    #[test]
    fn a_screen_fades_out_before_the_next_one_comes() {
        let (ctx, mut time) = (egui::Context::default(), 0.0);
        let mut app = App::new(Vec::new(), Vec::new(), Vec::new(), None);
        run(&mut app, &ctx, &mut time, 3.0, Vec::new());
        app.leaving = Some((Pending::Show(Screen::Settings), 0.0));
        run(
            &mut app,
            &ctx,
            &mut time,
            f64::from(motion::OUT) / 2.0,
            Vec::new(),
        );
        assert!(matches!(app.screen, Screen::Home));
        run(
            &mut app,
            &ctx,
            &mut time,
            f64::from(motion::OUT),
            Vec::new(),
        );
        assert!(matches!(app.screen, Screen::Settings));
        assert!(app.leaving.is_none());
        // Den nye skjermen begynner å komme fram fra null.
        assert!(app.shown < 0.2);
    }

    #[test]
    fn a_mouse_over_a_button_lifts_it() {
        let ctx = egui::Context::default();
        let pos = egui::pos2(100.0, 100.0);
        frame(&ctx, vec![egui::Event::PointerMoved(pos)]);
        assert!(frame(&ctx, Vec::new()));
    }

    #[test]
    fn a_lifted_finger_leaves_nothing_lifted() {
        let ctx = egui::Context::default();
        let pos = egui::pos2(100.0, 100.0);
        frame(
            &ctx,
            vec![touch(pos, egui::TouchPhase::Start), button(pos, true)],
        );
        // Fingeren løftes, og pekeren står igjen over knappen.
        frame(
            &ctx,
            vec![touch(pos, egui::TouchPhase::End), button(pos, false)],
        );
        assert!(!frame(&ctx, Vec::new()));
        // En mus etterpå gir løftet tilbake.
        frame(&ctx, vec![egui::Event::PointerMoved(pos)]);
        assert!(frame(&ctx, Vec::new()));
    }

    /// En app på veisiden med ruten Oslo–Lillehammer mellom to adresser
    /// valgt, men ikke hentet, og svaret nettet ville gitt på den.
    fn between_addresses() -> (App, [online::Point; 2], String) {
        let mut app = App::new(all_packs(), Vec::new(), Vec::new(), Some(r#"{"count":4}"#));
        app.offer_online();
        app.opening = None;
        let pack = route::Planner::new(&app.packs, None, &[]).unwrap().pack;
        let pack = app.packs[pack].clone();
        let map = pack.maps.iter().find(|map| map.roads.is_some()).unwrap();
        let network = kart_core::route::RoadNetwork::from_map(map).unwrap();
        let (oslo, lillehammer) = ([10.7389, 59.9133], [10.4667, 61.115]);
        let at = |[lon, lat]: [f64; 2]| map.projection.to_map(lon, lat);
        let road = network.route(at(oslo), at(lillehammer)).unwrap();
        let line: Vec<[f64; 2]> = road
            .points
            .iter()
            .map(|&point| map.projection.to_geo(point))
            .collect();
        let answer = online::tests::answer(&line, f64::from(road.meters), "E6");
        let ends = [
            online::tests::point("Karl Johans gate 22, Oslo", oslo[0], oslo[1]),
            online::tests::point("Storgata 1, Lillehammer", lillehammer[0], lillehammer[1]),
        ];
        app.screen = Screen::Theme(home::Theme::Route);
        (app, ends, answer)
    }

    /// Henter ruten slik knappen gjør, og gir navnet den er lagret med.
    fn fetch(app: &mut App, ctx: &egui::Context, time: &mut f64) -> String {
        let (_, ends, answer) = between_addresses();
        run(app, ctx, time, 0.1, Vec::new());
        app.planner.as_mut().unwrap().ask_route(ends);
        let request = app.take_request().unwrap();
        assert!(
            request
                .url
                .contains("Stops=10.738900,59.913300;10.466700,61.115000")
        );
        app.answer(request.id, Some(&answer));
        app.settings.saved_routes[0].id.clone()
    }

    #[test]
    fn a_fetched_route_is_kept_and_played_without_the_network() {
        let (mut app, _, _) = between_addresses();
        let (ctx, mut time) = (egui::Context::default(), 0.0);
        let id = fetch(&mut app, &ctx, &mut time);
        assert!(app.take_unsaved());
        // En lang rute skal ikke fylle lageret i nettleseren.
        let size = serde_json::to_string(&app.settings.saved_routes).unwrap();
        assert!(size.len() < 40_000, "{} byte", size.len());

        // Uten nett er ruten der fortsatt, og runden fortsetter på den.
        let mut app = reopen(&app);
        let key = Key::Saved(id.clone());
        app.plan_route(&key);
        app.choose_route(key.clone());
        assert_eq!(app.laid_route(), Some(key.clone()));
        let pack = app.planner.as_ref().unwrap().pack;
        let boards = &app.packs[pack].boards;
        let on_road = |board: &usize| boards[*board].section == Section::Route;
        let boards: Vec<usize> = (0..boards.len()).filter(on_road).collect();
        assert_eq!(boards.len(), 2, "kommuner og steder");
        for board in boards {
            assert!(app.packs[pack].boards[board].id.contains(&id));
            let mut again = reopen(&app);
            again.plan_route(&key);
            leave_and_resume(again, Round::new(pack, board, Way::Journey, Clue::Map));
        }
        assert_eq!(app.take_request(), None);
    }

    #[test]
    fn a_forgotten_route_takes_its_round_and_results_with_it() {
        let (mut app, _, _) = between_addresses();
        let (ctx, mut time) = (egui::Context::default(), 0.0);
        let id = fetch(&mut app, &ctx, &mut time);
        app.plan_route(&Key::Saved(id.clone()));
        app.choose_route(Key::Saved(id.clone()));
        let pack = app.planner.as_ref().unwrap().pack;
        let board = app.packs[pack].boards.len() - 1;
        app.start(Round::new(pack, board, Way::Find, Clue::Map), time);
        run(&mut app, &ctx, &mut time, 3.0, Vec::new());
        game(&mut app).give_up(time);
        run(&mut app, &ctx, &mut time, 0.1, Vec::new());
        let round = app.settings.unfinished.as_ref().unwrap();
        assert_eq!(round.key(), Some(Key::Saved(id.clone())));
        let key = best_key(&app.packs[pack], board, Way::Find, Clue::Map, 0);
        app.settings.best.insert(key, (1, 2));
        app.settings.best.insert("noe annet".to_string(), (1, 2));

        app.forget_route(&id);
        assert!(app.settings.saved_routes.is_empty() && app.settings.unfinished.is_none());
        assert_eq!((app.chosen_route(), app.settings.best.len()), (None, 1));
    }

    #[test]
    fn a_route_that_comes_during_a_round_waits_for_the_page() {
        let (mut app, ends, answer) = between_addresses();
        let (ctx, mut time) = (egui::Context::default(), 0.0);
        run(&mut app, &ctx, &mut time, 0.1, Vec::new());
        app.planner.as_mut().unwrap().ask_route(ends);
        let request = app.take_request().unwrap();
        let (pack, board) = in_norway(&all_packs(), "fylker");
        app.start(Round::new(pack, board, Way::Find, Clue::Map), time);
        let before = app.packs[pack].boards.len();
        app.answer(request.id, Some(&answer));
        run(&mut app, &ctx, &mut time, 1.0, Vec::new());
        assert_eq!(app.packs[pack].boards.len(), before);
        assert_eq!(app.settings.saved_routes.len(), 1);
        // Et svar til gjør ingenting.
        app.answer(request.id, Some(&answer));
        assert_eq!(app.settings.saved_routes.len(), 1);
    }

    /// Spillet virker uten nett. Å skrive i feltene, velge steder og legge
    /// ruter mellom dem skal aldri spørre etter noe.
    #[test]
    fn nothing_is_asked_for_before_the_player_wants_it() {
        let (mut app, _, _) = between_addresses();
        let (ctx, mut time) = (egui::Context::default(), 0.0);
        run(&mut app, &ctx, &mut time, 1.0, Vec::new());
        let field = ctx.data(|data| data.get_temp::<TextFields>(egui::Id::NULL));
        let field = field.unwrap().0[0].center();
        for pressed in [true, false] {
            run(&mut app, &ctx, &mut time, 0.1, vec![button(field, pressed)]);
        }
        let typed = egui::Event::Text("Storgata 1".to_string());
        run(&mut app, &ctx, &mut time, 1.0, vec![typed]);
        assert_eq!(app.take_request(), None);
        // Linjeskift er å be om det.
        run(
            &mut app,
            &ctx,
            &mut time,
            0.1,
            vec![press(egui::Key::Enter)],
        );
        let request = app.take_request().unwrap();
        assert!(request.url.contains("sok=Storgata%201*"));
        // Ingen treff kan være en skrivefeil.
        app.answer(request.id, Some(r#"{"adresser":[]}"#));
        let request = app.take_request().unwrap();
        assert!(request.url.contains("fuzzy=true"));
        app.answer(request.id, None);
        assert_eq!(app.take_request(), None);

        let pack = app.planner.as_ref().unwrap().pack;
        app.plan_route(&oslo_bergen(&app.packs[pack].clone()));
        run(&mut app, &ctx, &mut time, 1.0, Vec::new());
        assert!(app.laid_route().is_some());
        assert_eq!(app.take_request(), None);
    }

    #[test]
    fn a_saved_route_that_cannot_be_read_leaves_the_rest() {
        let (mut app, _, _) = between_addresses();
        let (ctx, mut time) = (egui::Context::default(), 0.0);
        let id = fetch(&mut app, &ctx, &mut time);
        let mut saved: serde_json::Value = serde_json::from_str(&app.save()).unwrap();
        let routes = saved["saved_routes"].as_array_mut().unwrap();
        routes.insert(0, serde_json::json!({"id": "fra en annen utgave"}));
        let app = App::new(
            all_packs(),
            Vec::new(),
            Vec::new(),
            Some(&saved.to_string()),
        );
        assert_eq!(app.settings.count, 4);
        let ids: Vec<&String> = app.settings.saved_routes.iter().map(|r| &r.id).collect();
        assert_eq!(ids, [&id]);
    }
}
