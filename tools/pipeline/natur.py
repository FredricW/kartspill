#!/usr/bin/env python3
"""Navn og steder for naturbrettene i Norge.

    natur.py navn      stedsnavnene i N1000 + stedene fra stedsnavnregisteret
    natur.py flater    hvilken flate som hører til hvilket navn

Kjøres fra roten av repoet, av build.sh.
"""

import csv
import json
import math
import sys
from pathlib import Path

WORK = Path(".cache/work")

# Flater i fjordkatalogen over denne størrelsen, i kvadratkilometer, regnes
# som åpent hav.
OPEN_SEA = 250

# Navneobjekttypene i N1000 som blir til hvert slag naturnavn.
KINDS = {
    "fjord": ["fjord"],
    "innsjo": ["innsjø", "vann"],
    "oy": ["øyISjø", "øy"],
    "isbre": ["isbre"],
    "fjell": ["fjell", "topp"],
}


def located_places():
    """Alle koordinatene stedsnavnregisteret har for hvert stedsnummer."""

    def flatten(value):
        if value and isinstance(value[0], (int, float)):
            return [[round(value[0]), round(value[1])]]
        return [point for part in value for point in flatten(part)]

    found = {}
    for layer in ["posisjon", "multipunkt", "omrade"]:
        collection = json.loads((WORK / f"ssr-natur-{layer}.geojson").read_text())
        for feature in collection["features"]:
            number = str(feature["properties"]["stedsnummer"])
            found.setdefault(number, []).extend(flatten(feature["geometry"]["coordinates"]))
    return found


def navn():
    rows = list(csv.DictReader((WORK / "n1000-natur.csv").open()))
    kind_of = {source: kind for kind, sources in KINDS.items() for source in sources}
    places = {}
    for row in rows:
        place = places.setdefault(
            row["stedsnummer"],
            {"kind": kind_of[row["navneobjekttype"]], "alt": [], "size": 0.0},
        )
        place["size"] = max(place["size"], float(row["FontSize"]))
        if row["sprak"] == "norsk" and "name" not in place:
            place["name"] = row["fulltekst"]
        elif row["fulltekst"] not in place["alt"]:
            place["alt"].append(row["fulltekst"])

    located = located_places()

    features = []
    missing = []
    for number, place in sorted(places.items()):
        # Et sted uten norsk navn får det første navnet det har.
        if "name" not in place:
            place["name"] = place["alt"].pop(0)
        place["alt"] = [alt for alt in place["alt"] if alt != place["name"]]
        if number not in located:
            missing.append(f"{number} {place['name']}")
            continue
        for point in located[number]:
            features.append(
                {
                    "type": "Feature",
                    "geometry": {"type": "Point", "coordinates": point},
                    "properties": {
                        "code": number,
                        "kind": place["kind"],
                        "name": place["name"],
                        "alt": "|".join(place["alt"]),
                        "size": place["size"],
                    },
                }
            )
    if missing:
        print(f"uten sted i stedsnavnregisteret: {missing}", file=sys.stderr)
    for kind in KINDS:
        chosen = [f for f in features if f["properties"]["kind"] == kind]
        path = WORK / f"natur-{kind}-navn.geojson"
        path.write_text(json.dumps({"type": "FeatureCollection", "features": chosen}, ensure_ascii=False) + "\n")
        print(f"{path}: {len({f['properties']['code'] for f in chosen})} navn, {len(chosen)} punkter")


def read(path):
    return json.loads((WORK / path).read_text())["features"]


def write(path, features):
    collection = {"type": "FeatureCollection", "features": features}
    (WORK / path).write_text(json.dumps(collection, ensure_ascii=False) + "\n")


def hull(points):
    """Det konvekse omrisset av punktene, mot klokka."""
    points = sorted(set(map(tuple, points)))

    def half(points):
        chain = []
        for point in points:
            while len(chain) >= 2 and cross(chain[-2], chain[-1], point) <= 0:
                chain.pop()
            chain.append(point)
        return chain[:-1]

    return half(points) + half(points[::-1])


def cross(a, b, c):
    return (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])


def clip_ring(ring, window):
    """Delen av ringen som ligger i det konvekse vinduet (Sutherland–Hodgman)."""
    for a, b in zip(window, window[1:] + window[:1]):
        if not ring:
            break
        kept = []
        for start, end in zip(ring[-1:] + ring[:-1], ring):
            inside_start = cross(a, b, start) >= 0
            inside_end = cross(a, b, end) >= 0
            if inside_start != inside_end:
                d_start, d_end = cross(a, b, start), cross(a, b, end)
                t = d_start / (d_start - d_end)
                kept.append([start[0] + t * (end[0] - start[0]), start[1] + t * (end[1] - start[1])])
            if inside_end:
                kept.append(end)
        ring = kept
    return ring


def near(geometry, points, radius):
    """Delen av flaten som ligger nærmere enn `radius` fra omrisset av punktene."""
    circle = [(math.cos(i * math.pi / 8) * radius, math.sin(i * math.pi / 8) * radius) for i in range(16)]
    window = hull([(x + dx, y + dy) for x, y in points for dx, dy in circle])
    polygons = geometry["coordinates"] if geometry["type"] == "MultiPolygon" else [geometry["coordinates"]]
    clipped = []
    for polygon in polygons:
        rings = [clip_ring(ring[:-1], window) for ring in polygon]
        if len(rings[0]) >= 3:
            clipped.append([ring + ring[:1] for ring in rings if len(ring) >= 3])
    return {"type": "MultiPolygon", "coordinates": clipped}


def flater():
    """Gir hver flate navnet med flest punkter i flaten.

    build.sh har lagt kodene til navnepunktene i hver flate i feltet `codes`.
    """
    for kind in ["innsjo", "isbre", "oy", "fjord"]:
        names = {}
        located = {}
        for feature in read(f"natur-{kind}-navn.geojson"):
            names[feature["properties"]["code"]] = feature["properties"]
            located.setdefault(feature["properties"]["code"], []).append(feature["geometry"]["coordinates"])
        parts = read(f"natur-{kind}-treff.geojson")
        if kind == "oy":
            # Fastlandet er ingen øy, selv om øynavn kan havne på det.
            mainland = max(parts, key=lambda part: part["properties"]["km2"])
            parts = [part for part in parts if part is not mainland]
        chosen = []
        for part in parts:
            codes = part["properties"].get("codes") or []
            if not codes:
                continue
            # Flest punkter vinner. Står det likt, vinner navnet kartet setter størst.
            code = max(sorted(set(codes)), key=lambda code: (codes.count(code), names[code]["size"]))
            if kind == "fjord" and part["properties"]["km2"] > OPEN_SEA:
                # De ytterste flatene i fjordkatalogen er åpent hav. Fjorden
                # får bare den delen som ligger ved navnets egne punkter.
                part["geometry"] = near(part["geometry"], located[code], 4000)
                if not part["geometry"]["coordinates"]:
                    continue
            part["properties"] = {
                "kind": "unit",
                "code": code,
                "name": names[code]["name"],
                "alt": names[code]["alt"],
                "theme": kind,
                "water": kind in ("innsjo", "fjord"),
                "size": names[code]["size"],
            }
            chosen.append(part)
        used = {part["properties"]["code"] for part in chosen}
        lost = sorted(names[code]["name"] for code in names if code not in used)
        write(f"natur-{kind}.geojson", chosen)
        print(f"natur-{kind}: {len(used)} navn på {len(chosen)} flater. Uten flate: {lost}")


def fjell():
    """Fjellene som punkter, med høyden fra nærmeste høydepunkt i N1000."""
    heights = [
        (f["geometry"]["coordinates"], f["properties"]["hoyde"]) for f in read("n1000-hoyde.geojson")
    ]
    points = {}
    for feature in read("natur-fjell-navn.geojson"):
        points.setdefault(feature["properties"]["code"], []).append(feature)
    features = []
    for code, places in sorted(points.items()):
        properties = places[0]["properties"]
        # Høydepunktet må ligge innen halvannen kilometer fra et av fjellets punkter.
        best = None
        for place in places:
            x, y = place["geometry"]["coordinates"]
            for (hx, hy), height in heights:
                distance = (hx - x) ** 2 + (hy - y) ** 2
                if distance <= 1500**2 and (best is None or height > best[0]):
                    best = (height, [hx, hy])
        at = best[1] if best else places[0]["geometry"]["coordinates"]
        features.append(
            {
                "type": "Feature",
                "geometry": {"type": "Point", "coordinates": at},
                "properties": {
                    "code": code,
                    "name_nb": properties["name"],
                    "name_en": properties["name"],
                    "alt": properties["alt"],
                    "rank": best[0] if best else 0,
                },
            }
        )
    write("natur-fjell.geojson", features)
    ranked = sorted((f["properties"] for f in features), key=lambda p: -p["rank"])
    print(f"natur-fjell: {len(features)} fjell, {sum(1 for p in ranked if p['rank'])} med høyde")
    print("  høyest:", [(p["name_nb"], p["rank"]) for p in ranked[:25]])


if __name__ == "__main__":
    {"navn": navn, "flater": flater, "fjell": fjell}[sys.argv[1]]()
