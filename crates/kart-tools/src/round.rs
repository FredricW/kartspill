//! Runder av hjørnene i linjene på kartet, så grenser og kyst ikke får
//! skarpe knekker.
//!
//! Hvert hjørne byttes mot en kort bue. Buen starter og slutter på den
//! gamle linjen et stykke fra hjørnet, så resten av linjen ligger der den
//! lå. Små hjørner får små buer, og de minste får stå.

use std::collections::{BTreeMap, HashMap};

type Point = [f64; 2];

/// Hjørner som svinger mindre enn dette, i radianer, får stå.
const MIN_TURN: f64 = 0.45;
/// Buen tar høyst denne delen av strekket fram til neste hjørne, så to
/// nabohjørner aldri møtes.
const MAX_SHARE: f64 = 1.0 / 3.0;
/// Hjørner der buen blir kortere enn denne delen av radien, får stå. De er
/// for små til å synes, og hvert avrundet hjørne koster punkter.
const MIN_SHARE: f64 = 0.4;
/// Buen kan gå forbi punkter der linjen svinger svakt, til linjen har
/// svingt så mye som dette til sammen, i radianer.
const MAX_BEND: f64 = 0.25;
/// Linjestykker kortere enn denne delen av radien slås sammen til ett punkt
/// før hjørnene rundes. En spiss er ofte to punkter tett i tett.
const MERGE_SHARE: f64 = 0.1;
/// Punkter som ligger nærmere linjen mellom naboene sine enn denne delen av
/// radien, fjernes før hjørnene rundes.
const FLAT_SHARE: f64 = 0.02;
/// En bue rundes ikke grovere enn denne delen av lengden sin, så små øyer
/// og land beholder formen.
const SIZE_SHARE: f64 = 1.0 / 6.0;
/// Vinkelen hvert punkt på buen høyst dekker, i radianer.
const STEP: f64 = 1.0;

/// Runder av alle buene i en topologi. En lukket bue som ingen andre buer
/// møter, for eksempel en øy, rundes hele veien rundt.
///
/// Der buer møtes, rundes de to som veier tyngst etter `ranks`, hvis resten
/// veier mindre. Fylkesgrensen blir da rund der en kommunegrense treffer
/// den, og kysten der en landegrense når sjøen. De andre buene flyttes så de
/// ender på den nye buen. Er flere like tunge, rundes bare en spiss mellom
/// to av dem, og ellers står møtepunktet fast.
///
/// Punktene ytterst på hver side av kartet står fast. Der er landet klippet
/// mot kanten av utsnittet, og kartet skal dekke det samme som før.
///
/// Et hjørne får stå hvis et annet punkt ligger i veien, så linjene ikke
/// kommer til å krysse hverandre. Til slutt letes det etter kryss likevel,
/// for der to linjer går tett i tett kan begge ha flyttet seg. Buene som
/// krysser, får da stå urørt.
pub fn round_arcs(arcs: &mut [Vec<Point>], ranks: &[u8], radius: f64) {
    if radius <= 0.0 {
        return;
    }
    let mut frozen = vec![false; arcs.len()];
    loop {
        let mut rounded = arcs.to_vec();
        round_unfrozen(&mut rounded, ranks, radius, &frozen);
        // Kryss mellom buer som alt står urørt, fantes fra før.
        let mut found = false;
        for arc in crossing_arcs(&rounded, radius) {
            found |= !std::mem::replace(&mut frozen[arc], true);
        }
        if !found {
            arcs.clone_from_slice(&rounded);
            return;
        }
    }
}

/// Runder av buene som ikke er merket i `frozen`. Møtepunktene til en
/// frossen bue står også.
fn round_unfrozen(arcs: &mut [Vec<Point>], ranks: &[u8], radius: f64, frozen: &[bool]) {
    // Endene i hvert møtepunkt, i fast rekkefølge så pakken blir lik hver
    // gang.
    let mut junctions: BTreeMap<[u64; 2], Vec<End>> = BTreeMap::new();
    for (arc, points) in arcs.iter().enumerate() {
        if points.len() < 2 {
            continue;
        }
        for last in [false, true] {
            let at = if last { points.len() - 1 } else { 0 };
            junctions
                .entry(key(points[at]))
                .or_default()
                .push(End { arc, last });
        }
    }
    // Først ryddes buene, så punkter som likevel skal bort, ikke står i
    // veien for buen i hjørnet ved siden av.
    let frame = Frame::around(arcs);
    let grid = Grid::new(arcs, radius);
    let tidied: Vec<Vec<Point>> = arcs
        .iter()
        .zip(frozen)
        .map(|(arc, &frozen)| {
            if frozen {
                return arc.clone();
            }
            let closed =
                arc.len() > 3 && arc.first() == arc.last() && junctions[&key(arc[0])].len() == 2;
            tidy(arc, radius, closed, &frame, &|triangle, own| {
                grid.blocked(triangle, own)
            })
        })
        .collect();
    let grid = Grid::new(&tidied, radius);
    let blocked = |triangle, own: &[Point]| grid.blocked(triangle, own);
    // Hvor langt inn fra hver ende buen i et møtepunkt kan gå.
    let mut room: Vec<[f64; 2]> = Vec::with_capacity(arcs.len());
    for ((arc, tidied), &frozen) in arcs.iter_mut().zip(&tidied).zip(frozen) {
        if frozen {
            room.push([0.0; 2]);
            continue;
        }
        let rounded = round_line(tidied, radius, &frame, &blocked);
        *arc = rounded.points;
        room.push(rounded.room);
    }
    for ends in junctions.values_mut() {
        let at = ends[0].inward(arcs).next();
        if ends.iter().any(|end| frozen[end.arc]) || at.is_none_or(|at| frame.holds(at)) {
            continue;
        }
        ends.sort_by_key(|end| std::cmp::Reverse(ranks[end.arc]));
        let heaviest = ends
            .iter()
            .take_while(|end| ranks[end.arc] == ranks[ends[0].arc])
            .count();
        let through = match heaviest {
            2 => [0, 1],
            // Mellom flere like tunge rundes bare en spiss: de to som ligger
            // nærmest hverandre, hvis vinkelen mellom dem er under 90°.
            3.. => match sharpest(arcs, &ends[..heaviest]) {
                Some(pair) => pair,
                None => continue,
            },
            _ => continue,
        };
        let [a, b] = through.map(|index| ends[index]);
        if a.arc == b.arc {
            continue;
        }
        let others: Vec<End> = (0..ends.len())
            .filter(|index| !through.contains(index))
            .map(|index| ends[index])
            .collect();
        let reach = radius
            .min(room[a.arc][usize::from(a.last)])
            .min(room[b.arc][usize::from(b.last)]);
        round_junction(arcs, [a, b], &others, radius, reach, &blocked);
    }
    for arc in arcs.iter_mut() {
        arc.dedup();
    }
}

/// Buene som krysser en annen bue eller seg selv.
fn crossing_arcs(arcs: &[Vec<Point>], cell: f64) -> Vec<usize> {
    // Linjestykkene i hver rute de går gjennom. Et langt linjestykke deles
    // i biter på høyst én rute, så det bare havner i rutene langs seg.
    let mut cells: HashMap<[i64; 2], Vec<(usize, [Point; 2])>> = HashMap::new();
    for (arc, points) in arcs.iter().enumerate() {
        for pair in points.windows(2) {
            let pieces = (distance(pair[0], pair[1]) / cell).ceil().max(1.0) as usize;
            let at = |piece: usize| {
                let t = piece as f64 / pieces as f64;
                [
                    pair[0][0] + (pair[1][0] - pair[0][0]) * t,
                    pair[0][1] + (pair[1][1] - pair[0][1]) * t,
                ]
            };
            let mut seen: Vec<[i64; 2]> = Vec::new();
            for piece in 0..pieces {
                let (from, to) = (at(piece), at(piece + 1));
                let range = |axis: usize| {
                    let (low, high) = (from[axis].min(to[axis]), from[axis].max(to[axis]));
                    (low / cell).floor() as i64..=(high / cell).floor() as i64
                };
                for x in range(0) {
                    for y in range(1) {
                        // Biten før kan ha lagt linjestykket i samme rute.
                        if !seen.contains(&[x, y]) {
                            cells
                                .entry([x, y])
                                .or_default()
                                .push((arc, [pair[0], pair[1]]));
                        }
                    }
                }
                seen = range(0)
                    .flat_map(|x| range(1).map(move |y| [x, y]))
                    .collect();
            }
        }
    }
    let mut crossing = vec![false; arcs.len()];
    for segments in cells.values() {
        for (index, (a, first)) in segments.iter().enumerate() {
            for (b, second) in &segments[index + 1..] {
                if crosses(*first, *second) {
                    crossing[*a] = true;
                    crossing[*b] = true;
                }
            }
        }
    }
    (0..arcs.len()).filter(|&arc| crossing[arc]).collect()
}

/// Runder av en enkelt linje som ikke deler punkter med andre, for eksempel
/// en vei. Endepunktene står fast.
pub fn round_open_line(points: &[Point], radius: f64) -> Vec<Point> {
    if radius <= 0.0 {
        return points.to_vec();
    }
    let (frame, free) = (Frame::NONE, |_, _: &[Point]| false);
    let tidied = tidy(points, radius, false, &frame, &free);
    let mut line = round_line(&tidied, radius, &frame, &free).points;
    line.dedup();
    line
}

/// De to endene med minst vinkel mellom seg, hvis den er spiss.
fn sharpest(arcs: &[Vec<Point>], ends: &[End]) -> Option<[usize; 2]> {
    let directions: Vec<Point> = ends
        .iter()
        .map(|end| {
            let mut points = end.inward(arcs);
            let (at, next) = (points.next()?, points.next()?);
            Some(direction(at, next))
        })
        .collect::<Option<_>>()?;
    let mut best = (0.0, None);
    for a in 0..ends.len() {
        for b in a + 1..ends.len() {
            let cosine = directions[a][0] * directions[b][0] + directions[a][1] * directions[b][1];
            if cosine > best.0 {
                best = (cosine, Some([a, b]));
            }
        }
    }
    best.1
}

/// Den ene enden av en bue.
#[derive(Clone, Copy)]
struct End {
    arc: usize,
    last: bool,
}

impl End {
    /// Punktene i buen fra denne enden og innover.
    fn inward(self, arcs: &[Vec<Point>]) -> Box<dyn Iterator<Item = Point> + '_> {
        let points = arcs[self.arc].iter().copied();
        if self.last {
            Box::new(points.rev())
        } else {
            Box::new(points)
        }
    }

    /// Bytter de `count` ytterste punktene mot `points`, som går utover mot
    /// enden.
    fn replace(
        self,
        arcs: &mut [Vec<Point>],
        count: usize,
        points: impl DoubleEndedIterator<Item = Point>,
    ) {
        let arc = &mut arcs[self.arc];
        if self.last {
            arc.truncate(arc.len() - count);
            arc.extend(points);
        } else {
            arc.splice(0..count, points.rev());
        }
    }
}

/// Runder av møtepunktet mellom de to buene i `through` og flytter endene i
/// `others` til midten av den nye buen. Buen går høyst `reach` inn på hver
/// av de to.
fn round_junction(
    arcs: &mut [Vec<Point>],
    through: [End; 2],
    others: &[End],
    radius: f64,
    reach: f64,
    blocked: &impl Fn([Point; 3], &[Point]) -> bool,
) {
    let sides = through.map(|end| end.inward(arcs).collect::<Vec<Point>>());
    let Some(corner) = round_corner(&sides[0], &sides[1], radius, reach, 2, blocked) else {
        return;
    };
    let junction = sides[0][0];
    let middle = corner.curve[corner.curve.len() / 2];
    // En bue som flyttes, kan ikke få sveipe over noe eller krysse den nye
    // buen. Da står møtepunktet som det er.
    let mut outline = vec![sides[0][corner.passed[0] + 1]];
    outline.extend(&corner.curve);
    outline.push(sides[1][corner.passed[1] + 1]);
    for other in others {
        let Some(neighbour) = other.inward(arcs).nth(1) else {
            return;
        };
        if blocked([neighbour, junction, middle], &[])
            || outline
                .windows(2)
                .any(|pair| crosses([neighbour, middle], [pair[0], pair[1]]))
        {
            return;
        }
    }
    let half = corner.curve.len() / 2;
    through[0].replace(
        arcs,
        corner.passed[0] + 1,
        corner.curve[..=half].iter().copied(),
    );
    through[1].replace(
        arcs,
        corner.passed[1] + 1,
        corner.curve[half..].iter().rev().copied(),
    );
    for other in others {
        other.replace(arcs, 1, std::iter::once(middle));
    }
}

/// Om to linjestykker krysser hverandre. At de deler et endepunkt, teller
/// ikke.
fn crosses([a, b]: [Point; 2], [c, d]: [Point; 2]) -> bool {
    side(a, b, c) * side(a, b, d) < 0.0 && side(c, d, a) * side(c, d, b) < 0.0
}

/// Hvilken side av linjen fra `from` til `to` punktet ligger på: positivt på
/// den ene, negativt på den andre.
fn side(from: Point, to: Point, point: Point) -> f64 {
    (to[0] - from[0]) * (point[1] - from[1]) - (to[1] - from[1]) * (point[0] - from[0])
}

fn distance(a: Point, b: Point) -> f64 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}

fn direction(from: Point, to: Point) -> Point {
    let length = distance(from, to);
    [(to[0] - from[0]) / length, (to[1] - from[1]) / length]
}

/// Vinkelen mellom to retninger, i radianer.
fn angle(a: Point, b: Point) -> f64 {
    (a[0] * b[1] - a[1] * b[0])
        .abs()
        .atan2(a[0] * b[0] + a[1] * b[1])
}

struct Rounded {
    points: Vec<Point>,
    /// Hvor langt inn fra første og siste punkt en bue i et møtepunkt kan
    /// gå uten å nå et avrundet hjørne.
    room: [f64; 2],
}

/// Linjen uten punktene som bare er i veien for avrundingen: de som ligger
/// på et rett strekk, og de som ligger tett i tett. `closed` sier at første
/// og siste punkt er det samme og ikke står fast. `blocked` sier om noe
/// annet enn linjens egne punkter ligger i en trekant.
fn tidy(
    points: &[Point],
    radius: f64,
    closed: bool,
    frame: &Frame,
    blocked: &impl Fn([Point; 3], &[Point]) -> bool,
) -> Vec<Point> {
    if points.len() < 3 {
        return points.to_vec();
    }
    // En lukket linje får begynne midt på det lengste linjestykket sitt. Der
    // er det ikke noe hjørne, så resten går som for en åpen linje.
    let points = if closed {
        from_longest_segment(points)
    } else {
        points.to_vec()
    };
    let scale = radius.min(length(&points) * SIZE_SHARE);
    let tidy = merge_short(
        &drop_flat(&points, scale * FLAT_SHARE, frame, blocked),
        scale * MERGE_SHARE,
        frame,
        blocked,
    );
    if tidy.len() < 3 { points } else { tidy }
}

fn length(points: &[Point]) -> f64 {
    points
        .windows(2)
        .map(|pair| distance(pair[0], pair[1]))
        .sum()
}

/// Runder av hjørnene i en ryddet linje. Endepunktene står fast.
fn round_line(
    tidy: &[Point],
    radius: f64,
    frame: &Frame,
    blocked: &impl Fn([Point; 3], &[Point]) -> bool,
) -> Rounded {
    let length = length(tidy);
    if tidy.len() < 3 {
        return Rounded {
            points: tidy.to_vec(),
            room: [length * MAX_SHARE; 2],
        };
    }
    let scale = radius.min(length * SIZE_SHARE);
    // Avstanden langs linjen til hvert punkt.
    let mut along = vec![0.0];
    for pair in tidy.windows(2) {
        along.push(along[along.len() - 1] + distance(pair[0], pair[1]));
    }
    // Hjørnene og punktene som står fast, med endene av linjen som grenser
    // på hver side.
    let mut bounds = vec![0];
    bounds.extend((1..tidy.len() - 1).filter(|&index| {
        let (before, here, after) = (tidy[index - 1], tidy[index], tidy[index + 1]);
        frame.holds(here)
            || (here != before
                && here != after
                && angle(direction(before, here), direction(here, after)) >= MIN_TURN)
    }));
    bounds.push(tidy.len() - 1);

    let mut out: Vec<Point> = Vec::with_capacity(tidy.len() * 2);
    let mut kept = 0; // første punkt som ikke er skrevet ut
    for window in bounds.windows(3) {
        let [previous, index, next] = [window[0], window[1], window[2]];
        if frame.holds(tidy[index]) {
            continue;
        }
        let reach = scale
            .min((along[index] - along[previous]) * MAX_SHARE)
            .min((along[next] - along[index]) * MAX_SHARE);
        let before: Vec<Point> = tidy[previous..=index].iter().rev().copied().collect();
        let Some(corner) = round_corner(&before, &tidy[index..=next], radius, reach, 1, blocked)
        else {
            continue;
        };
        out.extend(&tidy[kept..index - corner.passed[0]]);
        out.extend(corner.curve);
        kept = index + corner.passed[1] + 1;
    }
    out.extend(&tidy[kept..]);
    Rounded {
        points: out,
        room: [
            along[bounds[1]] * MAX_SHARE,
            (along[tidy.len() - 1] - along[bounds[bounds.len() - 2]]) * MAX_SHARE,
        ],
    }
}

/// Den lukkede linjen med start og slutt midt på det lengste linjestykket.
fn from_longest_segment(points: &[Point]) -> Vec<Point> {
    let ring = &points[..points.len() - 1];
    let longest = (0..ring.len())
        .max_by(|&a, &b| {
            let length = |index: usize| distance(ring[index], ring[(index + 1) % ring.len()]);
            length(a).total_cmp(&length(b))
        })
        .unwrap_or(0);
    let (from, to) = (ring[longest], ring[(longest + 1) % ring.len()]);
    let middle = [(from[0] + to[0]) / 2.0, (from[1] + to[1]) / 2.0];
    let mut out = vec![middle];
    out.extend((1..=ring.len()).map(|step| ring[(longest + step) % ring.len()]));
    out.push(middle);
    out
}

/// Fjerner punktene som ligger nærmere linjen mellom naboene sine enn
/// `limit`. Endepunktene står fast.
fn drop_flat(
    points: &[Point],
    limit: f64,
    frame: &Frame,
    blocked: &impl Fn([Point; 3], &[Point]) -> bool,
) -> Vec<Point> {
    let mut out = vec![points[0]];
    for pair in points[1..].windows(2) {
        let (before, here, after) = (out[out.len() - 1], pair[0], pair[1]);
        let length = distance(before, after);
        let offset = side(before, after, here).abs();
        // Punktet må også ligge mellom naboene, ikke bak en av dem.
        let between = (after[0] - before[0]) * (here[0] - before[0])
            + (after[1] - before[1]) * (here[1] - before[1]);
        let flat = offset < limit * length && between > 0.0 && between < length * length;
        if !flat || frame.holds(here) || blocked([before, here, after], &[]) {
            out.push(here);
        }
    }
    out.push(points[points.len() - 1]);
    out
}

/// Slår sammen de to punktene i hvert linjestykke kortere enn `limit` til
/// ett punkt midt mellom dem. Endepunktene står fast.
fn merge_short(
    points: &[Point],
    limit: f64,
    frame: &Frame,
    blocked: &impl Fn([Point; 3], &[Point]) -> bool,
) -> Vec<Point> {
    let mut out = vec![points[0]];
    let mut index = 1;
    while index < points.len() {
        let (here, before) = (points[index], out[out.len() - 1]);
        if index + 2 < points.len() {
            let (next, after) = (points[index + 1], points[index + 2]);
            let middle = [(here[0] + next[0]) / 2.0, (here[1] + next[1]) / 2.0];
            if distance(here, next) < limit
                && !frame.holds(here)
                && !frame.holds(next)
                && !blocked([before, here, middle], &[next])
                && !blocked([middle, next, after], &[here])
            {
                out.push(middle);
                index += 2;
                continue;
            }
        }
        out.push(here);
        index += 1;
    }
    out
}

struct Corner {
    /// Buen som erstatter hjørnet.
    curve: Vec<Point>,
    /// Hvor mange punkter buen går forbi på hver side av hjørnet. De
    /// fjernes sammen med hjørnet.
    passed: [usize; 2],
}

/// Buen som erstatter et hjørne, eller `None` hvis hjørnet skal stå.
/// `before` og `after` er linjen på hver side, begge fra hjørnet og utover.
/// Buen går høyst `reach` langs hver av dem, og antall linjestykker i den
/// går opp i `multiple`.
fn round_corner(
    before: &[Point],
    after: &[Point],
    radius: f64,
    mut reach: f64,
    multiple: usize,
    blocked: &impl Fn([Point; 3], &[Point]) -> bool,
) -> Option<Corner> {
    let corner = before[0];
    // Ligger noe i veien, prøves en mindre bue før hjørnet får stå.
    for _ in 0..3 {
        let (start, end) = (walk(before, reach), walk(after, reach));
        if start.gone.min(end.gone) < radius * MIN_SHARE {
            return None;
        }
        let turn = std::f64::consts::PI
            - angle(direction(corner, start.point), direction(corner, end.point));
        if turn < MIN_TURN {
            return None;
        }
        // Buen ligger inne i trekanten. Punktene den går forbi, ligger
        // mellom trekanten og den gamle linjen.
        let own: Vec<Point> = before[..=start.passed + 1]
            .iter()
            .chain(&after[..=end.passed + 1])
            .copied()
            .collect();
        let swept = [(before, &start), (after, &end)]
            .into_iter()
            .flat_map(|(line, reached)| {
                (1..=reached.passed).map(move |index| [reached.point, line[index], line[index - 1]])
            })
            .chain([[start.point, corner, end.point]])
            .any(|triangle| blocked(triangle, &own));
        if swept {
            reach /= 2.0;
            continue;
        }
        // En kvadratisk bézierkurve med hjørnet som kontrollpunkt.
        let steps = ((turn / STEP).ceil() as usize).next_multiple_of(multiple);
        let curve = (0..=steps)
            .map(|step| {
                let t = step as f64 / steps as f64;
                let (a, b, c) = ((1.0 - t) * (1.0 - t), 2.0 * t * (1.0 - t), t * t);
                [
                    a * start.point[0] + b * corner[0] + c * end.point[0],
                    a * start.point[1] + b * corner[1] + c * end.point[1],
                ]
            })
            .collect();
        return Some(Corner {
            curve,
            passed: [start.passed, end.passed],
        });
    }
    None
}

struct Reached {
    point: Point,
    /// Hvor mange punkter som ligger mellom hjørnet og `point`.
    passed: usize,
    /// Avstanden langs linjen fra hjørnet til `point`.
    gone: f64,
}

/// Går `reach` langs linjen fra det første punktet. Stopper før hvis linjen
/// svinger for mye på veien, eller tar slutt.
fn walk(line: &[Point], reach: f64) -> Reached {
    let (mut gone, mut bend) = (0.0, 0.0);
    for index in 0..line.len() - 1 {
        let (here, next) = (line[index], line[index + 1]);
        if index > 0 && here != line[index - 1] && here != next {
            bend += angle(direction(line[index - 1], here), direction(here, next));
        }
        let length = distance(here, next);
        // Siste punkt i linjen er neste hjørne eller enden, og står.
        let last = index + 2 == line.len();
        if bend > MAX_BEND || (last && gone + length <= reach) {
            return Reached {
                point: here,
                passed: index.saturating_sub(1),
                gone,
            };
        }
        if gone + length > reach {
            let t = (reach - gone) / length;
            return Reached {
                point: [
                    here[0] + (next[0] - here[0]) * t,
                    here[1] + (next[1] - here[1]) * t,
                ],
                passed: index,
                gone: reach,
            };
        }
        gone += length;
    }
    Reached {
        point: line[0],
        passed: 0,
        gone: 0.0,
    }
}

/// Ytterkanten av kartet: det minste og største punktene når langs hver
/// akse.
struct Frame([f64; 4]);

impl Frame {
    /// En kant ingen punkter ligger på.
    const NONE: Frame = Frame([f64::NAN; 4]);

    fn around(arcs: &[Vec<Point>]) -> Self {
        let mut frame = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        for point in arcs.iter().flatten() {
            frame = [
                frame[0].min(point[0]),
                frame[1].min(point[1]),
                frame[2].max(point[0]),
                frame[3].max(point[1]),
            ];
        }
        Self(frame)
    }

    fn holds(&self, point: Point) -> bool {
        let [min_x, min_y, max_x, max_y] = self.0;
        point[0] == min_x || point[0] == max_x || point[1] == min_y || point[1] == max_y
    }
}

fn key(point: Point) -> [u64; 2] {
    [point[0].to_bits(), point[1].to_bits()]
}

/// Alle punktene i topologien, lagt i ruter så de nær et hjørne er raske å
/// finne.
struct Grid {
    cell: f64,
    cells: HashMap<[i64; 2], Vec<Point>>,
}

impl Grid {
    fn new(arcs: &[Vec<Point>], cell: f64) -> Self {
        let mut cells: HashMap<[i64; 2], Vec<Point>> = HashMap::new();
        for point in arcs.iter().flatten() {
            cells
                .entry([
                    (point[0] / cell).floor() as i64,
                    (point[1] / cell).floor() as i64,
                ])
                .or_default()
                .push(*point);
        }
        Self { cell, cells }
    }

    /// Om et punkt ligger inne i trekanten, bortsett fra dem i `own`.
    /// Linjene i en topologi krysser ikke hverandre, så en linje kan bare
    /// komme inn i trekanten ved å ha et punkt der.
    fn blocked(&self, triangle: [Point; 3], own: &[Point]) -> bool {
        let range = |axis: usize| {
            let low = triangle.iter().map(|p| p[axis]).fold(f64::MAX, f64::min);
            let high = triangle.iter().map(|p| p[axis]).fold(f64::MIN, f64::max);
            (low / self.cell).floor() as i64..=(high / self.cell).floor() as i64
        };
        for x in range(0) {
            for y in range(1) {
                let Some(points) = self.cells.get(&[x, y]) else {
                    continue;
                };
                if points
                    .iter()
                    .any(|point| inside(*point, triangle) && !own.contains(point))
                {
                    return true;
                }
            }
        }
        false
    }
}

/// Om punktet ligger inne i trekanten. Punkter på kanten er ikke inne.
fn inside(point: Point, [a, b, c]: [Point; 3]) -> bool {
    let (ab, bc, ca) = (side(a, b, point), side(b, c, point), side(c, a, point));
    (ab > 0.0 && bc > 0.0 && ca > 0.0) || (ab < 0.0 && bc < 0.0 && ca < 0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runder av buene på et kart som er mye større enn dem, så ingen av
    /// punktene ligger på kanten av kartet.
    fn round_in_frame(arcs: &mut Vec<Vec<Point>>, ranks: &[u8], radius: f64) {
        arcs.push(vec![
            [-1000.0, -1000.0],
            [1000.0, -1000.0],
            [1000.0, 1000.0],
        ]);
        let ranks = [ranks, &[0]].concat();
        round_arcs(arcs, &ranks, radius);
        arcs.pop();
    }

    #[test]
    fn points_on_the_edge_of_the_map_stay() {
        // Landet er klippet mot kanten av utsnittet i x = 100.
        let before = vec![vec![[0.0, 50.0], [100.0, 50.0], [100.0, 0.0], [50.0, 0.0]]];
        let mut arcs = before.clone();
        round_arcs(&mut arcs, &[1], 10.0);
        assert_eq!(arcs, before);
    }

    #[test]
    fn a_corner_becomes_a_curve_between_the_old_segments() {
        let line = round_open_line(&[[0.0, 0.0], [100.0, 0.0], [100.0, 100.0]], 10.0);
        assert_eq!(line.first(), Some(&[0.0, 0.0]));
        assert_eq!(line.last(), Some(&[100.0, 100.0]));
        // Buen starter og slutter ti enheter fra hjørnet og går innenfor det.
        assert_eq!(line[1], [90.0, 0.0]);
        assert_eq!(line[line.len() - 2], [100.0, 10.0]);
        assert!(!line.contains(&[100.0, 0.0]));
        for point in &line[2..line.len() - 2] {
            assert!(point[0] > 90.0 && point[0] < 100.0 && point[1] > 0.0 && point[1] < 10.0);
        }
    }

    #[test]
    fn gentle_bends_and_short_segments_are_left_alone() {
        let gentle = [[0.0, 0.0], [100.0, 0.0], [200.0, 10.0]];
        assert_eq!(round_open_line(&gentle, 10.0), gentle);
        let short = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]];
        assert_eq!(round_open_line(&short, 10.0), short);
    }

    #[test]
    fn a_spike_made_of_two_close_points_is_rounded_as_one_corner() {
        let spike = [[0.0, 0.0], [49.5, 100.0], [50.5, 100.0], [100.0, 0.0]];
        let line = round_open_line(&spike, 20.0);
        assert!(line.len() > 4);
        assert!(line.iter().all(|point| point[1] < 100.0));
        assert_eq!(line.first(), Some(&[0.0, 0.0]));
        assert_eq!(line.last(), Some(&[100.0, 0.0]));
    }

    #[test]
    fn points_along_a_straight_stretch_do_not_shrink_the_curve() {
        let line = round_open_line(
            &[
                [0.0, 0.0],
                [95.0, 0.0],
                [100.0, 0.0],
                [100.0, 5.0],
                [100.0, 100.0],
            ],
            10.0,
        );
        assert_eq!(line[1], [90.0, 0.0]);
        assert_eq!(line[line.len() - 2], [100.0, 10.0]);
    }

    #[test]
    fn the_curve_goes_past_points_where_the_line_bends_gently() {
        // Høyre side av spissen er delt i korte stykker som svinger svakt.
        let line = round_open_line(
            &[
                [0.0, 0.0],
                [100.0, 0.0],
                [100.0, 4.0],
                [100.2, 8.0],
                [100.6, 12.0],
                [110.0, 100.0],
            ],
            10.0,
        );
        assert_eq!(line[1], [90.0, 0.0]);
        assert!(!line.contains(&[100.0, 4.0]) && !line.contains(&[100.2, 8.0]));
        assert!(line.contains(&[100.6, 12.0]));
    }

    #[test]
    fn a_small_island_keeps_its_shape() {
        let island = vec![[0.0, 0.0], [3.0, 0.0], [3.0, 3.0], [0.0, 3.0], [0.0, 0.0]];
        let mut arcs = vec![island.clone()];
        round_in_frame(&mut arcs, &[1], 100.0);
        for corner in &island {
            assert!(arcs[0].contains(corner));
        }
    }

    #[test]
    fn the_curve_takes_at_most_a_third_of_a_segment() {
        let line = round_open_line(&[[0.0, 0.0], [15.0, 0.0], [15.0, 90.0]], 10.0);
        assert_eq!(line[1], [10.0, 0.0]);
        assert_eq!(line[line.len() - 2], [15.0, 5.0]);
    }

    #[test]
    fn arcs_keep_their_ends_and_islands_are_rounded_all_the_way_round() {
        let border = vec![[0.0, 0.0], [100.0, 0.0], [100.0, 100.0]];
        let island = vec![
            [300.0, 300.0],
            [400.0, 300.0],
            [400.0, 400.0],
            [300.0, 400.0],
            [300.0, 300.0],
        ];
        let mut arcs = vec![border.clone(), island.clone()];
        round_in_frame(&mut arcs, &[1, 1], 10.0);
        assert_eq!(arcs[0].first(), border.first());
        assert_eq!(arcs[0].last(), border.last());
        assert_eq!(arcs[1].first(), arcs[1].last());
        for corner in &island {
            assert!(!arcs[1].contains(corner));
        }
    }

    #[test]
    fn a_closed_arc_that_meets_another_keeps_the_meeting_point() {
        let ring = vec![
            [0.0, 0.0],
            [100.0, 0.0],
            [100.0, 100.0],
            [0.0, 100.0],
            [0.0, 0.0],
        ];
        let spur = vec![[0.0, 0.0], [-100.0, -100.0]];
        let mut arcs = vec![ring, spur];
        round_in_frame(&mut arcs, &[1, 1], 10.0);
        assert_eq!(arcs[0].first(), Some(&[0.0, 0.0]));
        assert_eq!(arcs[0].last(), Some(&[0.0, 0.0]));
    }

    #[test]
    fn a_corner_with_another_line_inside_it_gets_a_smaller_curve_or_none() {
        let corner = vec![[0.0, 0.0], [100.0, 0.0], [100.0, 100.0]];
        // Ligger rett innenfor hjørnet, der buen ellers ville gått.
        let near = vec![[94.0, 2.0], [94.5, 2.5]];
        let mut arcs = vec![corner.clone(), near.clone()];
        round_in_frame(&mut arcs, &[1, 1], 10.0);
        assert_eq!(arcs[1], near);
        assert_eq!(arcs[0][1], [95.0, 0.0]);

        let touching = vec![[99.5, 0.2], [99.8, 0.5]];
        let mut arcs = vec![corner.clone(), touching];
        round_in_frame(&mut arcs, &[1, 1], 10.0);
        assert_eq!(arcs[0], corner);
    }

    /// En grense langs x-aksen med en knekk i origo, og en mindre grense som
    /// treffer knekken.
    fn junction(spur: Vec<[f64; 2]>) -> Vec<Vec<[f64; 2]>> {
        vec![
            vec![[-100.0, 100.0], [0.0, 0.0]],
            vec![[0.0, 0.0], [100.0, 100.0]],
            spur,
        ]
    }

    #[test]
    fn the_heavier_arcs_are_rounded_where_a_lighter_one_meets_them() {
        for spur in [
            vec![[0.0, -100.0], [0.0, 0.0]],
            vec![[0.0, 0.0], [0.0, 100.0]],
        ] {
            let mut arcs = junction(spur.clone());
            round_in_frame(&mut arcs, &[2, 2, 1], 10.0);
            // Alle tre møtes fortsatt i ett punkt, midt på den nye buen.
            let meeting = *arcs[0].last().unwrap();
            assert_eq!(meeting[0], 0.0);
            assert!((meeting[1] - 10.0 / 2f64.sqrt() / 2.0).abs() < 1e-9);
            assert_eq!(arcs[1][0], meeting);
            assert!(arcs[2].contains(&meeting));
            assert_eq!(arcs[2].len(), 2);
            assert!(arcs[0].len() > 2 && arcs[1].len() > 2);
            assert_eq!(arcs[0][0], [-100.0, 100.0]);
            assert_eq!(arcs[1].last(), Some(&[100.0, 100.0]));
        }
    }

    #[test]
    fn a_meeting_point_between_equals_stays() {
        let before = junction(vec![[0.0, -100.0], [0.0, 0.0]]);
        let mut arcs = before.clone();
        round_in_frame(&mut arcs, &[1, 1, 1], 10.0);
        assert_eq!(arcs, before);
    }

    #[test]
    fn a_meeting_point_stays_if_moving_an_arc_would_make_it_cross() {
        // Den lette buen går tett langs den ene tunge og ville krysset den
        // om enden ble flyttet inn på buen.
        let before = junction(vec![[-50.0, 49.0], [0.0, 0.0]]);
        let mut arcs = before.clone();
        round_in_frame(&mut arcs, &[2, 2, 1], 10.0);
        assert_eq!(arcs, before);
    }

    #[test]
    fn a_spike_between_equals_is_rounded() {
        let mut arcs = vec![
            vec![[-30.0, 100.0], [0.0, 0.0]],
            vec![[0.0, 0.0], [30.0, 100.0]],
            vec![[0.0, -100.0], [0.0, 0.0]],
        ];
        round_in_frame(&mut arcs, &[1, 1, 1], 10.0);
        let meeting = *arcs[2].last().unwrap();
        assert!(meeting[0].abs() < 1e-9 && meeting[1] > 0.0);
        assert_eq!(arcs[0].last(), Some(&meeting));
        assert_eq!(arcs[1][0], meeting);
        assert!(arcs[0].len() > 2 && arcs[1].len() > 2);
    }

    #[test]
    fn arcs_that_cross_are_found() {
        let arcs = vec![
            vec![[0.0, 0.0], [100.0, 0.0], [100.0, 100.0]],
            vec![[80.0, -20.0], [80.0, -1.0], [101.0, -1.0], [101.0, 100.0]],
        ];
        assert!(crossing_arcs(&arcs, 10.0).is_empty());
        let mut moved = arcs.clone();
        moved[0][1] = [102.0, -2.0];
        assert_eq!(crossing_arcs(&moved, 10.0), [0, 1]);
    }

    #[test]
    fn two_arcs_that_meet_alone_are_rounded_as_one_line() {
        let mut arcs = vec![
            vec![[0.0, 0.0], [100.0, 0.0]],
            vec![[100.0, 100.0], [100.0, 0.0]],
        ];
        round_in_frame(&mut arcs, &[1, 1], 10.0);
        assert_eq!(arcs[0].last(), arcs[1].last());
        assert_eq!(arcs[0][1], [90.0, 0.0]);
        assert_eq!(arcs[1][1], [100.0, 10.0]);
    }
}
