# Kommandoer for utvikling. Kjør `just` for å se listen.
default:
    @just --list

# Henter Kartverkets kommunefil og lager testgeometrien til spiken.
spike-data:
    mkdir -p .cache/sources assets/spike
    test -f .cache/sources/kommuner.zip || curl -sSf -o .cache/sources/kommuner.zip https://nedlasting.geonorge.no/geonorge/Basisdata/Kommuner/GeoJSON/Basisdata_0000_Norge_25833_Kommuner_GeoJSON.zip
    unzip -o -q .cache/sources/kommuner.zip -d .cache/sources
    cargo run --release -p kart-tools -- spike-mesh .cache/sources/Basisdata_0000_Norge_25833_Kommuner_GeoJSON.geojson assets/spike/kommuner.mesh

# Starter appen på skrivebordet.
run:
    cargo run --release -p kart-app

# Kjører den faste kamerabevegelsen og skriver ut frametider.
bench:
    KART_BENCH=1 cargo run --release -p kart-app

# Tegner kartet uten skjerm til bilde og måler GPU-tid.
render out="target/norge.png":
    cargo run --release -p kart-tools -- spike-render assets/spike/kommuner.mesh {{out}}

# Starter appen i iOS-simulatoren.
ios-sim device="iPhone 17 Pro":
    platforms/ios/run-simulator.sh "{{device}}"

# Bygger web-versjonen til dist/ og serverer den.
web:
    cd platforms/web && trunk serve --release

test:
    cargo test --workspace

# Det CI kjører.
check:
    cargo fmt --all --check
    cargo clippy --workspace --all-targets -- -D warnings
    cargo test --workspace
    cargo check -p kart-app --target wasm32-unknown-unknown
    cargo check -p kart-app --target aarch64-apple-ios
