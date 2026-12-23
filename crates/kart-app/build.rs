//! Lager lista over datafilene appen har med seg: kartpakker, terrenglag og
//! emblemer.
//!
//! På skrivebord og iOS bygges filene inn hele. På web bygges bare katalogene
//! inn, altså det menyene trenger, og appen henter resten når den har startet.
//! Da kommer forsiden fram uten å vente på flere megabyte med kart. Hver fil
//! får fingeravtrykket sitt i adressen, så en ny utgave aldri forveksles med
//! en gammel i et mellomlager.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::{env, fs};

use kart_core::emblem::Emblems;
use kart_core::pack::{Pack, fingerprint};
use kart_core::terrain::Terrain;

/// Filene i `assets`, i den rekkefølgen appen leser dem.
const PACKS: &[&str] = &[
    "packs/verden-2026.kartpack",
    "packs/usa-2026.kartpack",
    "packs/norge-2026.kartpack",
    "packs/norge-bydeler-2026.kartpack",
    "packs/norge-natur-2026.kartpack",
    "packs/verden-natur-2026.kartpack",
    "packs/svalbard-2026.kartpack",
];
const TERRAIN: &[&str] = &[
    "terrain/verden.kartterreng",
    "terrain/usa.kartterreng",
    "terrain/norge.kartterreng",
    "terrain/norge-bydeler.kartterreng",
    "terrain/verden-natur.kartterreng",
    "terrain/svalbard.kartterreng",
];
const EMBLEMS: &[&str] = &["emblems/verden.kartemblem", "emblems/norge.kartemblem"];

/// Lager katalogen til en fil: filen uten geometri og bilder.
type Catalog = fn(&[u8]) -> Vec<u8>;

fn main() {
    let assets = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../assets");
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let web = env::var("CARGO_CFG_TARGET_ARCH").unwrap() == "wasm32";
    println!("cargo::rerun-if-changed=build.rs");

    let mut code = String::new();
    let kinds: [(&str, &[&str], Catalog); 3] = [
        ("PACKS", PACKS, |bytes| {
            Pack::decode(bytes).unwrap().catalog().encode()
        }),
        ("TERRAIN", TERRAIN, |bytes| {
            Terrain::decode(bytes).unwrap().catalog().encode()
        }),
        ("EMBLEMS", EMBLEMS, |bytes| {
            Emblems::decode(bytes).unwrap().catalog().encode()
        }),
    ];
    for (name, files, catalog) in kinds {
        writeln!(code, "pub static {name}: &[Asset] = &[").unwrap();
        for file in files {
            let path = assets.join(file).canonicalize().unwrap();
            println!("cargo::rerun-if-changed={}", path.display());
            if web {
                let bytes = fs::read(&path).unwrap();
                let built = out.join(file.replace('/', "-"));
                fs::write(&built, catalog(&bytes)).unwrap();
                let print = fingerprint(&bytes);
                writeln!(
                    code,
                    "    Asset {{ bytes: include_bytes!({built:?}), \
                     url: \"assets/{file}?v={print:016x}\", fingerprint: {print:#x} }},"
                )
                .unwrap();
            } else {
                writeln!(code, "    Asset {{ bytes: include_bytes!({path:?}) }},").unwrap();
            }
        }
        writeln!(code, "];").unwrap();
    }
    fs::write(out.join("assets.rs"), code).unwrap();
}
