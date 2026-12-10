//! Flagg og våpen som bilder i grensesnittet. Et bilde pakkes ut og lastes
//! opp første gang det vises.

use std::collections::HashMap;

use egui::{Rect, Stroke, StrokeKind, vec2};
use kart_core::emblem::{Emblems, Kind, Set};
use kart_core::pack::Pack;

use crate::theme::Palette;

/// Ett bilde: filen, settet i filen og bildet i settet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Slot {
    file: u16,
    set: u16,
    image: u32,
}

/// Et bilde som er lastet opp og klart til å tegnes.
#[derive(Clone, Copy)]
pub struct Picture {
    id: egui::TextureId,
    size: egui::Vec2,
    /// Bildet fyller hele rektangelet sitt, som de fleste flagg.
    filled: bool,
}

/// Emblemene appen har, og teksturene til dem som er vist.
pub struct Gallery {
    files: Vec<Emblems>,
    /// `None` for et bilde som ikke lot seg pakke ut.
    textures: HashMap<Slot, Option<(egui::TextureHandle, bool)>>,
}

impl Gallery {
    pub fn new(files: Vec<Emblems>) -> Self {
        Self {
            files,
            textures: HashMap::new(),
        }
    }

    pub fn files(&self) -> &[Emblems] {
        &self.files
    }

    /// Bytter ut en fil, når bildene har kommet etter katalogen.
    pub fn replace(&mut self, file: usize, emblems: Emblems) {
        if let Some(slot) = self.files.get_mut(file) {
            *slot = emblems;
            self.textures.retain(|slot, _| slot.file as usize != file);
        }
    }

    /// Filene som har emblemer til datasettet, som nummer i [`Gallery::files`].
    pub fn files_for<'a>(&'a self, dataset: &'a str) -> impl Iterator<Item = usize> + 'a {
        self.files
            .iter()
            .enumerate()
            .filter(move |(_, file)| file.sets.iter().any(|set| set.dataset == dataset))
            .map(|(index, _)| index)
    }

    fn set(&self, dataset: &str, level: &str) -> Option<(u16, u16, &Set)> {
        self.files.iter().enumerate().find_map(|(file, emblems)| {
            let set = emblems
                .sets
                .iter()
                .position(|set| set.dataset == dataset && set.level == level)?;
            Some((file as u16, set as u16, &emblems.sets[set]))
        })
    }

    /// Hva slags emblemer nivået har, hvis det har noen.
    pub fn kind(&self, pack: &Pack, level: u32) -> Option<Kind> {
        let level = pack.levels.get(level as usize)?;
        Some(self.set(&pack.meta.dataset, &level.id)?.2.kind)
    }

    /// Bildet til hver forekomst på nivået. Et sted uten egne emblemer får
    /// det til enheten med samme kode, så en hovedstad får flagget til landet.
    pub fn slots(&self, pack: &Pack, level: u32) -> Vec<Option<Slot>> {
        let Some(asked) = pack.levels.get(level as usize) else {
            return Vec::new();
        };
        let none = vec![None; asked.features.len()];
        let slot_of = |set: (u16, u16, &Set), entity: &str| {
            let image = set
                .2
                .images
                .iter()
                .position(|image| image.entity == entity)?;
            Some(Slot {
                file: set.0,
                set: set.1,
                image: image as u32,
            })
        };
        if let Some(set) = self.set(&pack.meta.dataset, &asked.id) {
            return asked
                .features
                .iter()
                .map(|feature| slot_of(set, &feature.entity))
                .collect();
        }
        let (Some(_), Some(units)) = (asked.backdrop, pack.levels.first()) else {
            return none;
        };
        let Some(set) = self.set(&pack.meta.dataset, &units.id) else {
            return none;
        };
        // Kodene må være de samme på hele nivået. Ellers er de tall fra et
        // annet register, og et treff er tilfeldig.
        let unit_of = |code: &str| units.features.iter().find(|unit| unit.code == code);
        let matched: Option<Vec<_>> = asked
            .features
            .iter()
            .map(|feature| unit_of(&feature.code))
            .collect();
        match matched {
            Some(units) => units
                .into_iter()
                .map(|unit| slot_of(set, &unit.entity))
                .collect(),
            None => none,
        }
    }

    /// Bildet, lastet opp hvis det ikke er det fra før.
    pub fn picture(&mut self, ctx: &egui::Context, slot: Slot) -> Option<Picture> {
        let files = &self.files;
        let entry = self.textures.entry(slot).or_insert_with(|| {
            let image = files
                .get(slot.file as usize)?
                .sets
                .get(slot.set as usize)?
                .images
                .get(slot.image as usize)?;
            let rgba = decode(&image.png, image.width as usize, image.height as usize)?;
            let corners = [
                0,
                image.width as usize - 1,
                rgba.len() / 4 - image.width as usize,
                rgba.len() / 4 - 1,
            ];
            let filled = corners.iter().all(|corner| rgba[corner * 4 + 3] == 255);
            let size = [image.width as usize, image.height as usize];
            let pixels = egui::ColorImage::from_rgba_unmultiplied(size, &rgba);
            let name = format!("emblem {} {} {}", slot.file, slot.set, slot.image);
            Some((
                ctx.load_texture(name, pixels, egui::TextureOptions::LINEAR),
                filled,
            ))
        });
        let (texture, filled) = entry.as_ref()?;
        Some(Picture {
            id: texture.id(),
            size: texture.resolution_vec2(),
            filled: *filled,
        })
    }
}

impl Picture {
    /// Størrelsen bildet får når det skal få plass i `frame`.
    pub fn fit(&self, frame: egui::Vec2) -> egui::Vec2 {
        self.size * (frame.x / self.size.x).min(frame.y / self.size.y)
    }

    /// Tegner bildet så stort som mulig midt i `rect`. Et bilde som fyller
    /// rektangelet sitt får en tynn kant, så et hvitt flagg synes på lys bunn.
    pub fn paint(&self, painter: &egui::Painter, rect: Rect, palette: &Palette) {
        let place = Rect::from_center_size(rect.center(), self.fit(rect.size()));
        let uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
        painter.image(self.id, place, uv, egui::Color32::WHITE);
        if self.filled {
            painter.rect_stroke(
                place,
                0.0,
                Stroke::new(1.0, palette.card_line),
                StrokeKind::Outside,
            );
        }
    }
}

/// Plass til et bilde i en rad, og bildet tegnet i den.
pub fn show(ui: &mut egui::Ui, picture: Picture, frame: egui::Vec2, palette: &Palette) {
    let size = picture.fit(frame);
    let (rect, _) = ui.allocate_exact_size(vec2(size.x, frame.y), egui::Sense::hover());
    picture.paint(ui.painter(), rect, palette);
}

/// Pakker ut en PNG til fire kanaler på åtte biter. `None` når bildet er
/// skadet eller har en annen størrelse enn filen sier.
fn decode(bytes: &[u8], width: usize, height: usize) -> Option<Vec<u8>> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(
        png::Transformations::EXPAND | png::Transformations::STRIP_16 | png::Transformations::ALPHA,
    );
    let mut reader = decoder.read_info().ok()?;
    let mut data = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut data).ok()?;
    data.truncate(info.buffer_size());
    let rgba = match info.color_type {
        png::ColorType::Rgba => data,
        png::ColorType::GrayscaleAlpha => data
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|&[gray, alpha]| [gray, gray, gray, alpha])
            .collect(),
        _ => return None,
    };
    let fits = info.width as usize == width && info.height as usize == height && width > 0;
    (fits && rgba.len() == width * height * 4).then_some(rgba)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn folder<T>(name: &str, decode: impl Fn(&[u8]) -> T) -> Vec<T> {
        let folder = format!("{}/../../assets/{name}", env!("CARGO_MANIFEST_DIR"));
        let mut paths: Vec<_> = std::fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        paths.sort();
        paths
            .iter()
            .map(|path| decode(&std::fs::read(path).unwrap()))
            .collect()
    }

    fn shipped() -> (Vec<Pack>, Gallery) {
        let packs = folder("packs", |bytes| Pack::decode(bytes).unwrap());
        let files = folder("emblems", |bytes| Emblems::decode(bytes).unwrap());
        (packs, Gallery::new(files))
    }

    #[test]
    fn every_shipped_picture_can_be_unpacked() {
        let (_, gallery) = shipped();
        for set in gallery.files().iter().flat_map(|file| &file.sets) {
            for image in &set.images {
                let rgba = decode(&image.png, image.width as usize, image.height as usize);
                assert!(rgba.is_some(), "{} i {} er skadet", image.entity, set.level);
            }
        }
    }

    /// Et brett som spør med flagg eller våpen, viser navnet i stedet når
    /// bildet mangler. Da er spørsmålet et annet enn det spilleren ba om.
    #[test]
    fn everything_asked_about_with_a_picture_has_one() {
        let (packs, gallery) = shipped();
        let mut sets = 0;
        for pack in &packs {
            for board in &pack.boards {
                if gallery.kind(pack, board.level).is_none() {
                    continue;
                }
                sets += 1;
                let slots = gallery.slots(pack, board.level);
                for &feature in &board.features {
                    let name = &pack.levels[board.level as usize].features[feature as usize].names;
                    assert!(
                        slots[feature as usize].is_some(),
                        "{} på brettet {} mangler bilde",
                        name.nb,
                        board.id
                    );
                }
            }
        }
        assert!(sets > 0, "ingen brett har flagg eller våpen");
    }

    #[test]
    fn a_capital_borrows_the_flag_of_its_country() {
        let (packs, gallery) = shipped();
        let world = packs
            .iter()
            .find(|pack| pack.meta.dataset == "verden")
            .unwrap();
        let capitals = world
            .levels
            .iter()
            .position(|level| level.id == "hovedstad")
            .unwrap();
        let oslo = world.levels[capitals]
            .features
            .iter()
            .position(|feature| feature.code == "NO")
            .unwrap();
        let norway = world.levels[0]
            .features
            .iter()
            .position(|feature| feature.code == "NO")
            .unwrap();
        let borrowed = gallery.slots(world, capitals as u32)[oslo];
        assert!(borrowed.is_some());
        assert_eq!(borrowed, gallery.slots(world, 0)[norway]);
        // Byene i Norge har koder fra et annet register enn kommunene.
        let norge = packs
            .iter()
            .find(|pack| pack.meta.dataset == "norge")
            .unwrap();
        let towns = norge
            .levels
            .iter()
            .position(|level| level.id == "by")
            .unwrap();
        assert!(
            gallery
                .slots(norge, towns as u32)
                .iter()
                .all(Option::is_none)
        );
    }
}
