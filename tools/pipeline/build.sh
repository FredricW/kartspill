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
    # Bykartene har sentrum i byen, så nord er opp.
    oslo | oslo-2028) laea 59.9 10.8 ;;
    bergen) laea 60.35 5.4 ;;
    stavanger) laea 58.95 5.7 ;;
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

# Bydelene i de største byene, med ett kart per by. Flatene er Kartverkets
# grunnkretser, slått sammen etter SSBs bydelsinndeling og klippet mot sjøen
# i N250. N1000 er for grovt til et kart over én by. Nabokommunene er
# bakgrunn, og de er også grunnkretser, så grensen mot byen passer.
#
# Hvert kart har en flatetro projeksjon med sentrum i byen (`projeksjon`),
# så nord er opp. I UTM-sone 33 ligger Bergen og Stavanger åtte grader på
# skrå.
#   $1 kart, $2 kommunenummer, $3 tabellen med bydelen til hver krets når
#   kartet har en annen inndeling enn dagens
bydelskart() {
  local id="$1" nummer="$2" tabell="${3:-$work/bydeler-kretser.csv}" kretser n250 projeksjon utsnitt
  kretser="$(ls -d "$src"/grunnkretser/*.gdb)"
  n250="$(ls -d "$src"/n250/*.gdb)"
  projeksjon="$(projeksjon "$id")"
  rm -f "$work/bydeler-$id"-*.geojson
  ogr2ogr -f GeoJSON -t_srs "$projeksjon" "$work/bydeler-$id-kretser.geojson" "$kretser" Grunnkrets \
    -where "kommunenummer = '$nummer'"
  # Utsnittet er kommunen med seks kilometer rundt.
  utsnitt="$(ogrinfo -so -al "$work/bydeler-$id-kretser.geojson" \
    | sed -n 's/^Extent: (\(.*\), \(.*\)) - (\(.*\), \(.*\))$/\1 \2 \3 \4/p' \
    | awk '{ printf "%d %d %d %d", $1 - 6000, $2 - 6000, $3 + 6000, $4 + 6000 }')"
  # shellcheck disable=SC2086
  ogr2ogr -f GeoJSON -t_srs "$projeksjon" "$work/bydeler-$id-naboer.geojson" "$kretser" Grunnkrets \
    -where "kommunenummer <> '$nummer'" -spat $utsnitt -spat_srs "$projeksjon" -clipdst $utsnitt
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

# Terrenglag: høyde, skog, tettbebyggelse og veier som tegnes oppå kartene.
# De kjøres etter kartene, fordi lagene klippes mot landet i dem.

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
#   kvadratmeter, $5 rutenett i meter, $6 uttrykk som gir laget egenskapene
terrenglag() {
  local base="$work/terreng-$1-$2"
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
    -clip "$work/terreng-$1-land.geojson" remove-slivers \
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

# Norge: høyde fra ETOPO 2022, skog, tettbebyggelse og veier fra N1000.
terreng_norge() {
  local gdb level
  gdb="$(ls -d "$src"/*N1000Kartdata*.gdb)"
  rm -f "$work"/n1000-{skog,tettsted,bilveg}.geojson
  ogr2ogr -f GeoJSON "$work/n1000-skog.geojson" "$gdb" N1000_Arealdekke_omrade \
    -where "objtype='Skog'" -select objtype 2>/dev/null
  ogr2ogr -f GeoJSON "$work/n1000-tettsted.geojson" "$gdb" N1000_Arealdekke_omrade \
    -where "objtype IN ('Tettbebyggelse','Industriområde')" -select objtype 2>/dev/null

  # De tre kartene over Norge deler lagene, men har hver sin kystlinje.
  # Lagene klippes mot det som er land på alle tre, så de aldri stikker ut i
  # sjøen. Innsjøene og isbreene med navn er flater på naturkartet og holdes
  # utenfor, så de står klart fram der og blir lyse felt i fjellet ellers.
  "$ms" "$work/natur-land.topojson" -filter 'code=="NO" || theme=="oy"' \
    -dissolve -o force "$work/terreng-land-natur.geojson"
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
  "$ms" "$work/n1000-skog.geojson" -dissolve -o force "$work/terreng-norge-skog-full.geojson"
  terrenglag norge skog 600 4000000 20 'layer="forest"'
  "$ms" "$work/n1000-tettsted.geojson" -dissolve -o force "$work/terreng-norge-tettsted-full.geojson"
  terrenglag norge tettsted 80 0 20 'layer="urban"'
  terrengfil norge 300 600 1200 1800 skog tettsted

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
}

# Ett bykart: skog, tettbebyggelse og veier fra N250, og høyde fra ETOPO
# 2022. Lagene dekker kommunen, og veiene hele kartet.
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
  rm -f "$work/terreng-$name"-{skog,tettsted,veier}-full.geojson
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
  terrengfil "$name" 100 200 300 500 skog tettsted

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
}

# Verdensdelene: høyde fra ETOPO 2022, tettbebyggelse og veier fra Natural
# Earth.
terreng_verden() {
  local name cell grid level
  for name in europa afrika asia nord-amerika sor-amerika oseania; do
    # Rutestørrelsen i høydemodellen styrer hvor grovt lagene tegnes.
    # Europakartet viser minst og er finest, Asiakartet viser mest.
    case "$name" in
      europa) cell=3000 grid=200 ;;
      asia) cell=6000 grid=400 ;;
      *) cell=5000 grid=400 ;;
    esac
    "$ms" "$work/$name.topojson" -filter 'kind=="unit"' -dissolve \
      -o force "$work/terreng-$name-land.geojson"
    hoydeband "$name" "$src/etopo/ETOPO_2022_v1_60s_N90W180_surface.tif" \
      "$(projeksjon "$name")" "$(utsnitt "$name")" "$cell" 500 1000 2000 4000
    for level in 500 1000 2000 4000; do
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
    terrengfil "$name" 500 1000 2000 4000 tettsted
    # Natural Earth gir hver vei en rang, der 3 er de viktigste. Slaget står
    # bare for noen verdensdeler, så rangen bestemmer: rang 3 er hovedveier,
    # og resten går til og med rang 6. Enda mindre veier blir et tett nett i
    # denne målestokken. Ferjer er ikke med, og veiene klippes mot landet, så
    # ingen vei ligger igjen på en øy kartet har tatt bort.
    "$ms" "$src/ne_roads/ne_10m_roads.shp" \
      -filter 'type.indexOf("Ferry") != 0 && scalerank <= 6' \
      -each 'road = scalerank == 3 ? "main" : "minor"' \
      -filter-fields road \
      -proj "$(projeksjon "$name")" \
      -clip bbox="$(utsnitt "$name")" \
      -clip "$work/terreng-$name-land.geojson" \
      -o force "$work/terreng-$name-veier-full.geojson"
    veilag "$name" "$work/terreng-$name-veier-full.geojson" "$cell" "$grid"
  done
}

# Ett kart fra Polarinstituttet: høyde fra ETOPO 2022, og isbreene og veiene
# fra kartdataene. Det vokser ikke skog der, og kartene har ikke
# tettbebyggelse som flater. Veiene er få og korte, og alle er hovedveier.
#   $1 kart, $2 breflatene, $3 veiene, $4 rutestørrelse i høydemodellen,
#   $5 forenkling av flatene i meter, $6 forenkling av veiene i meter,
#   $7 rutenett i meter, deretter nivåene
terreng_polarkart() {
  local name="$1" ice="$2" roads="$3" cell="$4" detail="$5" road_detail="$6" grid="$7" proj utsnitt level
  shift 7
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
  terrengfil "$name" "$@" is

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
    200 400 700 1000
  terreng_polarkart jan-mayen "$np/J50_SHP/J50_SHP/J50_Isbreer_f.shp" \
    "$np/J50_SHP/J50_SHP/J50_TekniskSituasjon_l.shp" 200 60 20 5 \
    200 400 700 1000
}

terreng() { terreng_norge; terreng_bydeler; terreng_verden; terreng_polar; }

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
  europa | afrika | asia | oseania | verden | hovedsteder | byer | bydeler | natur | veier | fakta | terreng | svalbard | polar) "$1" ;;
  jan-mayen) jan_mayen ;;
  nord-amerika) nord_amerika ;;
  sor-amerika) sor_amerika ;;
  terreng-norge) terreng_norge ;;
  terreng-bydeler) terreng_bydeler ;;
  terreng-verden) terreng_verden ;;
  terreng-polar) terreng_polar ;;
  alle) norge; byer; bydeler; veier; natur; verden; polar; fakta; terreng ;;
  *) echo "bruk: build.sh [norge|bydeler|natur|polar|verden|<verdensdel>|fakta|terreng|alle]" >&2; exit 1 ;;
esac
