#!/usr/bin/env python3
"""Gjør havflatene i Natural Earth om til enhetene på verdenskartet.

Kilden deler alt hav i 306 flater uten overlapp: verdenshavene, randhavene
og bukter og sund ned til enkeltfjorder. `data/datasets/hav.json` sier hvilke
av dem som er enheter, og hvilket verdenshav hver hører til. Alle andre
flater legges til enheten de har lengst grense mot, så Adriaterhavet blir en
del av Middelhavet og Bottenvika en del av Østersjøen.

Navnene på bokmål og engelsk kommer fra Wikidata, som kilden peker til.
Svaret lagres i .cache/sources, så neste bygg ikke trenger nett. Kjøres fra
roten av repoet, etter at build.sh har skrevet `hav-kilde.topojson`.
"""

import csv
import json
import math
import sys
import urllib.parse
import urllib.request
from collections import defaultdict
from pathlib import Path

SOURCES = Path(".cache/sources")
WORK = Path(".cache/work")
AGENT = {"User-Agent": "stedsans-pipeline/1.0"}
# Kilometer per grad langs en storsirkel.
KM_PER_DEGREE = 111.195


def fetch_json(url):
    request = urllib.request.Request(url, headers=AGENT)
    with urllib.request.urlopen(request, timeout=30) as response:
        return json.load(response)


def cached(path, build):
    """Leser `path`, eller bygger innholdet og lagrer det."""
    if path.exists():
        return json.loads(path.read_text())
    value = build()
    path.write_text(json.dumps(value, ensure_ascii=False, indent=1, sort_keys=True) + "\n")
    return value


def wikidata(ids):
    """Navn og andre skrivemåter på bokmål og engelsk for hver ID."""
    found = {}
    for start in range(0, len(ids), 50):
        query = urllib.parse.urlencode(
            {
                "action": "wbgetentities",
                "ids": "|".join(ids[start : start + 50]),
                "props": "labels|aliases",
                "languages": "nb|en",
                "format": "json",
            }
        )
        entities = fetch_json(f"https://www.wikidata.org/w/api.php?{query}")["entities"]
        for entity_id, entity in entities.items():
            found[entity_id] = {
                "labels": {language: label["value"] for language, label in entity.get("labels", {}).items()},
                "aliases": {
                    language: [alias["value"] for alias in aliases]
                    for language, aliases in entity.get("aliases", {}).items()
                },
            }
    return found


def length(arc):
    """Lengden av en bue i lengde- og breddegrader, i kilometer."""
    total = 0.0
    for (lon_a, lat_a), (lon_b, lat_b) in zip(arc, arc[1:]):
        shrink = math.cos(math.radians((lat_a + lat_b) / 2))
        total += math.hypot((lon_b - lon_a) * shrink, lat_b - lat_a) * KM_PER_DEGREE
    return total


def borders(topology, geometries):
    """Lengden av grensen mellom hvert par av flater som deler en."""
    users = defaultdict(set)
    for index, geometry in enumerate(geometries):
        polygons = geometry["arcs"] if geometry["type"] == "MultiPolygon" else [geometry["arcs"]]
        for polygon in polygons:
            for ring in polygon:
                for arc in ring:
                    users[arc if arc >= 0 else ~arc].add(index)
    shared = defaultdict(lambda: defaultdict(float))
    for arc, pair in users.items():
        if len(pair) == 2:
            a, b = pair
            shared[a][b] += length(topology["arcs"][arc])
            shared[b][a] += length(topology["arcs"][arc])
    return shared


def main():
    rules = json.loads(Path("data/datasets/hav.json").read_text())
    topology = json.loads((WORK / "hav-kilde.topojson").read_text())
    (layer,) = topology["objects"].values()
    geometries = [
        geometry
        for geometry in layer["geometries"]
        if geometry["properties"]["featurecla"] not in rules["drop_classes"]
        and geometry["properties"]["name"] not in rules["drop"]
    ]
    properties = [geometry["properties"] for geometry in geometries]
    by_name = defaultdict(list)
    for index, source in enumerate(properties):
        by_name[source["name"]].append(index)

    def one(name):
        if len(by_name[name]) != 1:
            sys.exit(f"hav.json nevner {name!r}, og kilden har {len(by_name[name])} slike flater")
        return by_name[name][0]

    # Enheten hver flate hører til, og verdenshavet til hver enhet. Delene
    # av et verdenshav er én enhet: Nord- og Sør-Atlanteren er Atlanterhavet.
    unit_of = {}
    ocean_of = {}
    for ocean in rules["oceans"]:
        first = one(ocean["parts"][0])
        if properties[first]["wikidataid"] != ocean["code"]:
            sys.exit(f"{ocean['parts'][0]} har ikke koden {ocean['code']} i kilden")
        for name in ocean["parts"]:
            unit_of[one(name)] = first
        for name in ocean["seas"]:
            unit_of[one(name)] = one(name)
        for name in ocean["parts"][:1] + ocean["seas"]:
            ocean_of[one(name)] = ocean["code"]
    for name, target in rules["into"].items():
        unit_of[one(name)] = unit_of[one(target)]

    # Resten går til enheten de har lengst grense mot. En flate som bare
    # grenser til andre småflater, venter til en av dem har fått en enhet.
    shared = borders(topology, geometries)
    while True:
        chosen = {}
        for index in range(len(geometries)):
            if index in unit_of:
                continue
            reach = defaultdict(float)
            for neighbour, km in shared[index].items():
                if neighbour in unit_of:
                    reach[unit_of[neighbour]] += km
            if reach:
                chosen[index] = max(reach, key=lambda unit: (reach[unit], -unit))
        if not chosen:
            break
        unit_of.update(chosen)

    # En flate uten vei til noen enhet. Kilden har ingen slike i dag.
    for index, source in enumerate(properties):
        if index not in unit_of:
            sys.exit(f"{source['name']!r} grenser ikke til noen enhet. Legg den i drop eller into i hav.json")

    codes = {unit: properties[unit]["wikidataid"] for unit in set(unit_of.values())}
    ids = sorted(set(codes.values()))
    names = cached(SOURCES / "wikidata_hav.json", lambda: wikidata(ids))
    missing = [code for code in ids if "nb" not in names.get(code, {}).get("labels", {})]
    if missing:
        sys.exit(f"Wikidata mangler navn på bokmål for {missing}. Slett wikidata_hav.json for å hente på nytt")

    def label(code, language):
        return names[code]["labels"].get(language) or names[code]["labels"]["nb"]

    # Andre skrivemåter godtas som svar, så sant de ikke er navnet på en
    # annen enhet.
    taken = defaultdict(set)
    for code in ids:
        taken[label(code, "nb").casefold()].add(code)
        taken[label(code, "en").casefold()].add(code)

    def alt(code):
        aliases = names[code].get("aliases", {}).get("nb", [])
        own = {label(code, "nb").casefold(), label(code, "en").casefold()}
        kept = []
        for alias in aliases:
            folded = alias.casefold()
            if folded in own or taken[folded] - {code} or alias in kept or "|" in alias:
                continue
            kept.append(alias)
        return "|".join(kept)

    members = defaultdict(list)
    for index, unit in unit_of.items():
        members[unit].append(index)

    with (WORK / "hav-tabell.csv").open("w", newline="") as file:
        writer = csv.writer(file)
        writer.writerow(["ne_id", "code", "name", "name_en", "alt", "parent", "parent_name", "parent_name_en"])
        for index, unit in sorted(unit_of.items()):
            code, ocean = codes[unit], ocean_of[unit]
            writer.writerow(
                [
                    properties[index]["ne_id"],
                    code,
                    label(code, "nb"),
                    label(code, "en"),
                    alt(code),
                    ocean,
                    label(ocean, "nb"),
                    label(ocean, "en"),
                ]
            )

    # Arealet på kula, før projeksjon, med flatene som er lagt til.
    facts = {
        "hav": {
            codes[unit]: {"area": round(sum(properties[index]["km2"] for index in parts))}
            for unit, parts in members.items()
        }
    }
    path = WORK / "verden-natur-fakta.json"
    path.write_text(json.dumps(facts, ensure_ascii=False, indent=1, sort_keys=True) + "\n")

    for ocean in rules["oceans"]:
        print(label(ocean["code"], "nb"))
        for unit in sorted((unit for unit in members if ocean_of[unit] == ocean["code"]), key=lambda unit: -facts["hav"][codes[unit]]["area"]):
            added = sorted(
                (properties[index] for index in members[unit] if index != unit),
                key=lambda source: -source["km2"],
            )
            extra = ", ".join(source["name"] or "uten navn" for source in added)
            area = facts["hav"][codes[unit]]["area"]
            print(f"  {label(codes[unit], 'nb')} ({area} km²)" + (f": {extra}" if extra else ""))
    print(f"{WORK / 'hav-tabell.csv'}: {len(members)} enheter av {len(geometries)} flater")


if __name__ == "__main__":
    main()
