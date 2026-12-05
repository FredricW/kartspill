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

europa() {
  # Alle land i utsnittet blir enheter. Hvilke det spørres om, står i
  # data/datasets/verden/europa.json. Åland tegnes som en del av Finland.
  "$ms" "$ne" \
    -each 'code = ISO_A2_EH == "AX" ? "FI" : (ISO_A2_EH == "-99" ? ADM0_A3 : ISO_A2_EH), name = NAME' \
    -clip bbox=-28,30,62,73 \
    -dissolve code copy-fields=name \
    -proj '+proj=laea +lat_0=53 +lon_0=14 +ellps=WGS84 +units=m +no_defs' \
    -clip bbox=-2450000,-2350000,2350000,2250000 \
    -filter-islands min-area=4000000 \
    -each 'kind="unit", parent="", parent_name=""' \
    -filter-fields kind,code,name,parent,parent_name \
    -rename-layers map \
    -clean \
    -o "$work/europa.topojson" format=topojson no-quantization
}

case "${1:-alle}" in
  norge) norge ;;
  europa) europa ;;
  alle) norge; europa ;;
  *) echo "bruk: build.sh [norge|europa|alle]" >&2; exit 1 ;;
esac
