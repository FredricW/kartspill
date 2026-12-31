#!/usr/bin/env bash
# Gjør kildedataene i .cache/sources om til TopoJSON som `kart-tools pack`
# leser. Krever GDAL (ogr2ogr) og mapshaper (bun install i denne mappen).
set -euo pipefail

root="$(git rev-parse --show-toplevel)"
src="$root/.cache/sources"
work="$root/.cache/work"
ms="$root/tools/pipeline/node_modules/.bin/mapshaper"
mkdir -p "$work"

utm33='+proj=utm +zone=33 +ellps=GRS80 +units=m +no_defs'
ne="$src/ne/ne_10m_admin_0_countries_swe.shp"
# Delstater og provinser, i utgaven der de store innsjøene er skåret ut.
ne1="$src/ne_admin1_lakes/ne_10m_admin_1_states_provinces_lakes.shp"

norge() {
  local gdb
  gdb="$(ls -d "$src"/*N1000Kartdata*.gdb)"
  rm -f "$work/n1000_admin.geojson" "$work/n1000_hav.geojson"
  ogr2ogr -f GeoJSON "$work/n1000_admin.geojson" "$gdb" "N1000_AdministrativeOmråder_omrade"
  ogr2ogr -f GeoJSON "$work/n1000_hav.geojson" "$gdb" N1000_Arealdekke_omrade -where "objtype='Havflate'" 2>/dev/null

  # Arealgrensene står i kvadratmeter, fordi mapshaper ikke leser
  # koordinatsystemet fra GeoJSON.
  # Kommuneflatene går ut i sjøen. Trekk fra hav, slå sammen delene til hver
  # kommune og fjern de tynne restene ytterst mot territorialgrensen.
  "$ms" "$work/n1000_admin.geojson" \
    -erase "$work/n1000_hav.geojson" \
    -dissolve kommunenummer copy-fields=kommunenavn,fylkesnummer,fylkesnavn \
    -filter-slivers min-area=400000 \
    -filter-islands min-area=150000 \
    -each 'kind="unit", code=kommunenummer, name=kommunenavn, parent=fylkesnummer, parent_name=fylkesnavn' \
    -filter-fields kind,code,name,parent,parent_name \
    -o "$work/norge_land.geojson"

  # Naboland som bakgrunn: Natural Earth, uten alt Norge gjør krav på.
  "$ms" "$ne" \
    -filter '["SE","FI","RU","DK"].includes(ISO_A2_EH)' \
    -clip bbox=0,54,45,73 \
    -proj "$utm33" \
    -clip bbox=-250000,6350000,1250000,8050000 \
    -erase "$work/n1000_admin.geojson" \
    -each 'kind="context", code=ISO_A2_EH, name=NAME, parent="", parent_name=""' \
    -filter-fields kind,code,name,parent,parent_name \
    -filter-slivers min-area=20000000 \
    -o "$work/norge_context.geojson"

  "$ms" -i "$work/norge_land.geojson" "$work/norge_context.geojson" combine-files \
    -merge-layers force name=map \
    -clean \
    -o "$work/norge.topojson" format=topojson no-quantization
}

laea() { echo "+proj=laea +lat_0=$1 +lon_0=$2 +ellps=WGS84 +units=m +no_defs"; }

# Hver verdensdel har en flatetro projeksjon med sentrum midt i verdensdelen.
# Appen trenger projeksjonen for å tegne lengde- og breddegrader, så den står
# også som `projection` i data/datasets. Endres den her, må den endres der.
projeksjon() {
  case "$1" in
    europa) laea 53 14 ;;
    afrika) laea 1 17 ;;
    asia) laea 30 88 ;;
    nord-amerika) laea 42 -96 ;;
    sor-amerika) laea -21 -60 ;;
    oseania) laea -17 152 ;;
    # USA har projeksjonen til «US National Atlas», som viser alle de 50
    # delstatene der de ligger.
    usa) laea 45 -100 ;;
    # Hele verden i Equal Earth. Med 11 grader øst midt på ligger klippet i
    # Beringstredet, og verken Russland eller Alaska deles.
    verden) echo "+proj=eqearth +lon_0=11 +ellps=WGS84 +units=m +no_defs" ;;
    # Bykartene har sentrum i byen, så nord er opp.
    oslo | oslo-2028) laea 59.9 10.8 ;;
    bergen) laea 60.35 5.4 ;;
    stavanger) laea 58.95 5.7 ;;
    alesund) laea 62.47 6.3 ;;
    # Svalbard og Jan Mayen ligger for langt fra UTM-sone 33 til å stå rett
    # der. Sentrum er midt i øygruppa og midt på øya.
    svalbard) laea 78 20 ;;
    jan-mayen) laea 71 -8.3 ;;
  esac
}

# Utsnittet av hvert kart, i meter i projeksjonen.
utsnitt() {
  case "$1" in
    europa) echo -2450000,-2350000,2350000,2250000 ;;
    afrika) echo -4750000,-4150000,4750000,4250000 ;;
    asia) echo -5500000,-4800000,6300000,5400000 ;;
    nord-amerika) echo -4500000,-4300000,4900000,4700000 ;;
    sor-amerika) echo -3600000,-4000000,3000000,3950000 ;;
    oseania) echo -4300000,-3700000,4400000,3700000 ;;
    usa) echo -6050000,-3000000,3350000,4650000 ;;
    verden) echo -17300000,-8450000,17300000,8450000 ;;
  esac
}

europa() {
  # Alle land i utsnittet blir enheter. Hvilke det spørres om, står i
  # data/datasets/verden.json. Åland tegnes som en del av Finland.
  "$ms" "$ne" \
    -each 'code = ISO_A2_EH == "AX" ? "FI" : (ISO_A2_EH == "-99" ? ADM0_A3 : ISO_A2_EH), name = NAME' \
    -clip bbox=-28,30,62,73 \
    -dissolve code copy-fields=name \
    -proj "$(projeksjon europa)" \
    -clip bbox="$(utsnitt europa)" \
    -filter-islands min-area=4000000 \
    -each 'kind="unit", parent="", parent_name=""' \
    -filter-fields kind,code,name,parent,parent_name \
    -rename-layers map \
    -clean \
    -o "$work/europa.topojson" format=topojson no-quantization
}

# Én verdensdel: klipp, projiser og gi hvert land én flate.
#   $1 navn, $2 filter (mapshaper-uttrykk) som velger landene i nærheten
verdensdel() {
  local name="$1" filter="$2" min=4000000
  local proj bbox
  proj="$(projeksjon "$name")"
  bbox="$(utsnitt "$name")"
  # Guantánamo tegnes som Cuba og Åland som Finland. Flater uten ISO-kode
  # får Natural Earths egen kode.
  "$ms" "$ne" \
    -filter "$filter" \
    -each 'code = ISO_A2_EH == "AX" ? "FI" : (ADM0_A3 == "USG" ? "CU" : (ISO_A2_EH == "-99" ? ADM0_A3 : ISO_A2_EH)), name = NAME' \
    -proj "$proj" \
    -clip bbox="$bbox" \
    -dissolve code copy-fields=name \
    -o "$work/$name-alle.geojson"

  # Småøyer fjernes, men den største delen av hvert land beholdes, så
  # øystater ikke forsvinner.
  "$ms" "$work/$name-alle.geojson" \
    -filter-islands min-area=$min \
    -o "$work/$name-store.geojson"
  "$ms" "$work/$name-alle.geojson" \
    -explode \
    -each 'area = this.area' \
    -sort area descending \
    -uniq code \
    -filter "area < $min" \
    -erase "$work/$name-store.geojson" \
    -o "$work/$name-sma.geojson"

  "$ms" -i "$work/$name-store.geojson" "$work/$name-sma.geojson" combine-files \
    -merge-layers force name=map \
    -dissolve code copy-fields=name \
    -simplify interval=2000 keep-shapes \
    -each 'kind="unit", parent="", parent_name=""' \
    -filter-fields kind,code,name,parent,parent_name \
    -clean \
    -o "$work/$name.topojson" format=topojson no-quantization
}

afrika() {
  verdensdel afrika 'this.bounds[2] > -30 && this.bounds[0] < 65 && this.bounds[1] < 48 && this.bounds[3] > -40'
}

asia() {
  verdensdel asia 'this.bounds[2] > 15 && this.bounds[3] > -20'
}

nord_amerika() {
  verdensdel nord-amerika 'this.bounds[0] < -10 && this.bounds[3] > 0'
}

sor_amerika() {
  verdensdel sor-amerika 'this.bounds[0] < -25 && this.bounds[2] > -100 && this.bounds[1] < 25'
}

oseania() {
  verdensdel oseania 'CONTINENT == "Oceania" || ["ID","TL","MY","PH","BN"].includes(ISO_A2_EH)'
}

verden() { europa; afrika; asia; nord_amerika; sor_amerika; oseania; hovedsteder; }

# Delstatene eller provinsene i ett land, fra Natural Earths lag for første
# forvaltningsnivå. Landene rundt er bakgrunn det ikke kan trykkes på. De
# kommer fra samme lag, så grensen mot naboene passer, og de store innsjøene
# er skåret ut av både landet og naboene.
#
# Et nytt land trenger en linje i `projeksjon` og `utsnitt`, et kall hit og en
# definisjon i data/datasets. Koden til en enhet er ISO 3166-2, som «US-CA».
#   $1 kart, $2 landkode (ISO 3166-1), $3 filter (mapshaper-uttrykk) som
#   velger flatene i nærheten, $4 forenkling i meter
delstater() {
  local name="$1" land="$2" filter="$3" interval="$4" min=4000000
  "$ms" "$ne1" \
    -filter "$filter" \
    -each "kind = iso_a2 == '$land' ? 'unit' : 'context', code = kind == 'unit' ? iso_3166_2 : iso_a2, name = kind == 'unit' ? name : admin" \
    -proj "$(projeksjon "$name")" \
    -clip bbox="$(utsnitt "$name")" \
    -dissolve code copy-fields=kind,name \
    -o "$work/$name-alle.geojson"
  # Arealet til faktaene, før småøyene fjernes og flatene forenkles. Kartet
  # er flatetro, så arealet kan måles rett i det.
  "$ms" "$work/$name-alle.geojson" \
    -filter 'kind == "unit"' \
    -each 'km2 = this.area / 1e6' \
    -filter-fields code,name,km2 \
    -o "$work/$name-areal.csv"

  # Småøyer fjernes, men den største delen av hver enhet beholdes.
  "$ms" "$work/$name-alle.geojson" \
    -filter-islands min-area=$min \
    -o "$work/$name-store.geojson"
  "$ms" "$work/$name-alle.geojson" \
    -explode \
    -each 'area = this.area' \
    -sort area descending \
    -uniq code \
    -filter "area < $min" \
    -erase "$work/$name-store.geojson" \
    -o "$work/$name-sma.geojson"

  "$ms" -i "$work/$name-store.geojson" "$work/$name-sma.geojson" combine-files \
    -merge-layers force name=map \
    -dissolve code copy-fields=kind,name \
    -simplify interval="$interval" keep-shapes \
    -each 'parent="", parent_name=""' \
    -filter-fields kind,code,name,parent,parent_name \
    -clean \
    -o "$work/$name.topojson" format=topojson no-quantization
}

# USA: de 50 delstatene og Washington D.C., med Alaska og Hawaii der de
# ligger. Valgene står i data/datasets/POLICY-usa.md.
usa() {
  # Naboene er Amerika nord for ekvator og Russland lengst i øst.
  delstater usa US 'this.bounds[0] < -50 && this.bounds[3] > 5 || iso_a2 == "RU" && this.bounds[2] > 150' 1500
  # Delstatshovedstedene til faktaene.
  "$ms" "$src/ne_places/ne_10m_populated_places.shp" \
    -filter 'ADM0_A3 == "USA" && FEATURECLA == "Admin-1 capital"' \
    -filter-fields NAME,ADM1NAME \
    -o "$work/usa-hovedsteder.csv"
  (cd "$root" && tools/pipeline/fakta.py usa)
}

# Hovedstedene, projisert til hvert verdensdelskart.
hovedsteder() {
  "$ms" "$src/ne_places/ne_10m_populated_places.shp" \
    -filter 'FEATURECLA.indexOf("Admin-0 capital") == 0' \
    -filter-fields NAME,FEATURECLA,ADM0_A3,ISO_A2,WIKIDATAID \
    -o "$work/ne-hovedsteder.geojson"
  (cd "$root" && tools/pipeline/punkter.py hovedsteder)
  local name
  for name in europa afrika asia nord-amerika sor-amerika oseania; do
    "$ms" "$work/hovedsteder.geojson" \
      -proj "$(projeksjon "$name")" \
      -clip bbox="$(utsnitt "$name")" \
      -o "$work/$name-hovedsteder.geojson"
  done
}

# Byene i N1000, med stedet fra Kartverkets stedsnavn.
byer() {
  local gdb
  gdb="$(ls -d "$src"/*N1000Kartdata*.gdb)"
  rm -f "$work/n1000-byer.csv"
  ogr2ogr -f CSV "$work/n1000-byer.csv" "$gdb" \
    -sql "SELECT fulltekst, sprak, FontSize, stedsnummer FROM N1000_Stedsnavn_tekstplassering WHERE navneobjekttype = 'by'"
  (cd "$root" && tools/pipeline/punkter.py byer)
}

# Norsk natur: innsjøer, isbreer og øyer på ett kart, fjorder på et annet,
# og fjell som punkter. Navnene er dem N1000 setter på kartet. Flatene til
# fjordene er Miljødirektoratets fjordkatalog, og stedsnavnregisteret sier
# hvilke flater som hører til hvilket navn.
natur() {
  local gdb ssr typer kind
  gdb="$(ls -d "$src"/*N1000Kartdata*.gdb)"
  ssr="$(ls -d "$src"/stedsnavn/*.gdb)"
  typer="'fjord','innsjø','vann','øyISjø','øy','isbre','fjell','topp'"
  rm -f "$work"/n1000-natur.csv "$work"/n1000-{innsjo,isbre,hoyde}.geojson \
    "$work"/ssr-natur-*.geojson "$work/fjordkat.geojson"
  ogr2ogr -f CSV "$work/n1000-natur.csv" "$gdb" \
    -sql "SELECT fulltekst, sprak, FontSize, stedsnummer, navneobjekttype FROM N1000_Stedsnavn_tekstplassering WHERE navneobjekttype IN ($typer)"
  ogr2ogr -f GeoJSON "$work/n1000-innsjo.geojson" "$gdb" N1000_Arealdekke_omrade -where "objtype='Innsjø'" 2>/dev/null
  ogr2ogr -f GeoJSON "$work/n1000-isbre.geojson" "$gdb" N1000_Arealdekke_omrade -where "objtype='SnøIsbre'" 2>/dev/null
  ogr2ogr -f GeoJSON "$work/n1000-hoyde.geojson" "$gdb" "N1000_Høyde_posisjon" -select hoyde
  for kind in posisjon multipunkt omrade; do
    ogr2ogr -f GeoJSON "$work/ssr-natur-$kind.geojson" "$ssr" "sted_$kind" \
      -select stedsnummer -where "navneobjekttype IN ($typer)"
  done
  ogr2ogr -f GeoJSON "$work/fjordkat.geojson" "$src/fjordkatalogen/fjordkatalogen_omrade.shp" \
    -oo ENCODING=ISO-8859-1 -select fjordid,navn
  (cd "$root" && tools/pipeline/natur.py navn)

  # Landet uten kommunegrenser, og delt i fastland og øyer.
  "$ms" "$work/norge_land.geojson" -dissolve -o "$work/natur-land.geojson"
  "$ms" "$work/natur-land.geojson" -explode -o "$work/natur-land-deler.geojson"
  # Fjordkatalogen følger en finere kystlinje enn N1000. Forenkle den og
  # trekk fra landet, så fjordene slutter der kartet har kyst.
  "$ms" "$work/fjordkat.geojson" \
    -simplify interval=150 keep-shapes -clean \
    -erase "$work/natur-land.geojson" \
    -o "$work/fjordkat-sjo.geojson"

  # Hvilke navnepunkter som ligger i hver flate.
  treff() {
    "$ms" "$1" -each 'km2=this.area/1e6' \
      -join "$work/natur-$2-navn.geojson" calc='codes=collect(code)' \
      -filter-fields km2,codes \
      -o "$work/natur-$2-treff.geojson"
  }
  treff "$work/n1000-innsjo.geojson" innsjo
  treff "$work/n1000-isbre.geojson" isbre
  treff "$work/natur-land-deler.geojson" oy
  treff "$work/fjordkat-sjo.geojson" fjord
  (cd "$root" && tools/pipeline/natur.py flater && tools/pipeline/natur.py fjell)

  # Én flate per navn. `rank` er arealet i kvadratkilometer.
  samle() {
    "$ms" "$work/natur-$1.geojson" \
      -dissolve code copy-fields=kind,name,alt,theme,water,size \
      -o "$work/natur-$1-flater.geojson"
  }
  for kind in innsjo isbre oy fjord; do samle "$kind"; done
  # En innsjø eller en isbre på en øy er ikke en del av øya.
  "$ms" "$work/natur-oy-flater.geojson" \
    -erase "$work/natur-innsjo-flater.geojson" \
    -erase "$work/natur-isbre-flater.geojson" \
    -o force "$work/natur-oy-flater.geojson"

  # Resten av landet er bakgrunn, sammen med nabolandene. Kartene forenkles
  # litt, fordi de ellers blir større enn hele Norge med kommunegrenser.
  "$ms" "$work/natur-land.geojson" \
    -erase "$work/natur-innsjo-flater.geojson" \
    -erase "$work/natur-isbre-flater.geojson" \
    -erase "$work/natur-oy-flater.geojson" \
    -each 'kind="context", code="NO", name="Norge"' \
    -o "$work/natur-land-rest.geojson"
  "$ms" "$work/natur-land.geojson" \
    -each 'kind="context", code="NO", name="Norge"' \
    -o "$work/natur-land-hel.geojson"

  "$ms" -i "$work/natur-innsjo-flater.geojson" "$work/natur-isbre-flater.geojson" \
    "$work/natur-oy-flater.geojson" "$work/natur-land-rest.geojson" \
    "$work/norge_context.geojson" combine-files \
    -merge-layers force name=map \
    -clean \
    -simplify interval=250 keep-shapes \
    -clean \
    -each 'rank=this.area/1e6' \
    -o "$work/natur-land.topojson" format=topojson no-quantization
  "$ms" -i "$work/natur-fjord-flater.geojson" "$work/natur-land-hel.geojson" \
    "$work/norge_context.geojson" combine-files \
    -merge-layers force name=map \
    -clean \
    -simplify interval=250 keep-shapes \
    -clean \
    -each 'rank=this.area/1e6' \
    -o "$work/natur-fjord.topojson" format=topojson no-quantization
}

# Havene i verden på ett kart: verdenshavene, randhavene og de største
# buktene. Flatene er Natural Earths, slått sammen til enhetene i
# data/datasets/hav.json av hav.py. Landene er bakgrunn.
hav() {
  local marine="$src/ne_marine/ne_10m_geography_marine_polys.shp" proj
  proj="$(projeksjon verden)"
  # Arealet regnes på kula, før projeksjon. hav.py leser naboskapet mellom
  # flatene av buene de deler.
  "$ms" "$marine" \
    -each 'km2 = this.area / 1e6' \
    -filter-fields ne_id,name,featurecla,wikidataid,km2 \
    -o "$work/hav-kilde.topojson" format=topojson no-quantization
  (cd "$root" && tools/pipeline/hav.py)

  # Kilden er klippet ved datolinjen, og den ligger inne på dette kartet.
  # Flatene slås derfor sammen etter projeksjonen, så Russland, Fiji og
  # Stillehavet blir hele. Øyer under 300 km² blir borte.
  "$ms" "$ne" \
    -each 'code = ISO_A2_EH == "AX" ? "FI" : (ADM0_A3 == "USG" ? "CU" : (ISO_A2_EH == "-99" ? ADM0_A3 : ISO_A2_EH)), name = NAME' \
    -proj "$proj" \
    -dissolve code copy-fields=name \
    -filter-islands min-area=300000000 \
    -each 'kind="context", parent="", parent_name=""' \
    -filter-fields kind,code,name,parent,parent_name \
    -o "$work/hav-land.geojson"
  "$ms" "$marine" \
    -filter-fields ne_id \
    -join "$work/hav-tabell.csv" keys=ne_id,ne_id string-fields=code,name,name_en,alt,parent,parent_name,parent_name_en \
    -filter '!!code' \
    -proj "$proj" \
    -dissolve code copy-fields=name,name_en,alt,parent,parent_name,parent_name_en \
    -each 'kind="unit", water=true' \
    -o "$work/hav-flater.geojson"

  # Hav og land forenkles sammen, så kysten blir lik på begge sider. Landet
  # går foran der de to kildene ikke er enige om kysten. Hullene etter
  # øyene som er tatt bort, fylles med havet rundt.
  "$ms" -i "$work/hav-land.geojson" "$work/hav-flater.geojson" combine-files \
    -merge-layers force name=map \
    -clean overlap-rule=min-id gap-fill-area=300000000 \
    -simplify interval=3000 keep-shapes \
    -clean overlap-rule=min-id gap-fill-area=300000000 \
    -filter-slivers min-area=50000000 remove-empty \
    -each 'rank=this.area/1e6' \
    -o "$work/hav-verden.topojson" format=topojson no-quantization
}

# Bydelene i de største byene, med ett kart per by. Flatene er Kartverkets
# grunnkretser, slått sammen etter SSBs bydelsinndeling og klippet mot sjøen
# i N250. N1000 er for grovt til et kart over én by. Nabokommunene er
# bakgrunn, og de er også grunnkretser, så grensen mot byen passer.
#
# Hvert kart har en flatetro projeksjon med sentrum i byen (`projeksjon`),
# så nord er opp. I UTM-sone 33 ligger Bergen og Stavanger åtte grader på
# skrå.
#   $1 kart, $2 kommunenummer, $3 tabellen med bydelen til hver krets når
#   kartet har en annen inndeling enn dagens, $4 «utvalg» når bare kretsene
#   i tabellen er enheter og resten av kommunen er bakgrunn som naboene
bydelskart() {
  local id="$1" nummer="$2" tabell="${3:-$work/bydeler-kretser.csv}" kretser n250 projeksjon utsnitt byen
  kretser="$(ls -d "$src"/grunnkretser/*.gdb)"
  n250="$(ls -d "$src"/n250/*.gdb)"
  projeksjon="$(projeksjon "$id")"
  rm -f "$work/bydeler-$id"-*.geojson
  byen="kommunenummer = '$nummer'"
  if [ "${4:-}" = utvalg ]; then
    byen="grunnkretsnummer IN ($(tail -n +2 "$tabell" | cut -d, -f1 | sed "s/.*/'&'/" | paste -sd, -))"
  fi
  ogr2ogr -f GeoJSON -t_srs "$projeksjon" "$work/bydeler-$id-kretser.geojson" "$kretser" Grunnkrets \
    -where "$byen"
  # Utsnittet er byen med seks kilometer rundt.
  utsnitt="$(ogrinfo -so -al "$work/bydeler-$id-kretser.geojson" \
    | sed -n 's/^Extent: (\(.*\), \(.*\)) - (\(.*\), \(.*\))$/\1 \2 \3 \4/p' \
    | awk '{ printf "%d %d %d %d", $1 - 6000, $2 - 6000, $3 + 6000, $4 + 6000 }')"
  # shellcheck disable=SC2086
  ogr2ogr -f GeoJSON -t_srs "$projeksjon" "$work/bydeler-$id-naboer.geojson" "$kretser" Grunnkrets \
    -where "NOT ($byen)" -spat $utsnitt -spat_srs "$projeksjon" -clipdst $utsnitt
  # shellcheck disable=SC2086
  ogr2ogr -f GeoJSON -t_srs "$projeksjon" "$work/bydeler-$id-hav.geojson" "$n250" N250_Arealdekke_omrade \
    -where "objtype = 'Havflate'" -spat $utsnitt -spat_srs "$projeksjon" -clipdst $utsnitt 2>/dev/null

  # En krets uten bydel blir en enhet uten kode, og da stopper `kart-tools
  # pack`. Holmer under fem mål blir borte.
  "$ms" "$work/bydeler-$id-kretser.geojson" \
    -join "$tabell" keys=grunnkretsnummer,krets string-fields=krets,bydel \
    -erase "$work/bydeler-$id-hav.geojson" \
    -dissolve bydel copy-fields=navn \
    -filter-slivers min-area=5000 \
    -filter-islands min-area=5000 \
    -each 'kind="unit", code=bydel, name=navn, parent="", parent_name=""' \
    -filter-fields kind,code,name,parent,parent_name \
    -o "$work/bydeler-$id-land.geojson"
  "$ms" "$work/bydeler-$id-naboer.geojson" \
    -erase "$work/bydeler-$id-hav.geojson" \
    -dissolve kommunenummer \
    -filter-slivers min-area=20000 \
    -filter-islands min-area=20000 \
    -each 'kind="context", code=kommunenummer, name=kommunenummer, parent="", parent_name=""' \
    -filter-fields kind,code,name,parent,parent_name \
    -o "$work/bydeler-$id-omland.geojson"

  # Byen og nabokommunene forenkles sammen, så grensen mellom dem blir lik
  # på begge sider.
  "$ms" -i "$work/bydeler-$id-land.geojson" "$work/bydeler-$id-omland.geojson" combine-files \
    -merge-layers force name=map \
    -simplify dp interval=10 keep-shapes \
    -clean \
    -o "$work/bydeler-$id.topojson" format=topojson no-quantization
  # Arealet av land og ferskvann til faktaene, før flatene forenkles.
  "$ms" "$work/bydeler-$id-land.geojson" \
    -each 'km2 = this.area / 1e6' \
    -filter-fields code,km2 \
    -o "$work/bydeler-$id-areal.csv"
}

bydeler() {
  (cd "$root" && tools/pipeline/bydeler.py)
  bydelskart oslo 0301
  # Oslo slik byen deles fra 2028, av de samme kretsene.
  bydelskart oslo-2028 0301 "$work/bydeler-oslo-2028-kretser.csv"
  bydelskart bergen 4601
  bydelskart stavanger 1103
  # Ålesund har ingen bydeler, så områdene er våre egne.
  bydelskart alesund 1508 "$work/bydeler-alesund-kretser.csv" utvalg
  (cd "$root" && tools/pipeline/fakta.py bydeler)
}

# Svalbard: øyene er landflatene i Norsk Polarinstitutts kart i målestokk
# 1:1 mill. (S1000), og navnene er instituttets stedsnavn. Navnet til en øy
# står som et punkt, og `svalbard.py oyer` finner flaten det hører til.
# Bosetninger, fjorder, isbreer, fjell, verneområder og landområder er
# punkter, og fjellene får høyden fra høydepunktene i kartet i 1:250 000
# (S250). Bjørnøya og Hopen står på sin rette plass.
svalbard() {
  local np="$src/npolar" navn proj
  navn="$np/NP_S0_Stedsnavn_FileGDB/NP_S0_Stedsnavn_FileGDB/Stedsnavn.gdb"
  proj="$(projeksjon svalbard)"
  rm -f "$work"/svalbard-*.geojson
  ogr2ogr -f GeoJSON -t_srs "$proj" "$work/svalbard-land-deler.geojson" \
    "$np/NP_S1000_SHP/NP_S1000_SHP/S1000_Land_f.shp" -select OBJTYPE -explodecollections
  ogr2ogr -f GeoJSON -t_srs "$proj" "$work/svalbard-navn-punkt.geojson" "$navn" S100_Stedsnavn_p
  ogr2ogr -f GeoJSON -t_srs "$proj" "$work/svalbard-navn-linje.geojson" "$navn" S100_Stedsnavn_l
  # Fjellene i lengde- og breddegrad, til oppslaget av høyder i registeret.
  ogr2ogr -f GeoJSON -t_srs EPSG:4326 "$work/svalbard-navn-lengdebredde-punkt.geojson" "$navn" S100_Stedsnavn_p \
    -select NP_ID -where "TERRENGFORM = 'Mountain'"
  ogr2ogr -f GeoJSON -t_srs EPSG:4326 "$work/svalbard-navn-lengdebredde-linje.geojson" "$navn" S100_Stedsnavn_l \
    -select NP_ID -where "TERRENGFORM = 'Mountain'"
  ogr2ogr -f GeoJSON -t_srs "$proj" "$work/svalbard-hoyde.geojson" \
    "$np/S250_SHP/S250_SHP/S250_Hoydepunkt_p.shp" -select HOEYDE
  (cd "$root" && tools/pipeline/svalbard.py oyer && tools/pipeline/svalbard.py steder)

  # Én flate per øy eller øygruppe, og én for holmene uten navn. Kartet er
  # flatetro, så arealet til faktaene måles her, før flatene forenkles.
  "$ms" "$work/svalbard-oyer.geojson" \
    -dissolve code copy-fields=kind,name \
    -each 'km2=this.area/1e6, rank=km2, parent="", parent_name=""' \
    -simplify dp interval=60 keep-shapes \
    -clean \
    -rename-layers map \
    -o "$work/svalbard.topojson" format=topojson no-quantization
}

# Jan Mayen på et eget kart: øya er for liten og ligger for langt unna til å
# stå sammen med Svalbard. Landet er kartet i målestokk 1:50 000 (J50), med
# lagunene trukket fra, og stedene er navnene på land i Polarinstituttets
# stedsnavn for øya.
jan_mayen() {
  local np="$src/npolar" navn proj
  navn="$np/NP_J0_Stedsnavn_FileGDB/NP_J0_Stedsnavn_FileGDB/J0_Stedsnavn.gdb"
  proj="$(projeksjon jan-mayen)"
  rm -f "$work"/jan-mayen-*.geojson
  ogr2ogr -f GeoJSON -t_srs "$proj" -dim XY "$work/jan-mayen-land-kilde.geojson" \
    "$np/J50_SHP/J50_SHP/J50_Land_f.shp" -select OBJTYPE
  ogr2ogr -f GeoJSON -t_srs "$proj" -dim XY "$work/jan-mayen-vann-kilde.geojson" \
    "$np/J50_SHP/J50_SHP/J50_Vann_f.shp" -select OBJTYPE
  ogr2ogr -f GeoJSON -t_srs "$proj" "$work/jan-mayen-navn-punkt.geojson" "$navn" J0_Stedsnavn_p
  ogr2ogr -f GeoJSON -t_srs "$proj" "$work/jan-mayen-navn-linje.geojson" "$navn" J0_Stedsnavn_l
  (cd "$root" && tools/pipeline/svalbard.py jan-mayen)

  # Bare lagunene er store nok til å synes. Koden er nummeret øya har i
  # stedsnavnene, med merket svalbard.py setter foran.
  "$ms" "$work/jan-mayen-vann-kilde.geojson" -filter 'this.area >= 250000' \
    -o "$work/jan-mayen-laguner.geojson"
  "$ms" "$work/jan-mayen-land-kilde.geojson" \
    -erase "$work/jan-mayen-laguner.geojson" \
    -dissolve \
    -filter-islands min-area=20000 \
    -each 'kind="unit", code="jm152", name="Jan Mayen", km2=this.area/1e6, rank=km2, parent="", parent_name=""' \
    -simplify dp interval=25 keep-shapes \
    -clean \
    -rename-layers map \
    -o "$work/jan-mayen.topojson" format=topojson no-quantization
}

# Svalbard og Jan Mayen hører til samme kartpakke. Faktaene leser begge kartene.
polar() {
  svalbard
  jan_mayen
  (cd "$root" && tools/pipeline/svalbard.py fakta)
}

# Veinettet i N1000: europa-, riks- og fylkesveier med bilferjer. Sammen
# henger de i ett nett, så appen kan regne ut ruter selv. Stedene er byene og
# tettstedene i N1000, som rutene går mellom og forbi, og mindre steder fra
# stedsnavnregisteret, som fyller lange strekninger uten tettsteder. Brettene
# per fylke spør om byene og tettstedene. Kjøres etter `norge`, som har
# flatene til kommunene.
veier() {
  local gdb ssr kind
  gdb="$(ls -d "$src"/*N1000Kartdata*.gdb)"
  ssr="$(ls -d "$src"/stedsnavn/*.gdb)"
  rm -f "$work/n1000-veg.geojson" "$work"/n1000-steder.csv "$work"/ssr-steder-*.geojson \
    "$work"/n1000-navn.csv "$work"/ssr-stedsnavn.csv "$work"/ssr-skrivemate.csv
  ogr2ogr -f GeoJSON "$work/n1000-veg.geojson" "$gdb" N1000_Samferdsel_senterlinje \
    -select typeveg,vegkategori,vegnummer,motorvegtype \
    -where "objtype='Veglenke' AND vegkategori IN ('E','R','F')" 2>/dev/null
  # Forenklingen flytter ikke endepunktene, så lenkene henger fortsatt sammen.
  "$ms" "$work/n1000-veg.geojson" \
    -simplify interval=120 \
    -each 'category=vegkategori, number=vegnummer, kind=typeveg=="bilferje" ? "ferry" : motorvegtype=="motorveg" ? "motorway" : "road"' \
    -filter-fields category,number,kind \
    -o "$work/norge-veier.geojson"
  ogr2ogr -f CSV "$work/n1000-steder.csv" "$gdb" \
    -sql "SELECT fulltekst, sprak, FontSize, stedsnummer, navneobjekttype FROM N1000_Stedsnavn_tekstplassering WHERE navneobjekttype IN ('by','tettsted')"
  for kind in posisjon multipunkt; do
    ogr2ogr -f GeoJSON "$work/ssr-steder-$kind.geojson" "$ssr" "sted_$kind" \
      -select stedsnummer,navneobjekttype \
      -where "navneobjekttype IN ('by','tettsted','tettbebyggelse','bygdelagBygd','grend')"
  done
  # Navnene i registeret, og hvilke steder N1000 setter navnet på.
  ogr2ogr -f CSV "$work/ssr-stedsnavn.csv" "$ssr" \
    -sql "SELECT objid, sted_fk, sprak, navnestatus FROM stedsnavn"
  ogr2ogr -f CSV "$work/ssr-skrivemate.csv" "$ssr" \
    -sql "SELECT komplettskrivemate, skrivematestatus, stedsnavn_fk FROM skrivemate"
  ogr2ogr -f CSV "$work/n1000-navn.csv" "$gdb" \
    -sql "SELECT stedsnummer FROM N1000_Stedsnavn_tekstplassering WHERE stedsnummer IS NOT NULL"
  (cd "$root" && tools/pipeline/punkter.py steder)
}

# Jernbanen: sporene i drift fra Bane NORs banenettverk, og stasjonene tog
# stopper på etter rutedataene til Entur. Sporene tegnes som et terrenglag
# (se `terreng_norge`), og stasjonene er steder i Norge-pakken. Kjøres etter
# `byer`, fordi knutepunktene blant annet er stasjonen i hver by.
baner() {
  local gdb
  gdb="$(ls -d "$src"/banenettverk/*.gdb)"
  rm -f "$work/bane-lenker.geojson" "$work/bane-stasjoner.geojson"
  # Hver lenke står to ganger i kilden, så like streker slås sammen. Sporene
  # i drift har status I. Nykirke-Barkåker (VESB_NYK) åpnet etter at filen
  # ble laget og står som planlagt i den.
  ogr2ogr -f GeoJSON "$work/bane-lenker.geojson" "$gdb" -dialect sqlite \
    -sql "SELECT banekortnavn, banenavn, SHAPE FROM banelenke
          WHERE banestatus = 'I' OR banekortnavn IN ('VESB_NYK')
          GROUP BY ST_AsBinary(SHAPE)"
  # Stedet står både i kartets koordinater og som lengde- og breddegrad.
  ogr2ogr -f GeoJSON "$work/bane-stasjoner.geojson" "$gdb" -dialect sqlite \
    -sql "SELECT stasjonsnavn, banekortnavn, baneformal, gyldigtil,
                 ST_X(ST_Transform(SHAPE, 4326)) lon, ST_Y(ST_Transform(SHAPE, 4326)) lat, SHAPE
          FROM stasjonsnode"
  (cd "$root" && tools/pipeline/baner.py)
  # Banene det spørres om: sporene til hver bane skjøtes til sammenhengende
  # streker og forenkles like mye som jernbanen i terrenglaget.
  "$ms" "$work/bane-linjer.geojson" \
    -dissolve code copy-fields=name_nb,name_en,alt,length \
    -simplify interval=100 \
    -o force precision=20 "$work/norge-baner.geojson"
}

# Kraft: vannkraftverkene, vindkraftverkene og transmisjonsnettet fra NVE.
# Kraftverkene er steder i Norge-pakken, og nettet et terrenglag (se
# `terreng_norge`). Kjøres etter `norge`, som har flatene til fylkene.
kraft() {
  (cd "$root" && tools/pipeline/kraft.py)
}

# Terrenglag: høyde, skog, tettbebyggelse, innsjøer, elver, veier, jernbane og
# kraftnett som tegnes oppå kartene. De kjøres etter kartene, fordi lagene klippes mot landet i dem.

# Høydebånd fra en høydemodell, som flater med feltene `lo` og `hi`.
#   $1 utsnitt, $2 høydemodell, $3 projeksjon, $4 utsnittet som
#   xmin,ymin,xmax,ymax, $5 rutestørrelse i meter, deretter nivåene
hoydeband() {
  local name="$1" dem="$2" proj="$3" bbox="$4" cell="$5"
  shift 5
  # Hav og manglende verdier blir null når tallene gjøres om til heltall
  # uten fortegn. Da trekker ikke havbunnen ned snittet langs kysten.
  gdal_translate -q -of VRT -ot UInt16 -a_nodata none "$dem" "$work/terreng-$name-kilde.vrt"
  # Først snittet i grove ruter, så en myk overgang til halvparten så store.
  # Det gir jevne kurver uten trappetrinn.
  # shellcheck disable=SC2086
  gdalwarp -q -overwrite -t_srs "$proj" -te ${bbox//,/ } -tr "$cell" "$cell" \
    -r average -ot Float32 "$work/terreng-$name-kilde.vrt" "$work/terreng-$name-grov.tif"
  gdalwarp -q -overwrite -tr "$((cell / 2))" "$((cell / 2))" -r cubicspline \
    "$work/terreng-$name-grov.tif" "$work/terreng-$name-dem.tif"
  # Et bånd går mellom to nivåer. Et nivå høyere enn alt land avslutter det
  # øverste.
  rm -f "$work/terreng-$name-band.geojson"
  gdal_contour -q -p -amin lo -amax hi -fl "$@" 9000 \
    "$work/terreng-$name-dem.tif" "$work/terreng-$name-band.geojson"
}

# Alt land fra et nivå og oppover, som én flate. Høydelagene ligger oppå
# hverandre.
#   $1 utsnitt, $2 nivå
hoydelag() {
  rm -f "$work/terreng-$1-$2-full.geojson"
  "$ms" "$work/terreng-$1-band.geojson" -filter "lo >= $2" remove-empty -dissolve \
    -o "$work/terreng-$1-$2-full.geojson"
}

# Gjør `terreng-<utsnitt>-<lag>-full.geojson` om til det ferdige laget. Laget
# forenkles før det klippes mot landet, så kanten mot sjøen blir stående. Til
# slutt legges punktene på rutenettet terrengfilen lagrer (`unit` i
# data/terrain), og flatene ryddes der. Uten det kan en smal tunge krysse seg
# selv når punktene rundes av.
#   $1 utsnitt, $2 lag, $3 forenkling i meter, $4 minste flate og hull i
#   kvadratmeter, $5 rutenett i meter, $6 uttrykk som gir laget egenskapene,
#   $7 landet laget klippes mot når det ikke er landet til utsnittet
terrenglag() {
  local base="$work/terreng-$1-$2" land="${7:-$work/terreng-$1-land.geojson}"
  rm -f "$base-enkel.geojson" "$base-klippet.geojson" "$base.geojson"
  # Et lag kan være tomt i et utsnitt, som land over 4000 meter i Europa. Da
  # skriver mapshaper en fil uten flater, eller ingen fil.
  [ -s "$base-full.geojson" ] || return 0
  "$ms" "$base-full.geojson" \
    -simplify interval="$3" \
    -clean gap-fill-area="$4" \
    -filter-islands min-area="$4" remove-empty \
    -o "$base-enkel.geojson"
  [ -s "$base-enkel.geojson" ] || return 0
  "$ms" "$base-enkel.geojson" \
    -clip "$land" remove-slivers \
    -o precision="$5" "$base-klippet.geojson"
  [ -s "$base-klippet.geojson" ] || return 0
  "$ms" "$base-klippet.geojson" \
    -clean \
    -filter-slivers min-area="$(($5 * $5 * 100))" remove-empty \
    -each "$6" \
    -o precision="$5" "$base.geojson"
}

# Slår de ferdige lagene i et utsnitt sammen til filen `kart-tools terrain`
# leser.
#   $1 utsnitt, deretter lagene
terrengfil() {
  local name="$1" layer files=()
  shift
  for layer in "$@"; do
    [ -s "$work/terreng-$name-$layer.geojson" ] && files+=("$work/terreng-$name-$layer.geojson")
  done
  "$ms" -i "${files[@]}" combine-files \
    -merge-layers force \
    -o force "$work/terreng-$name.geojson"
}

# Gjør veiene i et utsnitt om til filen `kart-tools terrain` leser. Kilden
# har feltet `road`, som er "main" for hovedveier og "minor" for resten.
# Veiene i hver klasse slås sammen til lange streker, så de forenkles jevnt
# og filen blir liten. Til slutt legges punktene på rutenettet til utsnittet.
#   $1 utsnitt, $2 kilde, $3 forenkling i meter, $4 rutenett i meter
veilag() {
  "$ms" "$2" \
    -dissolve road \
    -simplify interval="$3" \
    -o force precision="$4" "$work/terreng-$1-veier.geojson"
}

# Gjør jernbanen i et utsnitt om til filen `kart-tools terrain` leser, på
# samme måte som `veilag` gjør med veiene. Jernbanen ligger i en egen fil.
#   $1 utsnitt, $2 kilde, $3 forenkling i meter, $4 rutenett i meter
banelag() {
  "$ms" "$2" \
    -each 'road = "rail"' \
    -dissolve road \
    -simplify interval="$3" \
    -o force precision="$4" "$work/terreng-$1-bane.geojson"
}

# Gjør kraftnettet i et utsnitt om til filen `kart-tools terrain` leser, på
# samme måte som `banelag` gjør med jernbanen.
#   $1 utsnitt, $2 kilde, $3 forenkling i meter, $4 rutenett i meter
kraftlag() {
  "$ms" "$2" \
    -each 'road = "power"' \
    -dissolve road \
    -simplify interval="$3" \
    -o force precision="$4" "$work/terreng-$1-kraft.geojson"
}

# Gjør elvene i et utsnitt om til filen `kart-tools terrain` leser, på samme
# måte som `veilag` gjør med veiene.
#   $1 utsnitt, $2 kilde, $3 forenkling i meter, $4 rutenett i meter
elvelag() {
  "$ms" "$2" \
    -each 'road = "river"' \
    -dissolve road \
    -simplify interval="$3" \
    -o force precision="$4" "$work/terreng-$1-elver.geojson"
}

# Innsjøer som alt er skåret ut av flatene på kartet, som hull. De legges til
# laget med innsjøer slik de er, så de fyller hullene helt.
#   $1 utsnitt, $2 kartet, $3 minste hull i kvadratmeter, $4 rutenett i meter
innsjohull() {
  local base="$work/terreng-$1-innsjo" file files=()
  rm -f "$base-hull.geojson"
  # Hver ring i landet blir en flate, og det som ikke er land, er hullene.
  "$ms" "$2" -dissolve -o force "$base-land.geojson"
  "$ms" "$base-land.geojson" \
    -lines \
    -polygons \
    -erase "$base-land.geojson" \
    -explode \
    -filter "this.area >= $3" remove-empty \
    -dissolve \
    -each 'layer = "lake"' \
    -o precision="$4" "$base-hull.geojson"
  for file in "$base.geojson" "$base-hull.geojson"; do
    [ -s "$file" ] && files+=("$file")
  done
  "$ms" -i "${files[@]}" combine-files -merge-layers force -o force "$base.geojson"
}

# Norge: høyde fra ETOPO 2022, innsjøer og skog fra N250, tettbebyggelse og
# veier fra N1000, jernbane fra Bane NOR, og elver og kraftnett fra NVE. Kjøres
# etter `baner` og `kraft`.
terreng_norge() {
  local gdb n250 level
  # Skogen i N250 har nesten seks millioner punkter, og mapshaper får ellers
  # for lite minne.
  local -x NODE_OPTIONS="--max-old-space-size=12000"
  gdb="$(ls -d "$src"/*N1000Kartdata*.gdb)"
  n250="$(ls -d "$src"/n250/*.gdb)"
  rm -f "$work"/n250-{skog,innsjo}.geojson "$work"/n1000-{tettsted,bilveg}.geojson
  ogr2ogr -f GeoJSON -lco COORDINATE_PRECISION=0 "$work/n250-skog.geojson" "$n250" N250_Arealdekke_omrade \
    -where "objtype='Skog'" -select objtype 2>/dev/null
  ogr2ogr -f GeoJSON -lco COORDINATE_PRECISION=0 "$work/n250-innsjo.geojson" "$n250" N250_Arealdekke_omrade \
    -where "objtype IN ('Innsjø','InnsjøRegulert')" -select objtype 2>/dev/null
  ogr2ogr -f GeoJSON "$work/n1000-tettsted.geojson" "$gdb" N1000_Arealdekke_omrade \
    -where "objtype IN ('Tettbebyggelse','Industriområde')" -select objtype 2>/dev/null

  # Innsjøene klippes bare mot kysten, for de er selv hull i landet under.
  "$ms" "$work/norge.topojson" -filter 'kind=="unit"' -dissolve \
    -o force "$work/terreng-norge-kommuner.geojson"
  "$ms" "$work/n250-innsjo.geojson" -dissolve -o force "$work/terreng-norge-innsjo-full.geojson"
  terrenglag norge innsjo 80 200000 20 'layer="lake"' "$work/terreng-norge-kommuner.geojson"

  # De tre kartene over Norge deler lagene, men har hver sin kystlinje.
  # Lagene klippes mot det som er land på alle tre, så de aldri stikker ut i
  # sjøen. Innsjøene og isbreene med navn er flater på naturkartet og holdes
  # utenfor, så de står klart fram der, og breene blir lyse felt i fjellet
  # ellers. Innsjøene på naturkartet er grovere enn laget med innsjøer, så bare
  # det som er vann i begge holdes utenfor. Ellers ble det en bar stripe langs
  # bredden.
  "$ms" "$work/natur-land.topojson" -filter 'theme=="innsjo"' \
    -dissolve -o force "$work/terreng-norge-innsjo-navn.geojson"
  "$ms" "$work/terreng-norge-innsjo-navn.geojson" \
    -erase "$work/terreng-norge-innsjo.geojson" \
    -o force "$work/terreng-norge-bredder.geojson"
  "$ms" "$work/terreng-norge-innsjo-navn.geojson" \
    -clip "$work/terreng-norge-innsjo.geojson" \
    -o force "$work/terreng-norge-innsjo-felles.geojson"
  "$ms" "$work/natur-land.topojson" -filter 'code=="NO" || theme=="oy"' \
    -dissolve -o force "$work/terreng-land-natur-kart.geojson"
  "$ms" -i "$work/terreng-land-natur-kart.geojson" "$work/terreng-norge-bredder.geojson" combine-files \
    -merge-layers force -dissolve2 \
    -o force "$work/terreng-land-natur.geojson"
  "$ms" "$work/natur-fjord.topojson" -filter 'kind=="context" && code=="NO"' \
    -dissolve -o force "$work/terreng-land-fjord.geojson"
  "$ms" "$work/norge.topojson" -filter 'kind=="unit"' -dissolve \
    -clip "$work/terreng-land-natur.geojson" \
    -clip "$work/terreng-land-fjord.geojson" \
    -o force "$work/terreng-norge-land.geojson"

  gdalbuildvrt -q -overwrite "$work/etopo-norge.vrt" "$src"/etopo/ETOPO_2022_v1_15s_*.tif
  hoydeband norge "$work/etopo-norge.vrt" "$utm33" -250000,6350000,1250000,8050000 400 \
    300 600 1200 1800
  for level in 300 600 1200 1800; do
    hoydelag norge "$level"
    terrenglag norge "$level" 350 1500000 20 "layer=\"elevation\", min=$level"
  done
  "$ms" "$work/n250-skog.geojson" -dissolve -o force "$work/terreng-norge-skog-full.geojson"
  terrenglag norge skog 150 250000 20 'layer="forest"'
  "$ms" "$work/n1000-tettsted.geojson" -dissolve -o force "$work/terreng-norge-tettsted-full.geojson"
  terrenglag norge tettsted 80 0 20 'layer="urban"'

  terrengfil norge 300 600 1200 1800 skog tettsted innsjo

  # Elvene med et nedbørfelt på minst 500 km². En elv langs riksgrensen
  # svinger fram og tilbake over den, så elvene følges halvannen kilometer
  # inn i nabolandet. De går gjennom innsjøene, unntatt dem med navn, som er
  # flater det spørres om på naturkartet.
  rm -f "$work/nve-hovedelver.geojson"
  ogr2ogr -f GeoJSON "$work/nve-hovedelver.geojson" "$src/nve/hovedelver.json"
  "$ms" "$work/terreng-norge-kommuner.geojson" -buffer 1500 \
    -o force "$work/terreng-norge-kommuner-rundt.geojson"
  "$ms" "$work/norge.topojson" -dissolve -o force "$work/terreng-norge-alt-land.geojson"
  "$ms" "$work/nve-hovedelver.geojson" \
    -filter 'arealelverute_km2 >= 500' \
    -clip "$work/terreng-norge-kommuner-rundt.geojson" \
    -clip "$work/terreng-norge-alt-land.geojson" \
    -erase "$work/terreng-norge-innsjo-felles.geojson" \
    -o force "$work/terreng-norge-elver-full.geojson"
  elvelag norge "$work/terreng-norge-elver-full.geojson" 80 20

  # Europa- og riksveiene er hovedveier, og fylkesveiene er resten. Ferjene
  # er ikke med, så en vei slutter ved kaia. Broer og tunneler er veier, så
  # veiene klippes ikke mot landet.
  ogr2ogr -f GeoJSON "$work/n1000-bilveg.geojson" "$gdb" N1000_Samferdsel_senterlinje \
    -select vegkategori \
    -where "objtype='Veglenke' AND typeveg='enkelBilveg' AND vegkategori IN ('E','R','F')" 2>/dev/null
  "$ms" "$work/n1000-bilveg.geojson" \
    -each 'road = vegkategori=="F" ? "minor" : "main"' \
    -o force "$work/terreng-norge-veier-full.geojson"
  veilag norge "$work/terreng-norge-veier-full.geojson" 200 20
  # Jernbanen er sporene i drift, med broer og tunneler som veiene. Den er
  # det stasjonsbrettene handler om, og forenkles halvparten så mye.
  banelag norge "$work/bane-lenker.geojson" 100 20
  # Kraftledningene går rett fra mast til mast og tåler mer forenkling.
  kraftlag norge "$work/kraftnett.geojson" 200 20
}

# Ett bykart: innsjøer, skog, tettbebyggelse og veier fra N250, elver fra NVE
# og høyde fra ETOPO 2022. Lagene dekker kommunen, og vannet og veiene hele
# kartet.
#   $1 kart
terreng_by() {
  local name="bydeler-$1" n250 projeksjon utsnitt level
  n250="$(ls -d "$src"/n250/*.gdb)"
  projeksjon="$(projeksjon "$1")"
  utsnitt="$("$ms" "$work/$name.topojson" -info 2>&1 | sed -n 's/^Bounds: *//p')"
  "$ms" "$work/$name.topojson" -filter 'kind=="unit"' -dissolve \
    -o force "$work/terreng-$name-land.geojson"

  gdalbuildvrt -q -overwrite "$work/etopo-norge.vrt" "$src"/etopo/ETOPO_2022_v1_15s_*.tif
  hoydeband "$name" "$work/etopo-norge.vrt" "$projeksjon" "$utsnitt" 200 100 200 300 500
  for level in 100 200 300 500; do
    hoydelag "$name" "$level"
    terrenglag "$name" "$level" 80 250000 5 "layer=\"elevation\", min=$level"
  done
  rm -f "$work/terreng-$name"-{skog,tettsted,innsjo,veier,elver}-full.geojson
  # shellcheck disable=SC2086
  ogr2ogr -f GeoJSON -t_srs "$projeksjon" "$work/terreng-$name-skog-full.geojson" "$n250" N250_Arealdekke_omrade \
    -where "objtype = 'Skog'" -select objtype \
    -spat ${utsnitt//,/ } -spat_srs "$projeksjon" -clipdst ${utsnitt//,/ } 2>/dev/null
  terrenglag "$name" skog 40 100000 5 'layer="forest"'
  # shellcheck disable=SC2086
  ogr2ogr -f GeoJSON -t_srs "$projeksjon" "$work/terreng-$name-tettsted-full.geojson" "$n250" N250_Arealdekke_omrade \
    -where "objtype IN ('Tettbebyggelse','BymessigBebyggelse','Industriområde')" -select objtype \
    -spat ${utsnitt//,/ } -spat_srs "$projeksjon" -clipdst ${utsnitt//,/ } 2>/dev/null
  terrenglag "$name" tettsted 30 0 5 'layer="urban"'
  "$ms" "$work/$name.topojson" -dissolve -o force "$work/terreng-$name-alt-land.geojson"
  # shellcheck disable=SC2086
  ogr2ogr -f GeoJSON -t_srs "$projeksjon" "$work/terreng-$name-innsjo-full.geojson" "$n250" N250_Arealdekke_omrade \
    -where "objtype IN ('Innsjø','InnsjøRegulert')" -select objtype \
    -spat ${utsnitt//,/ } -spat_srs "$projeksjon" -clipdst ${utsnitt//,/ } 2>/dev/null
  terrenglag "$name" innsjo 20 20000 5 'layer="lake"' "$work/terreng-$name-alt-land.geojson"
  terrengfil "$name" 100 200 300 500 skog tettsted innsjo

  # Alle elvene NVE regner som hovedelver. Det er dem folk i byen kjenner,
  # som Akerselva, og ikke hver bekk.
  ogr2ogr -f GeoJSON -t_srs "$projeksjon" "$work/terreng-$name-elver-full.geojson" "$src/nve/byelver.json"
  "$ms" "$work/terreng-$name-elver-full.geojson" \
    -clip "$work/terreng-$name-alt-land.geojson" \
    -o force "$work/terreng-$name-elver-klippet.geojson"
  elvelag "$name" "$work/terreng-$name-elver-klippet.geojson" 20 5

  # Veiene deles som i Norge: europa- og riksveier er hovedveier, og
  # fylkesveiene er resten.
  # shellcheck disable=SC2086
  ogr2ogr -f GeoJSON -t_srs "$projeksjon" "$work/terreng-$name-veier-full.geojson" "$n250" N250_Samferdsel_senterlinje \
    -select vegkategori \
    -where "objtype='Veglenke' AND typeveg='enkelBilveg' AND vegkategori IN ('E','R','F')" \
    -spat ${utsnitt//,/ } -spat_srs "$projeksjon" -clipdst ${utsnitt//,/ } 2>/dev/null
  "$ms" "$work/terreng-$name-veier-full.geojson" \
    -each 'road = vegkategori=="F" ? "minor" : "main"' \
    -o force "$work/terreng-$name-veier-klasser.geojson"
  veilag "$name" "$work/terreng-$name-veier-klasser.geojson" 20 5
}

terreng_bydeler() {
  terreng_by oslo
  terreng_by bergen
  terreng_by stavanger
  terreng_by alesund
}

# Ett utsnitt av verden: høyde fra ETOPO 2022, og innsjøer, elver,
# tettbebyggelse og veier fra Natural Earth.
#   $1 utsnitt, $2 kartet lagene klippes mot, $3 uttrykket som velger
#   landet på det, $4 rangen hovedveiene har, $5 laveste rang en vei kan ha,
#   $6 laveste rang en elv kan ha, $7 rutestørrelse i høydemodellen i meter,
#   som styrer hvor grovt lagene tegnes, $8 rutenett i meter, deretter
#   nivåene i høydelagene
terreng_utsnitt() {
  local name="$1" map="$2" land="$3" main="$4" rank="$5" river="$6" cell="$7" grid="$8" level
  shift 8
  "$ms" "$map" -filter "$land" -dissolve \
    -o force "$work/terreng-$name-land.geojson"
  hoydeband "$name" "$src/etopo/ETOPO_2022_v1_60s_N90W180_surface.tif" \
    "$(projeksjon "$name")" "$(utsnitt "$name")" "$cell" "$@"
  for level in "$@"; do
    hoydelag "$name" "$level"
    terrenglag "$name" "$level" "$((cell * 3 / 5))" "$((4 * cell * cell))" "$grid" \
      "layer=\"elevation\", min=$level"
  done
  # Bare storbyene synes i denne målestokken. Mindre byer blir prikker som
  # støyer mer enn de hjelper.
  rm -f "$work/terreng-$name-tettsted-full.geojson"
  "$ms" "$src/ne_urban/ne_10m_urban_areas.shp" \
    -filter 'area_sqkm >= 100' \
    -proj "$(projeksjon "$name")" \
    -clip bbox="$(utsnitt "$name")" \
    -dissolve \
    -o "$work/terreng-$name-tettsted-full.geojson"
  terrenglag "$name" tettsted "$((cell / 3))" "$((cell * cell))" "$grid" 'layer="urban"'
  rm -f "$work/terreng-$name-innsjo-full.geojson"
  "$ms" "$src/ne_lakes/ne_10m_lakes.shp" \
    -proj "$(projeksjon "$name")" \
    -clip bbox="$(utsnitt "$name")" \
    -dissolve \
    -o "$work/terreng-$name-innsjo-full.geojson"
  terrenglag "$name" innsjo "$((cell / 10))" "$((2 * cell * cell))" "$grid" 'layer="lake"'
  # Kartet over USA har de store innsjøene skåret ut av flatene. På de andre
  # gjelder det bare Det kaspiske hav, som er større enn alle andre hull.
  local hole=100000000000
  [ "$name" = usa ] && hole="$((2 * cell * cell))"
  innsjohull "$name" "$map" "$hole" "$grid"
  terrengfil "$name" "$@" tettsted innsjo
  # Elvene har også en rang. De går gjennom innsjøene, så de henger sammen
  # der en innsjø er for liten til å være med.
  "$ms" "$src/ne_rivers/ne_10m_rivers_lake_centerlines.shp" \
    -filter "scalerank <= $river" \
    -filter-fields scalerank \
    -proj "$(projeksjon "$name")" \
    -clip bbox="$(utsnitt "$name")" \
    -clip "$work/terreng-$name-land.geojson" \
    -o force "$work/terreng-$name-elver-full.geojson"
  elvelag "$name" "$work/terreng-$name-elver-full.geojson" "$((cell * 2 / 3))" "$grid"
  # Natural Earth gir hver vei en rang, der 3 er de viktigste. Slaget står
  # bare for noen verdensdeler, så rangen bestemmer: veiene med rangen
  # `main` er hovedveier, og resten går til og med `rank`. Enda mindre veier
  # blir et tett nett i denne målestokken. Ferjer er ikke med, og veiene
  # klippes mot landet, så ingen vei ligger igjen på en øy kartet har tatt
  # bort.
  "$ms" "$src/ne_roads/ne_10m_roads.shp" \
    -filter "type.indexOf(\"Ferry\") != 0 && scalerank <= $rank" \
    -each "road = scalerank == $main ? \"main\" : \"minor\"" \
    -filter-fields road \
    -proj "$(projeksjon "$name")" \
    -clip bbox="$(utsnitt "$name")" \
    -clip "$work/terreng-$name-land.geojson" \
    -o force "$work/terreng-$name-veier-full.geojson"
  veilag "$name" "$work/terreng-$name-veier-full.geojson" "$cell" "$grid"
}

# Ett kart i verdensmålestokk med enheter på land. Lagene dekker enhetene
# på kartet og ikke landene rundt. Rang 3 er hovedveier, og resten går til
# og med rang 6, for både veier og elver.
#   $1 kart, $2 rutestørrelse, $3 rutenett, deretter nivåene i høydelagene
terreng_ne() {
  local name="$1"
  shift
  terreng_utsnitt "$name" "$work/$name.topojson" 'kind=="unit"' 3 6 6 "$@"
}

# Verdensdelene. Europakartet viser minst og er finest, Asiakartet viser
# mest.
terreng_verden() {
  local name
  terreng_ne europa 3000 200 500 1000 2000 4000
  terreng_ne asia 6000 400 500 1000 2000 4000
  for name in afrika nord-amerika sor-amerika oseania; do
    terreng_ne "$name" 5000 400 500 1000 2000 4000
  done
}

# Ett kart fra Polarinstituttet: høyde fra ETOPO 2022, og isbreene, innsjøene
# og veiene fra kartdataene. Det vokser ikke skog der, og kartene har ikke
# tettbebyggelse som flater. Veiene er få og korte, og alle er hovedveier.
#   $1 kart, $2 breflatene, $3 veiene, $4 rutestørrelse i høydemodellen,
#   $5 forenkling av flatene i meter, $6 forenkling av veiene i meter,
#   $7 rutenett i meter, $8 innsjøene, deretter nivåene
terreng_polarkart() {
  local name="$1" ice="$2" roads="$3" cell="$4" detail="$5" road_detail="$6" grid="$7" lakes="$8" proj utsnitt level
  shift 8
  proj="$(projeksjon "$name")"
  utsnitt="$("$ms" "$work/$name.topojson" -info 2>&1 | sed -n 's/^Bounds: *//p')"
  "$ms" "$work/$name.topojson" -dissolve -o force "$work/terreng-$name-land.geojson"

  gdalbuildvrt -q -overwrite "$work/etopo-polar.vrt" "$src"/etopo/ETOPO_2022_v1_15s_*.tif
  hoydeband "$name" "$work/etopo-polar.vrt" "$proj" "$utsnitt" "$cell" "$@"
  for level in "$@"; do
    hoydelag "$name" "$level"
    terrenglag "$name" "$level" "$detail" "$((detail * detail * 10))" "$grid" "layer=\"elevation\", min=$level"
  done
  rm -f "$work/terreng-$name-is-kilde.geojson" "$work/terreng-$name-is-full.geojson"
  ogr2ogr -f GeoJSON -t_srs "$proj" -dim XY "$work/terreng-$name-is-kilde.geojson" "$ice" -select OBJTYPE
  "$ms" "$work/terreng-$name-is-kilde.geojson" -dissolve -o force "$work/terreng-$name-is-full.geojson"
  terrenglag "$name" is "$detail" "$((detail * detail * 10))" "$grid" 'layer="ice"'
  # Innsjøene som er tørre det meste av året (TørrInnsjø) er ikke med.
  rm -f "$work/terreng-$name-innsjo-kilde.geojson" "$work/terreng-$name-innsjo-full.geojson"
  ogr2ogr -f GeoJSON -t_srs "$proj" -dim XY "$work/terreng-$name-innsjo-kilde.geojson" "$lakes" \
    -select OBJTYPE -where "OBJTYPE NOT LIKE 'T%'"
  "$ms" "$work/terreng-$name-innsjo-kilde.geojson" -dissolve -o force "$work/terreng-$name-innsjo-full.geojson"
  terrenglag "$name" innsjo "$((detail / 3))" "$((detail * detail))" "$grid" 'layer="lake"'
  # Lagunene på Jan Mayen er skåret ut av øya.
  if [ "$name" = jan-mayen ]; then
    innsjohull "$name" "$work/$name.topojson" "$((detail * detail))" "$grid"
  fi
  terrengfil "$name" "$@" is innsjo

  rm -f "$work/terreng-$name-veier-kilde.geojson"
  ogr2ogr -f GeoJSON -t_srs "$proj" -dim XY "$work/terreng-$name-veier-kilde.geojson" "$roads" \
    -select OBJTYPE -where "OBJTYPE = 'Veg'"
  "$ms" "$work/terreng-$name-veier-kilde.geojson" -each 'road="main"' \
    -o force "$work/terreng-$name-veier-full.geojson"
  veilag "$name" "$work/terreng-$name-veier-full.geojson" "$road_detail" "$grid"
}

terreng_polar() {
  local np="$src/npolar"
  # Det høyeste fjellet på Svalbard er 1713 meter, så trinnene står tettere
  # enn på fastlandet. Jan Mayen har de samme trinnene, så innstillingene
  # kan si dem på én linje.
  # S1000 har ikke veiene, så de er fra kartet i 1:250 000.
  terreng_polarkart svalbard "$np/NP_S1000_SHP/NP_S1000_SHP/S1000_Isbreer_f.shp" \
    "$np/S250_SHP/S250_SHP/S250_TekniskSituasjon_l.shp" 400 350 60 20 \
    "$np/NP_S1000_SHP/NP_S1000_SHP/S1000_Vann_f.shp" \
    200 400 700 1000
  rm -f "$work/terreng-svalbard-elver-full.geojson"
  ogr2ogr -f GeoJSON -t_srs "$(projeksjon svalbard)" -dim XY "$work/terreng-svalbard-elver-full.geojson" \
    "$np/NP_S1000_SHP/NP_S1000_SHP/S1000_Vann_l.shp" -select OBJTYPE -where "OBJTYPE = 'ElvBekk'"
  elvelag svalbard "$work/terreng-svalbard-elver-full.geojson" 200 20
  terreng_polarkart jan-mayen "$np/J50_SHP/J50_SHP/J50_Isbreer_f.shp" \
    "$np/J50_SHP/J50_SHP/J50_TekniskSituasjon_l.shp" 200 60 20 5 \
    "$np/J50_SHP/J50_SHP/J50_Vann_f.shp" \
    200 400 700 1000
}

# USA: like fint som Europa, for spilleren går nær de små delstatene. Det
# øverste trinnet er 3000 meter, som viser de høyeste fjellene i vest.
terreng_usa() {
  terreng_ne usa 3000 200 500 1000 2000 3000
}

# Verdenskartet med havene. Det viser tre ganger så mye som Asiakartet, så
# lagene er grovere. Bare de viktigste veiene er med, og ingen av dem er
# hovedveier: i denne målestokken dekker de landet og tar blikket fra havene,
# så de vises bare når spilleren ber om alle veiene.
terreng_hav() {
  terreng_utsnitt verden "$work/hav-verden.topojson" 'kind=="context"' 0 3 3 \
    12000 500 500 1000 2000 4000
}

# Høydene under ett kart, som skygger og hever det i 3D: et gråtonebilde med
# 16 biter, og en JSON-fil som sier hvor det ligger. `kart-tools` legger dem i
# terrengfilen, deler dem i lag og tar bort det som ligger langt fra kartet.
#   $1 utsnitt, $2 høydemodell, $3 projeksjon, $4 utsnittet som
#   xmin,ymin,xmax,ymax, $5 de fineste rutene i meter, $6 trinnet hvert lag
#   rundes av til, i meter, fra det groveste til det fineste, $7 utjevningen,
#   $8 høydemodell for nabolandene der den første ikke har noe
hoydekart() {
  local name="$1" dem="$2" proj="$3" cell="$5" rounding="$6" resample="$7" fill="${8:-}"
  local ut="$work/hoyder-$name" coarse xmin ymin xmax ymax commas="${6//[^,]/}"
  # Hvert lag har dobbelt så brede ruter som det neste. Utsnittet utvides til
  # hele ruter i det groveste.
  coarse=$((cell << ${#commas}))
  IFS=, read -r xmin ymin xmax ymax < <(awk -v b="$4" -v c="$coarse" 'BEGIN {
    split(b, v, ",")
    for (i = 1; i <= 2; i++) { v[i] = int(v[i] / c - 1) * c; v[i + 2] = int(v[i + 2] / c + 1) * c }
    printf "%d,%d,%d,%d\n", v[1], v[2], v[3], v[4]
  }')
  # Hav og manglende verdier blir null når tallene gjøres om til heltall uten
  # fortegn. Da trekker ikke havbunnen ned snittet langs kysten.
  hoydebilde() {
    gdal_translate -q -of VRT -ot UInt16 -a_nodata none "$1" "$2-kilde.vrt"
    gdalwarp -q -overwrite -multi -wm 2000 -t_srs "$proj" -te "$xmin" "$ymin" "$xmax" "$ymax" \
      -tr "$3" "$3" -r "$4" -ot Float32 -dstnodata none -wo INIT_DEST=0 "$2-kilde.vrt" "$2.tif"
    gdal_translate -q -ot UInt16 -a_nodata none -scale 0 12000 0 60000 -of PNG "$2.tif" "$2.png"
  }
  hoydebilde "$dem" "$ut" "$cell" "$resample"
  [ -z "$fill" ] || hoydebilde "$fill" "$ut-utenfor" "$coarse" average
  # Kartene har y nedover.
  echo "{\"image\": \"hoyder-$name.png\", ${fill:+\"fill\": \"hoyder-$name-utenfor.png\", }\"bounds\": [$xmin, $((-ymax)), $xmax, $((-ymin))], \"step\": 0.2, \"rounding\": [$rounding]}" \
    > "$ut.json"
}

# Dybdene i havet rundt ett kart, som et gråtonebilde med 16 biter `kart-tools`
# leser. Én verdi er 0,2 meter. Rutenettet er grovt, for fargene i havet er
# myke, og dybdemodellen har en knapp kilometer mellom punktene.
#   $1 kart, $2 projeksjon, $3 utsnittet som xmin,ymin,xmax,ymax, $4 antall
#   ruter langs den lengste siden, uten er det 800. Havet synes et stykke
#   utenfor kartet, så rutenettet er 15 % større til hver side. $5 hvor mange
#   ruter havet fortsetter inn under landet, og hvor det er helt borte
dybdekart() {
  local ut="$work/dybder-$1" cell xmin ymin xmax ymax
  IFS=, read -r cell xmin ymin xmax ymax < <(awk -v b="$3" -v n="${4:-800}" 'BEGIN {
    split(b, v, ",")
    w = v[3] - v[1]; h = v[4] - v[2]; c = int((w > h ? w : h) / n / 10 + 1) * 10
    if (c < 300) c = 300
    m = (w > h ? w : h) * 0.15
    for (i = 1; i <= 2; i++) { v[i] = int((v[i] - m) / c) * c; v[i + 2] = int((v[i + 2] + m) / c) * c }
    printf "%d,%d,%d,%d,%d\n", c, v[1], v[2], v[3], v[4]
  }')
  # Land blir null når tallene gjøres om til heltall uten fortegn, og null
  # regnes som manglende. Da er dybden i en fjord snittet av bare fjorden.
  # `kart-tools` fyller inn under landet. Rundt Norge ligger den fineste
  # utgaven oppå den som dekker hele verden.
  local fine kilder=()
  gdal_translate -q -of VRT -ot UInt16 -a_nodata 0 -scale -12000 0 60000 0 \
    "$src/etopo/ETOPO_2022_v1_30s_N90W180_surface.tif" "$ut-kilde.vrt"
  kilder+=("$ut-kilde.vrt")
  if [ "$cell" -lt 3000 ]; then
    for fine in "$src"/etopo/ETOPO_2022_v1_15s_*.tif; do
      gdal_translate -q -of VRT -ot UInt16 -a_nodata 0 -scale -12000 0 60000 0 \
        "$fine" "$ut-$(basename "$fine" .tif).vrt"
      kilder+=("$ut-$(basename "$fine" .tif).vrt")
    done
  fi
  gdalwarp -q -overwrite -multi -wm 2000 -t_srs "$2" -te "$xmin" "$ymin" "$xmax" "$ymax" \
    -tr "$cell" "$cell" -r "$([ "$cell" -ge 900 ] && echo average || echo cubicspline)" \
    -ot UInt16 -srcnodata 0 -dstnodata 0 "${kilder[@]}" "$ut.tif"
  gdal_translate -q -a_nodata none -of PNG "$ut.tif" "$ut.png"
  # Kartene har y nedover.
  echo "{\"image\": \"dybder-$1.png\", \"bounds\": [$xmin, $((-ymax)), $xmax, $((-ymin))], \"step\": 0.2, \"rounding\": [1.0], \"land\": [${5:-5,9}]}" \
    > "$ut.json"
}

# Dybdene rundt alle kartene. Bygger på kartene, som `hoyder`.
dybder() {
  local name
  dybdekart norge "$utm33" -250000,6350000,1250000,8050000
  for name in oslo bergen stavanger alesund; do
    dybdekart "bydeler-$name" "$(projeksjon "$name")" \
      "$("$ms" "$work/bydeler-$name.topojson" -info 2>&1 | sed -n 's/^Bounds: *//p')"
  done
  for name in svalbard jan-mayen; do
    dybdekart "$name" "$(projeksjon "$name")" \
      "$("$ms" "$work/$name.topojson" -info 2>&1 | sed -n 's/^Bounds: *//p')"
  done
  for name in europa usa afrika asia nord-amerika sor-amerika oseania; do
    dybdekart "$name" "$(projeksjon "$name")" "$(utsnitt "$name")"
  done
  # På kartet over havene er det havbunnen spilleren ser på.
  dybdekart verden "$(projeksjon verden)" "$(utsnitt verden)" 1600 0,2
}

# Høydene under alle kartene. Bygger på kartene, for byene, øyene og
# verdensdelene får utsnittet sitt fra dem.
hoyder() {
  local name world="$src/etopo/ETOPO_2022_v1_30s_N90W180_surface.tif"
  local norway="$work/nhm.vrt" outside="$work/etopo-hoyder.vrt"
  gdalbuildvrt -q -overwrite "$outside" "$src"/etopo/ETOPO_2022_v1_15s_*.tif
  gdalbuildvrt -q -overwrite "$norway" "$src"/nhm/nhm-*.tif
  hoydekart norge "$norway" "$utm33" -99200,6400800,1260000,8000000 100 8,8,10,14 average "$outside"
  for name in oslo bergen stavanger alesund; do
    gdalbuildvrt -q -overwrite "$work/nhm-$name.vrt" "$src"/nhm/"$name"-*.tif
    hoydekart "bydeler-$name" "$work/nhm-$name.vrt" "$(projeksjon "$name")" \
      "$("$ms" "$work/bydeler-$name.topojson" -info 2>&1 | sed -n 's/^Bounds: *//p')" 25 3,3,3,4 bilinear
  done
  # Havet er uten verdi i modellene fra Polarinstituttet. Her blir det null.
  gdalwarp -q -overwrite -dstnodata none -wo INIT_DEST=0 "$src/npolar/SvalbardDTM50/S0_DTM50.tif" "$work/svalbard-modell.tif"
  gdalwarp -q -overwrite -dstnodata none -wo INIT_DEST=0 "$src/npolar/JanMayenDTM5/J0_DTM5_2016.tif" "$work/jan-mayen-modell.tif"
  hoydekart svalbard "$work/svalbard-modell.tif" "$(projeksjon svalbard)" \
    "$("$ms" "$work/svalbard.topojson" -info 2>&1 | sed -n 's/^Bounds: *//p')" 100 8,8,10,14 average
  hoydekart jan-mayen "$work/jan-mayen-modell.tif" "$(projeksjon jan-mayen)" \
    "$("$ms" "$work/jan-mayen.topojson" -info 2>&1 | sed -n 's/^Bounds: *//p')" 25 3,3,4 average
  # Verdensdelene ses lenger unna, så rutene og trinnene er grovere.
  hoydekart europa "$world" "$(projeksjon europa)" "$(utsnitt europa)" 1000 25,35,60 cubic
  hoydekart usa "$world" "$(projeksjon usa)" "$(utsnitt usa)" 1250 25,40,70 cubic
  for name in afrika asia nord-amerika sor-amerika oseania; do
    hoydekart "$name" "$world" "$(projeksjon "$name")" "$(utsnitt "$name")" 2000 30,50,90 average
  done
  hoydekart verden "$world" "$(projeksjon verden)" "$(utsnitt verden)" 5000 40,60,110 average
}

terreng() { terreng_norge; terreng_bydeler; terreng_verden; terreng_usa; terreng_hav; terreng_polar; hoyder; dybder; }

# Tallene spillet viser om en forekomst når svaret er gitt. Kjøres etter
# kartene, fordi den leser filene de skriver.
fakta() {
  local kind
  # Folketall og areal per land. Arealet regnes på kula, før projeksjon.
  "$ms" "$ne" \
    -each 'code = ISO_A2_EH == "AX" ? "FI" : (ADM0_A3 == "USG" ? "CU" : (ISO_A2_EH == "-99" ? ADM0_A3 : ISO_A2_EH)), pop = POP_EST, km2 = this.area / 1e6' \
    -filter-fields code,pop,km2 \
    -o "$work/ne-land-fakta.csv"
  # Hvor mye av hver naturflate som ligger i hvert fylke. Fylkesflatene går
  # ut i sjøen, så fjorder og øyer får også et fylke.
  "$ms" "$work/n1000_admin.geojson" -dissolve fylkesnavn -o "$work/fylker-sjo.geojson"
  for kind in innsjo isbre oy fjord; do
    "$ms" -i "$work/natur-$kind-flater.geojson" "$work/fylker-sjo.geojson" combine-files \
      -union fields=code,fylkesnavn \
      -each 'km2=this.area/1e6' \
      -filter '!!code && !!fylkesnavn' \
      -o "$work/natur-$kind-fylker.csv"
  done
  # Tettstedene til SSB, som gir byene og stedene folketallet. Flatene følger
  # hver bygning, så de forenkles til ti meter.
  rm -f "$work/ssb-tettsteder.geojson"
  ogr2ogr -f GeoJSON "$work/ssb-tettsteder.geojson" "$(ls -d "$src"/tettsteder/*.gdb)" tettsted \
    -select tettstednummer,tettstednavn -simplify 10 -lco COORDINATE_PRECISION=0 \
    --config OGR_ORGANIZE_POLYGONS ONLY_CCW
  (cd "$root" && tools/pipeline/fakta.py norge && tools/pipeline/fakta.py natur && tools/pipeline/fakta.py verden)
}

case "${1:-alle}" in
  norge) norge ;;
  europa | afrika | asia | oseania | verden | hovedsteder | byer | bydeler | natur | hav | veier | baner | kraft | usa | fakta | terreng | svalbard | polar) "$1" ;;
  jan-mayen) jan_mayen ;;
  nord-amerika) nord_amerika ;;
  sor-amerika) sor_amerika ;;
  terreng-norge) terreng_norge ;;
  terreng-bydeler) terreng_bydeler ;;
  terreng-verden) terreng_verden ;;
  terreng-usa) terreng_usa ;;
  terreng-hav) terreng_hav ;;
  terreng-polar) terreng_polar ;;
  hoyder) hoyder ;;
  dybder) dybder ;;
  alle) norge; byer; bydeler; veier; baner; kraft; natur; verden; usa; hav; polar; fakta; terreng ;;
  *) echo "bruk: build.sh [norge|bydeler|baner|kraft|natur|verden|<verdensdel>|usa|hav|polar|fakta|terreng|hoyder|dybder|alle]" >&2; exit 1 ;;
esac
