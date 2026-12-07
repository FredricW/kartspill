# Kommandoer for utvikling. Kjør `just` for å se listen.
default:
    @just --list

# Starter spillet på skrivebordet.
run:
    cargo run --release -p kart-app

# Starter spillet i iOS-simulatoren.
ios-sim device="iPhone 17 Pro":
    platforms/ios/run-simulator.sh "{{device}}"

# Bygger web-versjonen og serverer den.
web:
    cd platforms/web && trunk serve --release

test:
    cargo test --workspace

# Det CI kjører, pluss byggene for web og iOS.
check:
    cargo fmt --all --check
    cargo clippy --workspace --all-targets -- -D warnings
    cargo test --workspace
    cargo check -p kart-app --target wasm32-unknown-unknown
    cargo check -p kart-app --target aarch64-apple-ios

# Tegner et brett til bilde uten skjerm og måler GPU-tid.
preview pack board out="target/preview.png":
    cargo run --release -p kart-tools -- preview assets/packs/{{pack}}.kartpack {{board}} {{out}}

# Henter kildedataene til .cache/sources. Trengs bare når kartdata skal bygges.
data-fetch:
    mkdir -p .cache/sources/ne .cache/sources/ne_places .cache/sources/stedsnavn .cache/sources/fjordkatalogen
    cd .cache/sources && curl -sSf -o n1000.zip https://nedlasting.geonorge.no/geonorge/Basisdata/N1000Kartdata/FGDB/Basisdata_0000_Norge_25833_N1000Kartdata_FGDB.zip && unzip -o -q n1000.zip
    cd .cache/sources && curl -sSf -o stedsnavn.zip https://nedlasting.geonorge.no/geonorge/Basisdata/Stedsnavn/FGDB/Basisdata_0000_Norge_25833_Stedsnavn_FGDB.zip && unzip -o -q stedsnavn.zip -d stedsnavn
    cd .cache/sources && curl -sSf -o fjordkatalogen.zip "https://kart.miljodirektoratet.no/geoserver/fjordkatalogen/ows?service=WFS&version=1.0.0&request=GetFeature&typeName=fjordkatalogen_omrade&outputformat=SHAPE-ZIP" && unzip -o -q fjordkatalogen.zip -d fjordkatalogen
    cd .cache/sources && curl -sSf -o ne_countries.zip https://naciscdn.org/naturalearth/10m/cultural/ne_10m_admin_0_countries_swe.zip && unzip -o -q ne_countries.zip -d ne
    cd .cache/sources && curl -sSf -o ne_places.zip https://naciscdn.org/naturalearth/10m/cultural/ne_10m_populated_places.zip && unzip -o -q ne_places.zip -d ne_places
    cd .cache/sources && curl -sSf -o cldr_nb.json https://raw.githubusercontent.com/unicode-org/cldr-json/main/cldr-json/cldr-localenames-full/main/nb/territories.json
    cd .cache/sources && curl -sSf -o cldr_en.json https://raw.githubusercontent.com/unicode-org/cldr-json/main/cldr-json/cldr-localenames-full/main/en/territories.json

# Bygger kartpakkene i assets/packs. Krever GDAL, Python 3, og `bun install` i
# tools/pipeline. Navn på hovedsteder, stedet til norske byer og tall fra SSB
# hentes fra nettet første gang og lagres i .cache/sources.
data: 
    tools/pipeline/build.sh
    cargo run --release -p kart-tools -- pack data/datasets/verden.json assets/packs/verden-2026.kartpack
    cargo run --release -p kart-tools -- pack data/datasets/norge.json assets/packs/norge-2026.kartpack
    cargo run --release -p kart-tools -- pack data/datasets/norge-natur.json assets/packs/norge-natur-2026.kartpack
