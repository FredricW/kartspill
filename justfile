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

# Valg kommer etter bildefilen: `--theme light|dark` gir spillets farger,
# `--layers elevation,ice,forest,urban,lakes,rivers,roads` tegner terrenglag (`all-roads` gir
# alle veiene og ikke bare hovedveiene), og `--zoom 4 --at 0.2,0.8` går
# nærmere et sted på brettet. `--view 3d` viser brettet i 3D, som i spillet.
[doc("Tegner et brett til bilde uten skjerm og måler GPU-tid.")]
preview pack board out="target/preview.png" *flags:
    cargo run --release -p kart-tools -- preview assets/packs/{{pack}}.kartpack {{board}} {{out}} {{flags}}

# Skjermen er 390 x 844 punkter om ikke annet står etter bildefilen. Valgene
# `--tap 103,170` og `--scroll 300` spilles av i rekkefølge før bildet tas,
# `--theme light|dark` velger utseende og `--lang nb|en` språk. `--settle 0`
# og `--wait 0.5` tar bildet midt i en bevegelse, og `--film 2` lager en film.
# `--days 1` lar en dag gå, så det som skal øves på kommer. `--view 2d` viser
# kartet flatt. `--online on` lar appen hente adresser og ruter, og
# `--type tekst` skriver i et felt.
[doc("Tegner en skjerm i spillet til bilde uten skjerm.")]
screen out="target/screen.png" *flags:
    cargo run --release -p kart-tools -- screen {{out}} {{flags}}

# Uten steder skrives alle rutene appen foreslår. Severdigheter har ◆, og
# mindre steder har + og hvor kjent de er.
[doc("Skriver stoppene langs en rute, som `just stops Oslo Ålesund`.")]
[positional-arguments]
stops *ends:
    cargo run --release -p kart-tools -- route assets/packs/norge-2026.kartpack "$@"

# Ikonet er merket fra forsiden. Kjør denne når merket eller fargene endres.
[doc("Tegner ikonet til appen til bildefilene i platforms/web.")]
icons:
    cargo run --release -p kart-tools -- icons platforms/web

# Høydemodellen ETOPO 2022 er rundt 600 MB av kildene og N250 rundt 300 MB.
# Kartdataene fra Norsk Polarinstitutt er rundt 75 MB, og det meste er kartet
# i 1:250 000, som bare høydepunktene og veiene brukes fra.
# Elvene fra NVE hentes to ganger: de største i hele landet, og alle
# hovedelvene i vassdragsområdene bykartene ligger i.
# Rutedataene fra Entur er 110 MB og pakkes ut til 1 GB.
[doc("Henter kildedataene til .cache/sources. Trengs bare når kartdata skal bygges.")]
data-fetch:
    mkdir -p .cache/sources/ne .cache/sources/ne_admin1_lakes .cache/sources/census .cache/sources/ne_places .cache/sources/ne_urban .cache/sources/ne_roads .cache/sources/ne_marine .cache/sources/ne_lakes .cache/sources/ne_rivers .cache/sources/stedsnavn .cache/sources/fjordkatalogen .cache/sources/etopo .cache/sources/grunnkretser .cache/sources/n250 .cache/sources/banenettverk .cache/sources/entur .cache/sources/npolar .cache/sources/nve .cache/sources/nhm
    cd .cache/sources && curl -sSf -o n1000.zip https://nedlasting.geonorge.no/geonorge/Basisdata/N1000Kartdata/FGDB/Basisdata_0000_Norge_25833_N1000Kartdata_FGDB.zip && unzip -o -q n1000.zip
    cd .cache/sources && curl -sSf -o stedsnavn.zip https://nedlasting.geonorge.no/geonorge/Basisdata/Stedsnavn/FGDB/Basisdata_0000_Norge_25833_Stedsnavn_FGDB.zip && unzip -o -q stedsnavn.zip -d stedsnavn
    cd .cache/sources && curl -sSf -o grunnkretser.zip https://nedlasting.geonorge.no/geonorge/Basisdata/Grunnkretser/FGDB/Basisdata_0000_Norge_25833_Grunnkretser_FGDB.zip && unzip -o -q grunnkretser.zip -d grunnkretser
    cd .cache/sources && curl -sSf -o tettsteder.zip https://nedlasting.geonorge.no/geonorge/Befolkning/Tettsteder2026/FGDB/Befolkning_0000_Norge_25833_Tettsteder2026_FGDB.zip && unzip -o -q tettsteder.zip -d tettsteder
    cd .cache/sources && curl -sSf -o n250.zip https://nedlasting.geonorge.no/geonorge/Basisdata/N250Kartdata/FGDB/Basisdata_0000_Norge_25833_N250Kartdata_FGDB.zip && unzip -o -q n250.zip -d n250
    cd .cache/sources && curl -sSf -o banenettverk.zip https://nedlasting.geonorge.no/geonorge/Samferdsel/Banenettverk/FGDB/Samferdsel_0000_Norge_25833_Banenettverk_FGDB.zip && unzip -o -q banenettverk.zip -d banenettverk
    cd .cache/sources && curl -sSf -o entur_gtfs.zip https://storage.googleapis.com/marduk-production/outbound/gtfs/rb_norway-aggregated-gtfs-basic.zip && unzip -o -q entur_gtfs.zip -d entur
    cd .cache/sources/nve && curl -sSf -o vannkraft.json 'https://kart.nve.no/enterprise/rest/services/Vannkraft1/MapServer/0/query?where=1%3D1&outFields=*&outSR=25833&orderByFields=objectid&f=json'
    cd .cache/sources/nve && curl -sSf -o vindkraft.json 'https://kart.nve.no/enterprise/rest/services/Vindkraft2/MapServer/0/query?where=1%3D1&outFields=*&outSR=25833&orderByFields=objectid&f=json'
    cd .cache/sources/nve && curl -sSf -o transmisjonsnett.json 'https://kart.nve.no/enterprise/rest/services/Nettanlegg5/MapServer/0/query?where=1%3D1&outFields=*&outSR=25833&orderByFields=objectid&f=json'
    cd .cache/sources/nve && curl -sSf -o sjokabler.json 'https://kart.nve.no/enterprise/rest/services/Nettanlegg5/MapServer/2/query?where=1%3D1&outFields=*&outSR=25833&orderByFields=objectid&f=json'
    cd .cache/sources/nve && curl -sSf -o hovedelver.json 'https://kart.nve.no/enterprise/rest/services/Elvenett1/MapServer/0/query?where=1%3D1&outFields=*&outSR=25833&orderByFields=objectid&maxAllowableOffset=20&f=json'
    cd .cache/sources/nve && curl -sSf -o byelver.json 'https://kart.nve.no/enterprise/rest/services/Elvenett1/MapServer/1/query?where=vassdragsomradenr+IN+(%27002%27,%27005%27,%27006%27,%27007%27,%27008%27,%27028%27,%27055%27,%27056%27,%27060%27,%27061%27,%27101%27)&outFields=*&outSR=25833&orderByFields=objectid&maxAllowableOffset=2&f=json'
    cd .cache/sources/npolar && curl -sSf -o NP_S1000_SHP.zip https://api.npolar.no/dataset/63730e2e-b7a6-4d14-b341-c661ccdc5254/attachment/776d4f50-ce52-43fa-89bc-a6477c773205/_blob && unzip -o -q NP_S1000_SHP.zip -d NP_S1000_SHP
    cd .cache/sources/npolar && curl -sSf -o S250_SHP.zip https://api.npolar.no/dataset/a23acc28-288b-49ba-ac6d-025d1fdee246/attachment/663eeae6-67ae-4c7f-a4ff-3d1fc8930efb/_blob && unzip -o -q S250_SHP.zip 'S250_SHP/S250_Hoydepunkt_p.*' 'S250_SHP/S250_TekniskSituasjon_l.*' -d S250_SHP
    cd .cache/sources/npolar && curl -sSf -o J50_SHP.zip https://api.npolar.no/dataset/3d1b17f3-a22e-478e-8e5d-4a1118a1e8b0/attachment/e7722be4-0734-4a1d-95f1-064d99d8dbf9/_blob && unzip -o -q J50_SHP.zip -d J50_SHP
    cd .cache/sources/npolar && curl -sSf -o NP_S0_Stedsnavn_FileGDB.zip https://api.npolar.no/dataset/f8e14c1b-a91b-45db-9a27-7ec652a801c9/attachment/96565f6f-93d4-4e8f-accb-4d03f0cc92dc/_blob && unzip -o -q NP_S0_Stedsnavn_FileGDB.zip -d NP_S0_Stedsnavn_FileGDB
    cd .cache/sources/npolar && curl -sSf -o NP_J0_Stedsnavn_FileGDB.zip https://api.npolar.no/dataset/3534b12b-cdbb-469e-90ba-b50b797ded36/attachment/93938daa-cae7-48e1-995f-08d377f6c827/_blob && unzip -o -q NP_J0_Stedsnavn_FileGDB.zip -d NP_J0_Stedsnavn_FileGDB
    cd .cache/sources/npolar && curl -sSf -o SvalbardDTM50.zip https://nedlasting.geonorge.no/geonorge/Basisdata/SvalbardDTM50/TIFF/Basisdata_2100_Svalbard_25833_SvalbardDTM50_TIFF.zip && unzip -o -q SvalbardDTM50.zip -d SvalbardDTM50
    cd .cache/sources/npolar && curl -sSf -o JanMayenDTM5.zip https://nedlasting.geonorge.no/geonorge/Basisdata/JanMayenDTM5/TIFF/Basisdata_2211_Jan_Mayen_25829_JanMayenDTM5_TIFF.zip && unzip -o -q JanMayenDTM5.zip -d JanMayenDTM5
    tools/pipeline/hoydemodell.sh .cache/sources/nhm
    cd .cache/sources && curl -sSf -o fjordkatalogen.zip "https://kart.miljodirektoratet.no/geoserver/fjordkatalogen/ows?service=WFS&version=1.0.0&request=GetFeature&typeName=fjordkatalogen_omrade&outputformat=SHAPE-ZIP" && unzip -o -q fjordkatalogen.zip -d fjordkatalogen
    cd .cache/sources && curl -sSf -o ne_countries.zip https://naciscdn.org/naturalearth/10m/cultural/ne_10m_admin_0_countries_swe.zip && unzip -o -q ne_countries.zip -d ne
    cd .cache/sources && curl -sSf -o ne_admin1_lakes.zip https://naciscdn.org/naturalearth/10m/cultural/ne_10m_admin_1_states_provinces_lakes.zip && unzip -o -q ne_admin1_lakes.zip -d ne_admin1_lakes
    cd .cache/sources/census && curl -sSf -O https://www2.census.gov/programs-surveys/popest/datasets/2020-2025/state/totals/NST-EST2025-ALLDATA.csv
    cd .cache/sources && curl -sSf -o ne_places.zip https://naciscdn.org/naturalearth/10m/cultural/ne_10m_populated_places.zip && unzip -o -q ne_places.zip -d ne_places
    cd .cache/sources && curl -sSf -o ne_urban.zip https://naciscdn.org/naturalearth/10m/cultural/ne_10m_urban_areas.zip && unzip -o -q ne_urban.zip -d ne_urban
    cd .cache/sources && curl -sSf -o ne_roads.zip https://naciscdn.org/naturalearth/10m/cultural/ne_10m_roads.zip && unzip -o -q ne_roads.zip -d ne_roads
    cd .cache/sources && curl -sSf -o ne_marine.zip https://naciscdn.org/naturalearth/10m/physical/ne_10m_geography_marine_polys.zip && unzip -o -q ne_marine.zip -d ne_marine
    cd .cache/sources && curl -sSf -o ne_lakes.zip https://naciscdn.org/naturalearth/10m/physical/ne_10m_lakes.zip && unzip -o -q ne_lakes.zip -d ne_lakes
    cd .cache/sources && curl -sSf -o ne_rivers.zip https://naciscdn.org/naturalearth/10m/physical/ne_10m_rivers_lake_centerlines.zip && unzip -o -q ne_rivers.zip -d ne_rivers
    cd .cache/sources/etopo && curl -sSf -O https://www.ngdc.noaa.gov/mgg/global/relief/ETOPO2022/data/60s/60s_surface_elev_gtif/ETOPO_2022_v1_60s_N90W180_surface.tif
    cd .cache/sources/etopo && curl -sSf -O https://www.ngdc.noaa.gov/mgg/global/relief/ETOPO2022/data/30s/30s_surface_elev_gtif/ETOPO_2022_v1_30s_N90W180_surface.tif
    cd .cache/sources/etopo && for tile in N60E000 N75E000 N75E015 N75E030 N75W015 N90E000 N90E015 N90E030; do curl -sSf -O "https://www.ngdc.noaa.gov/mgg/global/relief/ETOPO2022/data/15s/15s_surface_elev_gtif/ETOPO_2022_v1_15s_${tile}_surface.tif"; done
    cd .cache/sources && curl -sSf -o cldr_nb.json https://raw.githubusercontent.com/unicode-org/cldr-json/main/cldr-json/cldr-localenames-full/main/nb/territories.json
    cd .cache/sources && curl -sSf -o cldr_en.json https://raw.githubusercontent.com/unicode-org/cldr-json/main/cldr-json/cldr-localenames-full/main/en/territories.json

# Bildene hentes fra Wikimedia Commons første gang og lagres i .cache/sources.
# Filene som brukes står i data/emblems/kilder-*.json. Slett en av dem, eller
# kjør emblemer.py med --oppdater, for å spørre Wikidata på nytt.
[doc("Henter flagg og våpen og bygger emblemfilene i assets/emblems.")]
emblems:
    tools/pipeline/emblemer.py land
    tools/pipeline/emblemer.py fylke
    tools/pipeline/emblemer.py kommune
    cargo run --release -p kart-tools -- emblems data/emblems/verden.json assets/emblems/verden.kartemblem target/emblemer-verden.png
    cargo run --release -p kart-tools -- emblems data/emblems/norge.json assets/emblems/norge.kartemblem target/emblemer-norge.png

# Bygger kartpakkene i assets/packs og terrenglagene i assets/terrain. Krever
# GDAL, Python 3, og `bun install` i tools/pipeline. Navn på hovedsteder og
# hav, stedet til norske byer, bydelsinndelingen, tall fra SSB og høyden til fjellene på Svalbard hentes
# fra nettet første gang og lagres i .cache/sources.
data: 
    tools/pipeline/build.sh
    cargo run --release -p kart-tools -- pack data/datasets/verden.json assets/packs/verden-2026.kartpack
    cargo run --release -p kart-tools -- pack data/datasets/usa.json assets/packs/usa-2026.kartpack
    cargo run --release -p kart-tools -- pack data/datasets/norge.json assets/packs/norge-2026.kartpack
    cargo run --release -p kart-tools -- pack data/datasets/norge-bydeler.json assets/packs/norge-bydeler-2026.kartpack
    cargo run --release -p kart-tools -- pack data/datasets/norge-natur.json assets/packs/norge-natur-2026.kartpack
    cargo run --release -p kart-tools -- pack data/datasets/verden-natur.json assets/packs/verden-natur-2026.kartpack
    cargo run --release -p kart-tools -- pack data/datasets/svalbard.json assets/packs/svalbard-2026.kartpack
    cargo run --release -p kart-tools -- terrain data/terrain/verden.json assets/terrain/verden.kartterreng
    cargo run --release -p kart-tools -- terrain data/terrain/usa.json assets/terrain/usa.kartterreng
    cargo run --release -p kart-tools -- terrain data/terrain/norge.json assets/terrain/norge.kartterreng
    cargo run --release -p kart-tools -- terrain data/terrain/norge-bydeler.json assets/terrain/norge-bydeler.kartterreng
    cargo run --release -p kart-tools -- terrain data/terrain/verden-natur.json assets/terrain/verden-natur.kartterreng
    cargo run --release -p kart-tools -- terrain data/terrain/svalbard.json assets/terrain/svalbard.kartterreng
