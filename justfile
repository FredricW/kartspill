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
    mkdir -p .cache/sources/ne
    cd .cache/sources && curl -sSf -o n1000.zip https://nedlasting.geonorge.no/geonorge/Basisdata/N1000Kartdata/FGDB/Basisdata_0000_Norge_25833_N1000Kartdata_FGDB.zip && unzip -o -q n1000.zip
    cd .cache/sources && curl -sSf -o ne_countries.zip https://naciscdn.org/naturalearth/10m/cultural/ne_10m_admin_0_countries_swe.zip && unzip -o -q ne_countries.zip -d ne
    cd .cache/sources && curl -sSf -o cldr_nb.json https://raw.githubusercontent.com/unicode-org/cldr-json/main/cldr-json/cldr-localenames-full/main/nb/territories.json
    cd .cache/sources && curl -sSf -o cldr_en.json https://raw.githubusercontent.com/unicode-org/cldr-json/main/cldr-json/cldr-localenames-full/main/en/territories.json

# Bygger kartpakkene i assets/packs. Krever GDAL, og `bun install` i tools/pipeline.
data: 
    tools/pipeline/build.sh
    cargo run --release -p kart-tools -- pack data/datasets/europa.json assets/packs/europa-2026.kartpack
    cargo run --release -p kart-tools -- pack data/datasets/norge.json assets/packs/norge-2026.kartpack
