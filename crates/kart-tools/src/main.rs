//! Verktøy for kartdata: bygger kartpakker og tegner forhåndsvisninger.

mod offscreen;
mod pack;

use anyhow::{Context, Result, bail};

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("pack") => {
            let definition = args.get(2).context("mangler sti til datasettdefinisjon")?;
            let output = args.get(3).context("mangler sti til kartpakke")?;
            pack::build(definition, output)
        }
        Some("preview") => {
            let pack = args.get(2).context("mangler sti til kartpakke")?;
            let board = args.get(3).context("mangler brett")?;
            let output = args.get(4).context("mangler sti til png")?;
            let size = |i: usize, default: u32| {
                args.get(i).and_then(|s| s.parse().ok()).unwrap_or(default)
            };
            offscreen::preview(pack, board, output, size(5, 1400), size(6, 1400))
        }
        _ => bail!(
            "bruk: kart-tools pack <data/datasets/x.json> <ut.kartpack>\n      kart-tools preview <kartpakke> <brett> <ut.png> [bredde høyde]"
        ),
    }
}
