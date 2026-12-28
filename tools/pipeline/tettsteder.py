"""Folketallet i byene og stedene, fra tettstedene til SSB.

`fakta.py` bruker `populations`. SSBs tettsteder er flater med navn, og stedene
våre er punkter. Et sted får folketallet når det er stedet tettstedet er oppkalt
etter, eller det eneste stedet i det. Bare den delen av tettstedet som ligger i
kommunen til stedet telles med, så Stavanger og Sandnes får hvert sitt tall.
Valgene står i `data/datasets/POLICY-steder.md`.
"""

import json
import math
from difflib import SequenceMatcher
from pathlib import Path

from kraft import inside
from punkter import municipality_finder

WORK = Path(".cache/work")
# Så langt utenfor flaten kan et sted med navnet til tettstedet ligge, i meter,
# når det er skrevet likt og når det bare ligner.
NAMED_REACH = 1500
ALIKE_REACH = 500
# Så langt utenfor kan et sted uten navnet ligge. Punktet står gjerne i kanten.
REACH = 50
# Så like må to skrivemåter av et navn være, som Verdal og Verdalsøra.
ALIKE = 0.75


def distance(at, polygons):
    """Avstanden fra stedet til flaten i meter, eller `inf` når den er langt
    over `NAMED_REACH`."""
    x, y = at
    best = math.inf
    for box, polygon in polygons:
        west, south, east, north = box
        if max(west - x, x - east, south - y, y - north) > NAMED_REACH:
            continue
        if inside(at, polygon):
            return 0
        for ring in polygon:
            for (ax, ay), (bx, by) in zip(ring, ring[1:]):
                dx, dy = bx - ax, by - ay
                t = ((x - ax) * dx + (y - ay) * dy) / ((dx * dx + dy * dy) or 1)
                t = max(0, min(1, t))
                best = min(best, math.hypot(x - ax - t * dx, y - ay - t * dy))
    return best


def settlements():
    found = []
    for feature in json.loads((WORK / "ssb-tettsteder.geojson").read_text())["features"]:
        shape = feature["geometry"]
        parts = [shape["coordinates"]] if shape["type"] == "Polygon" else shape["coordinates"]
        polygons = []
        for part in parts:
            xs, ys = zip(*part[0])
            polygons.append(((min(xs), min(ys), max(xs), max(ys)), part))
        # «Vang (Valdres)» heter Vang, og «Fredrikstad/Sarpsborg» har to navn.
        name = feature["properties"]["tettstednavn"].split(" (")[0].lower()
        found.append(
            {
                "code": feature["properties"]["tettstednummer"],
                "names": name.split("/"),
                "polygons": polygons,
            }
        )
    return found


def alike(name, place):
    """Hvor likt stedet heter navnet: 1 når det er det samme, og ellers 0 når
    det er under `ALIKE`."""
    own = [place["name_nb"].split(" (")[0], *place["alt"].split("|")]
    best = max(SequenceMatcher(None, name, other.lower()).ratio() for other in own)
    return best if best >= ALIKE else 0


def owners(settlement, near):
    """Stedene tettstedet er folketallet til, og om det er oppkalt etter dem.
    `near` er stedene i og ved det, med avstanden."""
    # Byene og tettstedene i N1000 går foran de mindre stedene på brettene, og
    # de foran resten.
    order = {"tettsted": 0, "mindre": 1}

    def level(place):
        return order.get(place.get("theme"), 2)

    on_boards = [place for place, _ in near if level(place) < 2]
    named = []
    for name in settlement["names"]:
        ranked = [(alike(name, place), -level(place), -away, place) for place, away in near]
        ranked = [
            (score, theme, away, place)
            for score, theme, away, place in ranked
            if score == 1 or (score and -away <= ALIKE_REACH)
        ]
        if ranked:
            place = max(ranked, key=lambda entry: entry[:3])[3]
            if place not in named:
                named.append(place)
    if any(level(place) < 2 for place in named):
        return named, True
    inner = [place for place, away in near if away <= REACH and place in on_boards]
    towns = [place for place in inner if level(place) == 0]
    # Er tettstedet oppkalt etter et sted som ikke er på brettene, er det
    # bare det samme som en by på N1000, som Lom og Fossbergom.
    if named or towns:
        inner = towns
    return inner if len(inner) == 1 else [], False


def populations(per_municipality):
    """Folketallet til hvert sted som har et. `per_municipality` er bosatte per
    kommune og tettsted, som `{(kommune, tettsted): antall}`."""
    municipality = municipality_finder()
    places = [
        {**feature["properties"], "at": feature["geometry"]["coordinates"]}
        for feature in json.loads((WORK / "norge-steder.geojson").read_text())["features"]
    ]
    people = {}
    for settlement in settlements():
        near = [(place, distance(place["at"], settlement["polygons"])) for place in places]
        near = [(place, away) for place, away in near if away <= NAMED_REACH]
        found, named = owners(settlement, near)
        units = [municipality(place["at"]) for place in found]
        codes = [unit and unit["kommunenummer"] for unit in units]
        for place, code in zip(found, codes):
            count = per_municipality.get((code, settlement["code"]))
            # To steder som deler et tettsted i samme kommune, kan ikke skilles.
            if count and codes.count(code) == 1:
                # Siljan ligger i Snurråsen, men tettstedet Siljan er ved siden av.
                people[place["code"]] = max((named, count), people.get(place["code"], (False, 0)))
    return {code: count for code, (_, count) in people.items()}
