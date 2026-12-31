#!/usr/bin/env bash
# Henter Nasjonal høydemodell fra Kartverket til mappen $1: hele Norge med 50
# meter mellom høydene, og byene med bydelskart med 20. Tjenesten gir 3840 x
# 2160 høyder om gangen, så landet hentes i ruter. En rute som er hentet, står.
set -euo pipefail
cd "$1"
#   $1 navn, $2 meter mellom høydene, $3 og $4 hjørnet nederst til venstre
hent() {
  local ut="$1-$3-$4.tif" kant
  [ -s "$ut" ] && return 0
  kant="$3,$4,$(($3 + 3840 * $2)),$(($4 + 2160 * $2))"
  curl -sSf --retry 4 --retry-all-errors --max-time 300 -o "$ut.del" "https://wcs.geonorge.no/skwms1/wcs.hoyde-dtm-nhm-25833?service=WCS&version=1.0.0&request=GetCoverage&coverage=nhm_dtm_topo_25833&crs=EPSG:25833&bbox=$kant&resx=$2&resy=$2&format=GeoTIFF&interpolation=bilinear"
  gdal_translate -q -co COMPRESS=DEFLATE -co PREDICTOR=3 -co TILED=YES "$ut.del" "$ut.ny.tif"
  mv "$ut.ny.tif" "$ut"
  rm "$ut.del"
}
export -f hent
{
  for ((x = -100000; x <= 1052000; x += 192000)); do
    for ((y = 6400000; y <= 7912000; y += 108000)); do echo "nhm 50 $x $y"; done
  done
  # Byene ligger midt i en stabel på en eller to ruter.
  echo "oslo 20 223000 6613000"
  echo "oslo 20 223000 6656200"
  echo "bergen 20 -66000 6686500"
  echo "bergen 20 -66000 6729700"
  echo "stavanger 20 -64000 6544000"
  echo "stavanger 20 -64000 6587200"
  echo "alesund 20 14000 6934000"
} | xargs -P 3 -L 1 bash -c 'set -euo pipefail; hent "$@"' hent
