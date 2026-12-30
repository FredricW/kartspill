//! Pakker et rutenett med tall så det tar liten plass, mot at tallene blir
//! litt unøyaktige. Høydene i 3D lagres slik.
//!
//! Tallene gjøres om med CDF 9/7, den samme bølgetransformen som i JPEG 2000,
//! og rundes av til hele trinn. Der terrenget er jevnt, blir nesten alt null.
//! Resten kodes bit for bit med en aritmetisk koder som lærer av tallene
//! rundt hvor sannsynlig hver bit er. Feilen er en myk ujevnhet på rundt en
//! tredel av et trinn, ikke trappetrinn, så skyggene tåler den.

/// Så mange ganger halveres rutenettet.
const LEVELS: usize = 4;
/// Rutene kodes i blokker med så lange sider. En blokk med bare nuller tar
/// nesten ingen plass og er rask å lese.
const BLOCK: usize = 16;

// Stegene i CDF 9/7.
const LIFTS: [f32; 4] = [-1.586_134_3, -0.052_980_12, 0.882_911_1, 0.443_506_85];
const SCALE: f32 = 1.149_604_4;

/// Pakker `values`, som ligger rad for rad. `step` er trinnet de rundes av
/// til. Et rutenett med bare nuller gir ingen bytes.
///
/// # Panics
///
/// Når `values` ikke fyller rutenettet.
pub fn pack(size: [u32; 2], values: &[f32], step: f32) -> Vec<u8> {
    let size = size.map(|side| side as usize);
    assert_eq!(size[0] * size[1], values.len());
    let mut plane = values.to_vec();
    let bands = split(size);
    for &[width, height] in &bands {
        let mut line = Vec::new();
        for y in 0..height {
            forward(&mut plane, y * size[0], 1, width, &mut line);
        }
        for x in 0..width {
            forward(&mut plane, x, size[0], height, &mut line);
        }
    }
    let steps: Vec<i32> = plane
        .iter()
        // Tall nær null rundes ned. De koster mest mot det de gir.
        .map(|value| ((value / step).abs() + 0.35).floor() as i32 * value.signum() as i32)
        .collect();
    if steps.iter().all(|&step| step == 0) {
        return Vec::new();
    }
    let mut coder = Encoder::new();
    let mut models = Models::new();
    walk(size, &bands, |block, band| {
        let any = block.cells(size[0]).any(|at| steps[at] != 0);
        coder.bit(models.block(band), any);
        if any {
            for at in block.cells(size[0]) {
                let near = near(&steps, at, size[0], &block);
                models.write(&mut coder, band, near, steps[at]);
            }
        }
    });
    coder.finish()
}

/// Pakker ut det [`pack`] laget med samme størrelse og trinn. Ødelagte bytes
/// gir feil tall, men aldri panikk.
pub fn unpack(size: [u32; 2], bytes: &[u8], step: f32) -> Vec<f32> {
    let size = size.map(|side| side as usize);
    let mut plane = vec![0.0; size[0] * size[1]];
    if bytes.is_empty() {
        return plane;
    }
    let bands = split(size);
    let mut steps = vec![0; plane.len()];
    let mut coder = Decoder::new(bytes);
    let mut models = Models::new();
    walk(size, &bands, |block, band| {
        if coder.bit(models.block(band)) {
            for at in block.cells(size[0]) {
                let near = near(&steps, at, size[0], &block);
                let value = models.read(&mut coder, band, near);
                steps[at] = value;
                plane[at] = value as f32 * step;
            }
        }
    });
    let mut lines = Vec::new();
    for &[width, height] in bands.iter().rev() {
        backward_columns(&mut plane, size[0], width, height, &mut lines);
        for y in 0..height {
            backward(&mut plane[y * size[0]..][..width], &mut lines);
        }
    }
    plane
}

/// Størrelsen på det som deles i hvert steg, fra hele rutenettet og innover.
fn split(size: [usize; 2]) -> Vec<[usize; 2]> {
    std::iter::successors(Some(size), |size| Some(size.map(|side| side.div_ceil(2))))
        .take_while(|size| size[0] > 1 && size[1] > 1)
        .take(LEVELS)
        .collect()
}

/// Ruten på den andre siden av kanten, når rekken speiles der.
fn mirrored(index: isize, length: usize) -> usize {
    let last = length as isize - 1;
    let index = index.abs();
    (if index > last {
        2 * last - index
    } else {
        index
    })
    .max(0) as usize
}

/// Ett steg for annenhver rute, fra rutene på hver side.
fn lift(line: &mut [f32], first: usize, factor: f32) {
    let length = line.len();
    for at in (first..length).step_by(2) {
        let sides =
            line[mirrored(at as isize - 1, length)] + line[mirrored(at as isize + 1, length)];
        line[at] += factor * sides;
    }
}

fn forward(plane: &mut [f32], start: usize, stride: usize, length: usize, line: &mut Vec<f32>) {
    line.clear();
    line.extend((0..length).map(|index| plane[start + index * stride]));
    for (number, factor) in LIFTS.into_iter().enumerate() {
        lift(line, 1 - number % 2, factor);
    }
    // Det grove legges først og det fine etter.
    let coarse = length.div_ceil(2);
    for (index, value) in line.iter().enumerate() {
        let (at, value) = if index % 2 == 0 {
            (index / 2, value * SCALE)
        } else {
            (coarse + index / 2, value / SCALE)
        };
        plane[start + at * stride] = value;
    }
}

fn backward(row: &mut [f32], line: &mut Vec<f32>) {
    let coarse = row.len().div_ceil(2);
    line.clear();
    line.extend((0..row.len()).map(|index| {
        if index % 2 == 0 {
            row[index / 2] / SCALE
        } else {
            row[coarse + index / 2] * SCALE
        }
    }));
    for (number, factor) in LIFTS.into_iter().enumerate().rev() {
        lift(line, 1 - number % 2, -factor);
    }
    row.copy_from_slice(line);
}

/// Alle kolonnene samtidig, rad for rad. Det er mye raskere enn én kolonne om
/// gangen, for da ligger tallene etter hverandre i minnet.
fn backward_columns(
    plane: &mut [f32],
    stride: usize,
    width: usize,
    height: usize,
    lines: &mut Vec<f32>,
) {
    let coarse = height.div_ceil(2);
    lines.clear();
    for y in 0..height {
        let (from, scale) = if y % 2 == 0 {
            (y / 2, 1.0 / SCALE)
        } else {
            (coarse + y / 2, SCALE)
        };
        let row = &plane[from * stride..][..width];
        lines.extend(row.iter().map(|value| value * scale));
    }
    for (number, factor) in LIFTS.into_iter().enumerate().rev() {
        for y in (1 - number % 2..height).step_by(2) {
            let [above, below] = [-1, 1].map(|side| mirrored(y as isize + side, height) * width);
            for x in 0..width {
                let sides = lines[above + x] + lines[below + x];
                lines[y * width + x] -= factor * sides;
            }
        }
    }
    for (y, line) in lines.chunks_exact(width).enumerate() {
        plane[y * stride..][..width].copy_from_slice(line);
    }
}

/// En del av et bånd, fra og med `start` til `end`.
struct Block {
    start: [usize; 2],
    end: [usize; 2],
}

impl Block {
    fn cells(&self, stride: usize) -> impl Iterator<Item = usize> + use<> {
        let ([left, top], [right, bottom]) = (self.start, self.end);
        (top..bottom).flat_map(move |y| (left..right).map(move |x| y * stride + x))
    }
}

/// Går gjennom alle blokkene, fra det groveste båndet til det fineste. `band`
/// er nummeret på modellene et bånd bruker.
fn walk(size: [usize; 2], bands: &[[usize; 2]], mut visit: impl FnMut(Block, usize)) {
    let mut region = |start: [usize; 2], end: [usize; 2], band: usize| {
        for top in (start[1]..end[1]).step_by(BLOCK) {
            for left in (start[0]..end[0]).step_by(BLOCK) {
                let block = Block {
                    start: [left, top],
                    end: [(left + BLOCK).min(end[0]), (top + BLOCK).min(end[1])],
                };
                visit(block, band);
            }
        }
    };
    let innermost = bands
        .last()
        .map_or(size, |size| size.map(|side| side.div_ceil(2)));
    region([0, 0], innermost, 0);
    for (level, &[width, height]) in bands.iter().enumerate().rev() {
        let [x, y] = [width.div_ceil(2), height.div_ceil(2)];
        region([x, 0], [width, y], 1 + 2 * level);
        region([0, y], [x, height], 1 + 2 * level);
        region([x, y], [width, height], 2 + 2 * level);
    }
}

/// Hvor store tallene som alt er lest rundt en rute er. Bare rutene i den
/// samme blokken er med, for leseren har ikke kommet til neste blokk ennå.
fn near(steps: &[i32], at: usize, stride: usize, Block { start, end }: &Block) -> usize {
    let (x, y) = (at % stride, at / stride);
    let read = |there: bool, at: usize| if there { steps[at].unsigned_abs() } else { 0 };
    let left = read(x > start[0], at.wrapping_sub(1));
    let above = read(y > start[1], at.wrapping_sub(stride));
    let corner = read(x > start[0] && y > start[1], at.wrapping_sub(stride + 1));
    let next = read(y > start[1] && x + 1 < end[0], at.wrapping_sub(stride - 1));
    match 2 * (left + above) + corner + next {
        sum @ 0..=4 => sum as usize,
        5..=6 => 5,
        7..=9 => 6,
        10..=14 => 7,
        15..=24 => 8,
        25..=48 => 9,
        _ => 10,
    }
}

const BANDS: usize = 1 + 2 * LEVELS;
const NEAR: usize = 11;
/// Så store tall telles bit for bit. Større tall får resten skrevet rett ut.
const COUNTED: usize = 14;

/// Sannsynligheten for at en bit er null, som to anslag: ett som lærer fort
/// og ett som lærer sakte.
#[derive(Clone, Copy)]
struct Model([u16; 2]);

impl Model {
    const NEW: Self = Self([1 << 15; 2]);

    /// Andelen av 4096.
    fn zero(self) -> u32 {
        ((u32::from(self.0[0]) + u32::from(self.0[1])) >> 5).clamp(32, 4064)
    }

    fn learn(&mut self, bit: bool) {
        for (part, rate) in self.0.iter_mut().zip([4, 7]) {
            if bit {
                *part -= *part >> rate;
            } else {
                *part += (u16::MAX - *part) >> rate;
            }
        }
    }
}

struct Models {
    blocks: [Model; BANDS],
    counts: Vec<[[Model; COUNTED]; NEAR]>,
}

impl Models {
    fn new() -> Self {
        Self {
            blocks: [Model::NEW; BANDS],
            counts: vec![[[Model::NEW; COUNTED]; NEAR]; BANDS],
        }
    }

    fn block(&mut self, band: usize) -> &mut Model {
        &mut self.blocks[band]
    }

    fn write(&mut self, coder: &mut Encoder, band: usize, near: usize, value: i32) {
        let size = value.unsigned_abs() as usize;
        let counts = &mut self.counts[band][near];
        for (count, model) in counts.iter_mut().enumerate() {
            coder.bit(model, size > count);
            if size <= count {
                break;
            }
        }
        if size >= COUNTED {
            // Antall biter i resten, og så bitene.
            let rest = (size - COUNTED + 1) as u32;
            let bits = 31 - rest.leading_zeros();
            (0..bits).for_each(|_| coder.even(true));
            coder.even(false);
            (0..bits)
                .rev()
                .for_each(|bit| coder.even(rest >> bit & 1 == 1));
        }
        if size > 0 {
            coder.even(value < 0);
        }
    }

    fn read(&mut self, coder: &mut Decoder, band: usize, near: usize) -> i32 {
        let counts = &mut self.counts[band][near];
        let mut size = 0;
        for model in counts {
            if !coder.bit(model) {
                break;
            }
            size += 1;
        }
        if size == COUNTED as i32 {
            let mut bits = 0;
            while bits < 24 && coder.even() {
                bits += 1;
            }
            let rest = (0..bits).fold(1, |rest, _| rest << 1 | i32::from(coder.even()));
            size += rest - 1;
        }
        if size > 0 && coder.even() {
            -size
        } else {
            size
        }
    }
}

/// Den aritmetiske koderen fra LZMA.
struct Encoder {
    low: u64,
    range: u32,
    held: u8,
    waiting: u64,
    bytes: Vec<u8>,
}

impl Encoder {
    fn new() -> Self {
        Self {
            low: 0,
            range: u32::MAX,
            held: 0,
            waiting: 1,
            bytes: Vec::new(),
        }
    }

    fn bit(&mut self, model: &mut Model, bit: bool) {
        self.part((self.range >> 12) * model.zero(), bit);
        model.learn(bit);
    }

    /// En bit som er null like ofte som en.
    fn even(&mut self, bit: bool) {
        self.part(self.range >> 1, bit);
    }

    fn part(&mut self, bound: u32, bit: bool) {
        if bit {
            self.low += u64::from(bound);
            self.range -= bound;
        } else {
            self.range = bound;
        }
        while self.range < 1 << 24 {
            self.range <<= 8;
            self.shift();
        }
    }

    fn shift(&mut self) {
        // En byte kan ennå endres av en mente, så den holdes igjen.
        if self.low < 0xff00_0000 || self.low > u64::from(u32::MAX) {
            let carry = (self.low >> 32) as u8;
            self.bytes.push(self.held.wrapping_add(carry));
            for _ in 1..self.waiting {
                self.bytes.push(0xff_u8.wrapping_add(carry));
            }
            self.waiting = 0;
            self.held = (self.low >> 24) as u8;
        }
        self.waiting += 1;
        self.low = (self.low & 0x00ff_ffff) << 8;
    }

    fn finish(mut self) -> Vec<u8> {
        (0..5).for_each(|_| self.shift());
        // Den første byten er alltid null, og leseren fyller på med nuller.
        self.bytes.remove(0);
        while self.bytes.last() == Some(&0) {
            self.bytes.pop();
        }
        self.bytes
    }
}

struct Decoder<'a> {
    bytes: std::slice::Iter<'a, u8>,
    range: u32,
    code: u32,
}

impl<'a> Decoder<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        let mut decoder = Self {
            bytes: bytes.iter(),
            range: u32::MAX,
            code: 0,
        };
        (0..4).for_each(|_| decoder.shift());
        decoder
    }

    fn shift(&mut self) {
        self.code = self.code << 8 | u32::from(self.bytes.next().copied().unwrap_or(0));
    }

    fn bit(&mut self, model: &mut Model) -> bool {
        let bit = self.part((self.range >> 12) * model.zero());
        model.learn(bit);
        bit
    }

    fn even(&mut self) -> bool {
        self.part(self.range >> 1)
    }

    fn part(&mut self, bound: u32) -> bool {
        let bit = self.code >= bound;
        if bit {
            self.code -= bound;
            self.range -= bound;
        } else {
            self.range = bound;
        }
        while self.range < 1 << 24 {
            self.range <<= 8;
            self.shift();
        }
        bit
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Åser med noen spisse topper, og flatt nederst.
    fn hills([width, height]: [u32; 2]) -> Vec<f32> {
        (0..width * height)
            .map(|at| {
                let (x, y) = ((at % width) as f32, (at / width) as f32);
                let rolling = (x * 0.11).sin() * (y * 0.07).cos() * 400.0 + 400.0;
                let peak = 900.0 - 60.0 * (x - 30.0).hypot(y - 20.0);
                let flat = (height as f32 * 0.8 - y).clamp(0.0, 1.0);
                (rolling + peak.max(0.0)) * flat
            })
            .collect()
    }

    #[test]
    fn values_survive_within_the_step() {
        for size in [[64, 64], [61, 47], [256, 17], [3, 2], [1, 9], [1, 1]] {
            let values = hills(size);
            for step in [1.0, 8.0] {
                let back = unpack(size, &pack(size, &values, step), step);
                let error = |a: &[f32]| {
                    let squares = a.iter().zip(&values).map(|(a, b)| (a - b).powi(2));
                    (squares.sum::<f32>() / values.len() as f32).sqrt()
                };
                assert!(error(&back) < 0.7 * step, "{size:?}: {}", error(&back));
            }
        }
    }

    #[test]
    fn smooth_ground_takes_little_room_and_no_ground_takes_none() {
        let size = [256, 256];
        assert!(pack(size, &hills(size), 8.0).len() < 256 * 256 / 8);
        assert!(pack(size, &vec![0.0; 256 * 256], 8.0).is_empty());
        assert_eq!(unpack([4, 4], &[], 8.0), [0.0; 16]);
    }

    #[test]
    fn large_values_and_broken_bytes_are_read() {
        let values: Vec<f32> = (0..64 * 64)
            .map(|at| if at % 97 == 0 { 9000.0 } else { 0.0 })
            .collect();
        let bytes = pack([64, 64], &values, 0.5);
        let back = unpack([64, 64], &bytes, 0.5);
        assert!(back.iter().zip(&values).all(|(a, b)| (a - b).abs() < 3.0));
        for broken in [&bytes[..bytes.len() / 2], &[0xff; 40], &[7; 3]] {
            assert_eq!(unpack([64, 64], broken, 0.5).len(), 64 * 64);
        }
    }
}
