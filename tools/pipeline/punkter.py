#!/usr/bin/env python3
"""Lager punktfilene som `kart-tools pack` leser.

    punkter.py hovedsteder   Natural Earth-steder + navn fra Wikidata
    punkter.py byer          byene i N1000 + steder fra Kartverkets stedsnavn
    punkter.py steder        byene og tettstedene i N1000, til brettene per
                             fylke og veimodusen, og mindre steder fra
                             Kartverkets stedsnavn. De best kjente av dem er
                             også på brettene per fylke

Svar fra nettet lagres i .cache/sources, så neste bygg ikke trenger nett.
Kjøres fra roten av repoet, etter at build.sh har skrevet råfilene.
"""

import csv
import json
import math
import sys
import urllib.parse
import urllib.request
from pathlib import Path

from kraft import inside

SOURCES = Path(".cache/sources")
WORK = Path(".cache/work")
# Hvor kjent et mindre sted er, er antall Wikipedia-artikler og andre
# Wikimedia-sider om det, opp til MOST_ARTICLES, og poeng for å være et
# tettsted og for å ha navnet sitt på N1000.
MOST_ARTICLES = 20
KNOWN_TOWN = 5
KNOWN_N1000 = 5
AGENT = {"User-Agent": "stedsans-pipeline/1.0"}
# Slagene brettene per fylke spør om: byene og tettstedene, og de mindre
# stedene som er minst så kjent som WELL_KNOWN. Resten har ikke noe slag.
TOWN = "tettsted"
SMALL = "mindre"
WELL_KNOWN = 8
# To steder nærmere hverandre enn dette, i meter, er det samme stedet, som
# Stjørdal og Stjørdalshalsen.
SAME_SPOT = 1000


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


def write_points(path, points):
    features = [
        {
            "type": "Feature",
            "geometry": {"type": "Point", "coordinates": point.pop("at")},
            "properties": point,
        }
        for point in points
    ]
    collection = {"type": "FeatureCollection", "features": features}
    path.write_text(json.dumps(collection, ensure_ascii=False) + "\n")
    print(f"{path}: {len(features)} punkter")


def hovedsteder():
    rules = json.loads(Path("data/datasets/hovedsteder.json").read_text())
    places = json.loads((WORK / "ne-hovedsteder.geojson").read_text())["features"]

    by_country = {}
    for place in places:
        properties = place["properties"]
        code = properties["ISO_A2"]
        if code == "-99":
            code = rules["codes"].get(properties["ADM0_A3"])
        if code is None:
            continue
        by_country.setdefault(code, []).append(place)

    chosen = {}
    for code, candidates in by_country.items():
        wanted = rules["pick"].get(code)
        if wanted:
            candidates = [c for c in candidates if c["properties"]["NAME"] == wanted]
            if len(candidates) != 1:
                sys.exit(f"fant ikke {wanted} for {code}")
        else:
            candidates = [c for c in candidates if c["properties"]["FEATURECLA"] == "Admin-0 capital"]
            if not candidates:
                continue  # området har ingen hovedstad i kilden
            if len(candidates) != 1:
                names = [c["properties"]["NAME"] for c in candidates]
                sys.exit(f"{code} har {len(candidates)} hovedsteder ({names}). Velg én i hovedsteder.json")
        chosen[code] = candidates[0]

    def labels():
        ids = sorted({p["properties"]["WIKIDATAID"] for p in chosen.values() if p["properties"]["WIKIDATAID"]})
        found = {}
        for start in range(0, len(ids), 50):
            query = urllib.parse.urlencode(
                {
                    "action": "wbgetentities",
                    "ids": "|".join(ids[start : start + 50]),
                    "props": "labels",
                    "languages": "nb|en",
                    "format": "json",
                }
            )
            entities = fetch_json(f"https://www.wikidata.org/w/api.php?{query}")["entities"]
            for entity_id, entity in entities.items():
                found[entity_id] = {
                    language: label["value"] for language, label in entity.get("labels", {}).items()
                }
        return found

    names = cached(SOURCES / "wikidata_hovedsteder.json", labels)

    points = []
    for code, place in sorted(chosen.items()):
        properties = place["properties"]
        label = names.get(properties["WIKIDATAID"], {})
        rename = rules["rename"].get(code, {})
        english = rename.get("en") or label.get("en") or properties["NAME"]
        points.append(
            {
                "at": place["geometry"]["coordinates"],
                "code": code,
                "name_nb": rename.get("nb") or label.get("nb") or english,
                "name_en": english,
                "alt": "|".join(rules["alt"].get(code, [])),
            }
        )
    # `add` legger til hovedsteder kilden mangler, og erstatter dem den har feil.
    added = {extra["code"] for extra in rules["add"]}
    points = [point for point in points if point["code"] not in added]
    for extra in rules["add"]:
        points.append(
            {
                "at": extra["at"],
                "code": extra["code"],
                "name_nb": extra["nb"],
                "name_en": extra["en"],
                "alt": "|".join(rules["alt"].get(extra["code"], [])),
            }
        )
    points.sort(key=lambda point: point["code"])
    write_points(WORK / "hovedsteder.geojson", points)


def byer():
    rows = list(csv.DictReader((WORK / "n1000-byer.csv").open()))
    towns = {}
    for row in rows:
        town = towns.setdefault(row["stedsnummer"], {"alt": [], "size": 0.0})
        town["size"] = max(town["size"], float(row["FontSize"]))
        if row["sprak"] == "norsk":
            town["name"] = row["fulltekst"]
        else:
            town["alt"].append(row["fulltekst"])

    def positions():
        found = {}
        for number in sorted(towns):
            url = f"https://api.kartverket.no/stedsnavn/v1/sted?stedsnummer={number}&utkoordsys=25833"
            hits = fetch_json(url)["navn"]
            if len(hits) != 1:
                sys.exit(f"stedsnummer {number} ga {len(hits)} treff")
            point = hits[0]["representasjonspunkt"]
            found[number] = [point["øst"], point["nord"]]
        return found

    places = cached(SOURCES / "ssr_byer.json", positions)

    points = []
    for number, town in sorted(towns.items()):
        if "name" not in town:
            sys.exit(f"stedsnummer {number} mangler norsk navn")
        points.append(
            {
                "at": places[number],
                "code": number,
                "name_nb": town["name"],
                "name_en": town["name"],
                "alt": "|".join(town["alt"]),
                "size": town["size"],
            }
        )
    write_points(WORK / "norge-byer.geojson", points)


def steder():
    """Byene og tettstedene i N1000, med stedet fra stedsnavnregisteret."""
    rows = list(csv.DictReader((WORK / "n1000-steder.csv").open()))
    places = {}
    for row in rows:
        place = places.setdefault(row["stedsnummer"], {"alt": [], "size": 0.0, "town": False})
        place["size"] = max(place["size"], float(row["FontSize"]))
        place["town"] |= row["navneobjekttype"] == "by"
        if row["sprak"] == "norsk" and "name" not in place:
            place["name"] = row["fulltekst"]
        elif row["fulltekst"] not in place["alt"]:
            place["alt"].append(row["fulltekst"])

    # Første punkt i registeret er stedets representasjonspunkt.
    located, kinds = {}, {}
    for layer in ["posisjon", "multipunkt"]:
        for feature in json.loads((WORK / f"ssr-steder-{layer}.geojson").read_text())["features"]:
            at = feature["geometry"]["coordinates"]
            while isinstance(at[0], list):
                at = at[0]
            number = str(feature["properties"]["stedsnummer"])
            located.setdefault(number, at[:2])
            kinds.setdefault(number, feature["properties"]["navneobjekttype"])

    points = []
    missing = []
    for number, place in sorted(places.items()):
        if "name" not in place:
            place["name"] = place["alt"].pop(0)
        if number not in located:
            missing.append(place["name"])
            continue
        points.append(
            {
                "at": located[number],
                "code": number,
                "name_nb": place["name"],
                "name_en": place["name"],
                "alt": "|".join(alt for alt in place["alt"] if alt != place["name"]),
                # Byer går foran tettsteder når noe skal velges ut.
                "rank": place["size"] + (10 if place["town"] else 0),
            }
        )
    if missing:
        print(f"uten sted i stedsnavnregisteret: {missing}", file=sys.stderr)
    small = smaller_places(located, kinds, set(places))
    on_county_boards(points, small)
    print(f"{len(points)} byer og tettsteder, {len(small)} mindre steder")
    write_points(WORK / "norge-steder.geojson", points + small)


def municipality_finder():
    """Gir en funksjon som finner kommunen et sted ligger i, eller `None`.
    Kommuneflatene går ut i sjøen, så et sted i fjæra er også inni."""
    areas = []
    for unit in json.loads((WORK / "n1000_admin.geojson").read_text())["features"]:
        shape = unit["geometry"]
        polygons = [shape["coordinates"]] if shape["type"] == "Polygon" else shape["coordinates"]
        for polygon in polygons:
            xs, ys = zip(*(at[:2] for at in polygon[0]))
            box = (min(xs), min(ys), max(xs), max(ys))
            areas.append((box, polygon, unit["properties"]))

    def find(at):
        x, y = at
        for (west, south, east, north), polygon, unit in areas:
            if west <= x <= east and south <= y <= north and inside(at, polygon):
                return unit
        return None

    return find


def on_county_boards(towns, small):
    """Velger stedene brettene per fylke spør om, og gir dem slaget og fylket:
    alle byene og tettstedene, og de best kjente av de mindre stedene."""
    find = municipality_finder()
    chosen = []
    for town in towns:
        unit = find(town["at"])
        if unit is None:
            sys.exit(f"{town['name_nb']} ligger ikke i noe fylke")
        chosen.append((town, unit, TOWN))
    # De best kjente først, så det er de som er med når to er samme sted.
    for place in sorted(small, key=lambda place: (-place["known"], place["code"])):
        if place["known"] < WELL_KNOWN:
            break
        unit = find(place["at"])
        if unit is None:
            continue  # stedet ligger i et annet land
        same = [other for other, *_ in chosen if math.dist(place["at"], other["at"]) < SAME_SPOT]
        if same:
            print(f"  samme sted: {place['name_nb']} og {same[0]['name_nb']}")
            continue
        chosen.append((place, unit, SMALL))

    named = {}
    for point, unit, kind in chosen:
        point["theme"] = kind
        point["parent"] = unit["fylkesnummer"]
        same = named.setdefault((point["parent"], point["name_nb"].lower()), [])
        same.append((point, unit["kommunenavn"], kind))
    for same in named.values():
        # Heter to steder i et fylke det samme, må spilleren få vite hvilket
        # det spørres om. Et navn bare én by har, er byens.
        towns_named = sum(kind == TOWN for *_, kind in same)
        renamed = [
            (point, municipality)
            for point, municipality, kind in same
            if len(same) > 1 and not (kind == TOWN and towns_named == 1)
        ]
        if len({municipality for _, municipality in renamed}) < len(renamed):
            sys.exit(f"to steder i samme kommune heter {renamed[0][0]['name_nb']}")
        for point, municipality in renamed:
            name = point["name_nb"]
            point["alt"] = "|".join(filter(None, [name, point["alt"]]))
            point["name_nb"] = point["name_en"] = f"{name} ({municipality})"


def smaller_places(located, kinds, taken):
    """Stedene i stedsnavnregisteret som ikke er i `taken`, og som noe sier at
    folk kjenner: en artikkel på norsk Wikipedia, navnet på N1000, eller at
    registeret regner det som et tettsted. `known` sier hvor kjent det er."""
    candidates = {number: kind for number, kind in kinds.items() if number not in taken}
    with (WORK / "n1000-navn.csv").open() as file:
        on_map = {row["stedsnummer"] for row in csv.DictReader(file)}
    articles = cached(SOURCES / "wikidata_steder.json", lambda: place_articles(candidates))

    # Et sted har ett eller flere navn, og hvert navn en eller flere
    # skrivemåter.
    of_place = {}
    with (WORK / "ssr-stedsnavn.csv").open() as file:
        for row in csv.DictReader(file):
            if row["sted_fk"] in candidates and row["navnestatus"] != "historisk":
                of_place[row["objid"]] = (row["sted_fk"], row["sprak"], row["navnestatus"])
    names = {}
    with (WORK / "ssr-skrivemate.csv").open() as file:
        for row in csv.DictReader(file):
            if row["stedsnavn_fk"] not in of_place or row["skrivematestatus"] == "historisk":
                continue
            number, language, status = of_place[row["stedsnavn_fk"]]
            # Det norske hovednavnet først, i den skrivemåten som er godkjent.
            order = (
                language != "norsk",
                status != "hovednavn",
                row["skrivematestatus"] not in ("vedtatt", "godkjent"),
                row["komplettskrivemate"],
            )
            names.setdefault(number, []).append((order, row["komplettskrivemate"]))

    points = []
    for number, kind in sorted(candidates.items()):
        known = min(articles.get(number, 0), MOST_ARTICLES)
        # Grendene er mange, så de må ha en artikkel.
        if kind != "grend" and number in on_map:
            known += KNOWN_N1000
        if kind in ("by", "tettsted"):
            known += KNOWN_TOWN
        if known == 0 or number not in names:
            continue
        name, *others = dict.fromkeys(name for _, name in sorted(names[number]))
        points.append(
            {
                "at": located[number],
                "code": number,
                "name_nb": name,
                "name_en": name,
                "alt": "|".join(others),
                "known": known,
            }
        )
    return points


def place_articles(numbers):
    """Antall Wikimedia-sider om hvert sted som har en artikkel på norsk
    Wikipedia, på bokmål eller nynorsk. Et sted uten artikkel er ikke med, for
    på svensk og cebuano har en robot skrevet om nesten alle."""
    found = {}
    for language in ("no", "nn"):
        query = f"""SELECT ?number ?links WHERE {{
          ?article schema:isPartOf <https://{language}.wikipedia.org/> ; schema:about ?item .
          ?item wdt:P1850 ?number ; wikibase:sitelinks ?links .
        }}"""
        url = "https://query.wikidata.org/sparql?" + urllib.parse.urlencode(
            {"query": query, "format": "json"}
        )
        request = urllib.request.Request(url, headers=AGENT)
        with urllib.request.urlopen(request, timeout=120) as response:
            rows = json.load(response)["results"]["bindings"]
        for row in rows:
            number = row["number"]["value"]
            if number in numbers:
                found[number] = max(found.get(number, 0), int(row["links"]["value"]))
    return found


if __name__ == "__main__":
    {"hovedsteder": hovedsteder, "byer": byer, "steder": steder}[sys.argv[1]]()
