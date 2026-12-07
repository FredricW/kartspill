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
projeksjon() {
  case "$1" in
    europa) laea 53 14 ;;
    afrika) laea 1 17 ;;
    asia) laea 30 88 ;;
    nord-amerika) laea 42 -96 ;;
    sor-amerika) laea -21 -60 ;;
    oseania) laea -17 152 ;;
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

# Veinettet i N1000: europa-, riks- og fylkesveier med bilferjer. Sammen
# henger de i ett nett, så appen kan regne ut ruter selv. Stedene er byene og
# tettstedene i N1000, som rutene går mellom og forbi.
veier() {
  local gdb ssr kind
  gdb="$(ls -d "$src"/*N1000Kartdata*.gdb)"
  ssr="$(ls -d "$src"/stedsnavn/*.gdb)"
  rm -f "$work/n1000-veg.geojson" "$work/n1000-steder.csv" "$work"/ssr-steder-*.geojson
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
      -select stedsnummer -where "navneobjekttype IN ('by','tettsted')"
  done
  (cd "$root" && tools/pipeline/punkter.py steder)
}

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
  (cd "$root" && tools/pipeline/fakta.py norge && tools/pipeline/fakta.py natur && tools/pipeline/fakta.py verden)
}

case "${1:-alle}" in
  norge) norge ;;
  europa | afrika | asia | oseania | verden | hovedsteder | byer | natur | veier | fakta) "$1" ;;
  nord-amerika) nord_amerika ;;
  sor-amerika) sor_amerika ;;
  alle) norge; byer; veier; natur; verden; fakta ;;
  *) echo "bruk: build.sh [norge|natur|verden|<verdensdel>|fakta|alle]" >&2; exit 1 ;;
esac
