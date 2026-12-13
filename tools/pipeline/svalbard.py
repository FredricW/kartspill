#!/usr/bin/env python3
"""Navn og steder for Svalbard og Jan Mayen, fra Norsk Polarinstitutt.

    svalbard.py oyer        hvilken landflate som hører til hvilket øynavn
    svalbard.py steder      bosetninger, fjorder, isbreer, fjell, verneområder
                            og landområder på Svalbard som punkter
    svalbard.py jan-mayen   stedene på Jan Mayen som punkter
    svalbard.py fakta       areal og høyde

Kjøres fra roten av repoet, av build.sh, som har lagt kildene i projeksjonen
til hvert kart. Høydene i stedsnavnregisteret hentes fra nettet første gang
og lagres i .cache/sources. Valgene står i data/datasets/POLICY-svalbard.md.
"""

import json
import math
import sys
import urllib.parse
import urllib.request
from pathlib import Path

SOURCES = Path(".cache/sources")
WORK = Path(".cache/work")

# Navnene Polarinstituttet setter på kart i 1:1 mill. og mindre målestokk.
# Stedsnavnene sier hvilken målestokk hvert navn hører til, i tusener.
MAP_SCALE = 1000

# En øy må være minst så stor, i kvadratkilometer, for å bli spurt om.
# Mindre øyer er under to punkter brede når hele Svalbard er på skjermen.
SMALLEST_ISLAND = 4.0

# Så langt, i meter, kan navnet til en øy stå fra øya. Navnet står ved siden
# av de minste øyene, og ikke på dem.
NAME_REACH = 500

# Øygrupper som spørres om samlet, med øyene de består av. Kong Karls Land
# står med samme skrift som Spitsbergen på kartet, og Sjuøyane er bedre kjent
# enn øyene i gruppa.
GROUPS = {
    "Kong Karls Land": ["Kongsøya", "Svenskøya", "Abeløya"],
    "Sjuøyane": [
        "Phippsøya",
        "Martensøya",
        "Parryøya",
        "Nelsonøya",
        "Waldenøya",
        "Tavleøya",
        "Vesle Tavleøya",
        "Rossøya",
    ],
}

# Stasjonene som er med blant bosetningene, valgt for hånd. Kartet i
# 1:1 mill. tegner bebyggelse på Bjørnøya, på Hopen og i Hornsund, og
# Isfjord radio på Kapp Linné er den fjerde.
STATIONS = ["Bjørnøya radio", "Hopen radio", "Isfjord radio", "Polska Stacja Polarna"]

# Navnene på Jan Mayen som ikke står på kartet i 1:500 000, men som er blant
# dem folk kjenner. Haakon VII Topp og Rudolftoppen er ikke med, for de er
# toppene på Beerenberg og Sør-Jan, og prikkene ville ligget oppå hverandre.
JAN_MAYEN_EXTRA = ["Nordlaguna", "Eggøya", "Kvalrossbukta"]
JAN_MAYEN_SCALE = 500

# Slagene på Jan Mayen som ligger i sjøen og ikke er med.
AT_SEA = ["Shoal, shallow, reef", "Bank", "Deep", "Submarine slope"]


def read(path):
    return json.loads((WORK / path).read_text())["features"]


def write(path, features):
    collection = {"type": "FeatureCollection", "features": features}
    (WORK / path).write_text(json.dumps(collection, ensure_ascii=False) + "\n")


def middle(geometry):
    """Stedet til et navn: punktet, eller midten av den lengste linjen."""
    if geometry["type"] == "Point":
        return geometry["coordinates"][:2]
    lines = geometry["coordinates"] if geometry["type"] == "MultiLineString" else [geometry["coordinates"]]

    def length(line):
        return sum(math.dist(a[:2], b[:2]) for a, b in zip(line, line[1:]))

    line = max(lines, key=length)
    left = length(line) / 2
    for a, b in zip(line, line[1:]):
        step = math.dist(a[:2], b[:2])
        if step >= left and step > 0:
            t = left / step
            return [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])]
        left -= step
    return line[0][:2]


def names(prefix, fields):
    """Stedsnavnene i et register, med stedet i kartets projeksjon.

    `fields` er navnene på feltene for nummer, navn, målestokk og terrengform,
    som er ulike for Svalbard og Jan Mayen. Målestokken gis i tusener.
    """
    number, name, scale, form, per_thousand = fields
    found = []
    for layer in ("punkt", "linje"):
        for feature in read(f"{prefix}-navn-{layer}.geojson"):
            properties = feature["properties"]
            # Noen få navn står uten nummer i registeret. De er ikke med.
            if not properties[name] or properties[number] is None or not feature["geometry"]:
                continue
            found.append(
                {
                    "code": str(properties[number]),
                    "name": properties[name].strip(),
                    "scale": int(properties[scale] or 0) // per_thousand,
                    "form": (properties[form] or "").strip(),
                    "label": properties.get("ETIKETT") or 0,
                    "at": middle(feature["geometry"]),
                }
            )
    return found


def svalbard_names():
    return names("svalbard", ("NP_ID", "SNAVN", "MSTOKK", "TERRENGFORM", 1))


def inside(point, polygon):
    """Om punktet ligger i flaten, som er en ytre ring og hullene i den."""

    def in_ring(ring):
        x, y = point
        hit = False
        for (x1, y1), (x2, y2) in zip(ring, ring[1:]):
            if (y1 > y) != (y2 > y) and x < x1 + (y - y1) * (x2 - x1) / (y2 - y1):
                hit = not hit
        return hit

    return in_ring(polygon[0]) and not any(in_ring(hole) for hole in polygon[1:])


def distance(point, ring):
    """Avstanden fra punktet til nærmeste sted på ringen."""
    x, y = point
    best = math.inf
    for (x1, y1), (x2, y2) in zip(ring, ring[1:]):
        dx, dy = x2 - x1, y2 - y1
        length = dx * dx + dy * dy
        t = 0 if length == 0 else max(0, min(1, ((x - x1) * dx + (y - y1) * dy) / length))
        best = min(best, math.hypot(x - x1 - t * dx, y - y1 - t * dy))
    return best


def area(polygon):
    def ring_area(ring):
        return abs(sum(a[0] * b[1] - b[0] * a[1] for a, b in zip(ring, ring[1:]))) / 2

    return ring_area(polygon[0]) - sum(ring_area(hole) for hole in polygon[1:])


def oyer():
    """Gir hver landflate navnet til øya, eller til øygruppa den hører til."""
    parts = read("svalbard-land-deler.geojson")
    polygons = [part["geometry"]["coordinates"] for part in parts]

    def part_of(place):
        """Flaten navnet står på, eller den nærmeste når navnet står like ved."""
        for index, polygon in enumerate(polygons):
            if inside(place["at"], polygon):
                return index
        reach, index = min((distance(place["at"], polygon[0]), index) for index, polygon in enumerate(polygons))
        return index if reach <= NAME_REACH else None

    islands = [place for place in svalbard_names() if place["form"] in ("Island", "Islet, skerry, rock")]
    by_name = {}
    for place in islands:
        by_name.setdefault(place["name"], place)

    # Først øygruppene: flatene til øyene i gruppa får gruppas navn.
    owner = {}
    for group, members in GROUPS.items():
        for member in members:
            index = part_of(by_name[member])
            if index is None:
                sys.exit(f"{member} i {group} står ikke på noen landflate")
            owner[index] = by_name[group]
    # Så øyene med eget navn på kartet. Navn i flertall er grupper av holmer
    # og hører ikke til én flate.
    grouped = {name for group, members in GROUPS.items() for name in [group, *members]}
    candidates = {}
    for place in islands:
        plural = place["name"].endswith(("øyane", "holmane"))
        if place["form"] != "Island" or place["scale"] < MAP_SCALE or plural or place["name"] in grouped:
            continue
        index = part_of(place)
        if index is not None and index not in owner:
            candidates.setdefault(index, []).append(place)
    for index, places in candidates.items():
        # Står flere navn på samme flate, vinner det kartet setter størst.
        owner[index] = min(places, key=lambda place: (-place["scale"], place["label"], place["name"]))

    total = {}
    for index, place in owner.items():
        total[place["code"]] = total.get(place["code"], 0.0) + area(polygons[index]) / 1e6
    asked = {}
    for index, part in enumerate(parts):
        place = owner.get(index)
        if place and total[place["code"]] >= SMALLEST_ISLAND:
            asked[place["code"]] = place["name"]
            part["properties"] = {"kind": "unit", "code": place["code"], "name": place["name"]}
        else:
            part["properties"] = {"kind": "context", "code": "SJ", "name": "Svalbard"}
    write("svalbard-oyer.geojson", parts)

    ranked = sorted(asked, key=lambda code: -total[code])
    print(f"svalbard-oyer: {len(asked)} øyer på {len(parts)} landflater")
    print("  ", ", ".join(f"{asked[code]} {total[code]:.0f}" for code in ranked))
    small = sorted(place["name"] for place in owner.values() if place["code"] not in asked)
    print(f"  for små til å spørres om: {', '.join(small)}")


def kind_of(place):
    """Nivået og slaget til et stedsnavn på Svalbard, eller `None`."""
    name, form = place["name"], place["form"]
    on_map = place["scale"] >= MAP_SCALE
    if form in ("Settlement", "Build cluster", "Historic Settlement") and on_map:
        return "bosetning", "bosetning"
    if form == "Station" and name in STATIONS:
        return "bosetning", "stasjon"
    if form == "Fiord" and on_map:
        return "fjord", "fjord"
    if form == "Strait, sound" and on_map:
        return "fjord", "sund"
    # To fjorder står som bukter i registeret.
    if form == "Bay" and on_map and name.endswith("fjorden"):
        return "fjord", "fjord"
    if form in ("Glacier", "Ice dome") and on_map:
        # Fonner og jøkler er iskapper og brefelt. Resten er brearmer.
        cap = name.lower().endswith(("fonna", "fonn", "jøkulen"))
        return "isbre", "kappe" if cap else "bre"
    if form == "Mountain" and on_map:
        return "fjell", "fjell"
    # Verneområdene står bare på kart i større målestokk, så de er med uansett.
    if form == "Protected area" and name.endswith("nasjonalpark"):
        return "vern", "nasjonalpark"
    if form == "Protected area" and name.endswith("naturreservat"):
        return "vern", "naturreservat"
    if form == "Area, district, region" and on_map and not name.endswith("området"):
        return "land", "land"
    return None


def point(place, theme, rank=None):
    properties = {
        "code": place["code"],
        "name_nb": place["name"],
        "name_en": place["name"],
        "alt": "",
        "theme": theme,
    }
    if rank is not None:
        properties["rank"] = rank
    at = [round(place["at"][0]), round(place["at"][1])]
    return {"type": "Feature", "geometry": {"type": "Point", "coordinates": at}, "properties": properties}


def highest(place, heights):
    """Det høyeste høydepunktet innen halvannen kilometer fra et fjell."""
    best = None
    x, y = place["at"]
    for (hx, hy), height in heights:
        if (hx - x) ** 2 + (hy - y) ** 2 <= 1500**2 and (best is None or height > best[0]):
            best = (height, [hx, hy])
    return best


def register_heights(mountains):
    """Høyden stedsnavnregisteret oppgir for hvert fjell, som `{nummer: meter}`.

    Filene med stedsnavn har ikke høyden, så den hentes fra registeret på
    nett, ett oppslag per fjell. Svarene lagres, så neste bygg ikke trenger
    nett. Flere steder kan hete det samme, og da gjelder det som ligger
    nærmest.
    """
    path = SOURCES / "npolar" / "stedsnavn_fjell.json"
    if path.exists():
        found = json.loads(path.read_text())
    else:
        found = {}
        for place in mountains:
            query = urllib.parse.urlencode({"q": place["name"], "area": "Svalbard", "take": 50})
            with urllib.request.urlopen(f"https://api.npolar.no/placename/?{query}", timeout=60) as response:
                items = json.load(response)["items"]
            found[place["code"]] = [
                item["geometry"]["coordinates"]
                for item in items
                if item["title"] == place["name"] and item.get("geometry")
            ]
        path.write_text(json.dumps(found, ensure_ascii=False, indent=1, sort_keys=True) + "\n")

    heights = {}
    for place in mountains:
        lon, lat = place["lonlat"]
        # Grovt mål på avstanden i kilometer. Det skal bare skille steder
        # med samme navn.
        def away(at):
            return math.hypot((at[0] - lon) * 111 * math.cos(math.radians(lat)), (at[1] - lat) * 111)

        near = [at for at in found.get(place["code"], []) if away(at) <= 10]
        if near:
            at = min(near, key=away)
            if len(at) > 2 and at[2]:
                heights[place["code"]] = round(at[2])
    return heights


def steder():
    heights = [
        (feature["geometry"]["coordinates"][:2], feature["properties"]["HOEYDE"])
        for feature in read("svalbard-hoyde.geojson")
    ]
    levels = {}
    seen = set()
    chosen = []
    for place in sorted(svalbard_names(), key=lambda place: (int(place["code"]), place["name"])):
        kind = kind_of(place)
        # Et navn kan stå både som punkt og som linje. Det første gjelder.
        if kind is None or (kind[0], place["code"]) in seen:
            continue
        seen.add((kind[0], place["code"]))
        chosen.append((place, kind))
    # Høyden registeret oppgir for fjellet går foran høydepunktet i kartet.
    # Kartet har for eksempel 1613 meter ved Perriertoppen, som er 1712.
    lonlat = {
        str(feature["properties"]["NP_ID"]): middle(feature["geometry"])
        for layer in ("punkt", "linje")
        for feature in read(f"svalbard-navn-lengdebredde-{layer}.geojson")
    }
    mountains = [place for place, kind in chosen if kind[0] == "fjell"]
    for place in mountains:
        place["lonlat"] = lonlat[place["code"]]
    registered = register_heights(mountains)
    for place, (level, theme) in chosen:
        rank = None
        if level == "fjell":
            # Fjellet flyttes til høydepunktet, så prikken står på toppen.
            top = highest(place, heights)
            rank = registered.get(place["code"]) or (round(top[0]) if top else 0)
            place["at"] = top[1] if top else place["at"]
        levels.setdefault(level, []).append(point(place, theme, rank))

    for level, features in sorted(levels.items()):
        write(f"svalbard-{level}.geojson", features)
        themes = {}
        for feature in features:
            themes[feature["properties"]["theme"]] = themes.get(feature["properties"]["theme"], 0) + 1
        print(f"svalbard-{level}: {len(features)} steder, {themes}")
        listed = sorted(feature["properties"]["name_nb"] for feature in features)
        twice = sorted({name for name in listed if listed.count(name) > 1})
        if twice:
            sys.exit(f"to steder på nivået {level} heter det samme: {twice}")
    ranked = sorted((f["properties"] for f in levels["fjell"]), key=lambda p: -p["rank"])
    print(f"  fjell med høyde: {sum(1 for p in ranked if p['rank'])}")
    print("  høyest:", [(p["name_nb"], p["rank"]) for p in ranked[:25]])


def jan_mayen():
    """Navnene på land på Jan Mayen som står på kart i 1:500 000 og mindre."""
    features = []
    seen = set()
    places = names("jan-mayen", ("ID", "NAVN", "REFMSTK", "TERRENGFOR", 1000))
    for place in sorted(places, key=lambda place: int(place["code"])):
        on_map = place["scale"] >= JAN_MAYEN_SCALE and place["form"] not in AT_SEA
        whole = place["form"] == "Territory"
        if whole or place["code"] in seen or not (on_map or place["name"] in JAN_MAYEN_EXTRA):
            continue
        seen.add(place["code"])
        # Kodene får et merke foran, for registeret til Jan Mayen har sine
        # egne numre, og de er de samme som noen av numrene på Svalbard.
        place["code"] = "jm" + place["code"]
        features.append(point(place, "jan-mayen"))
    write("jan-mayen-steder.geojson", features)
    print(f"jan-mayen-steder: {len(features)} steder")
    print("  ", ", ".join(sorted(feature["properties"]["name_nb"] for feature in features)))
    missing = [name for name in JAN_MAYEN_EXTRA if name not in {f["properties"]["name_nb"] for f in features}]
    if missing:
        sys.exit(f"finner ikke {missing} blant stedsnavnene på Jan Mayen")


def fakta():
    """Arealet til øyene og høyden til fjellene.

    Kartene er flatetro, så arealet kan måles rett i dem. Det står i de
    ferdige kartene, målt før flatene ble forenklet.
    """
    islands = {}
    for name in ("svalbard", "jan-mayen"):
        topology = json.loads((WORK / f"{name}.topojson").read_text())
        for geometry in topology["objects"]["map"]["geometries"]:
            properties = geometry["properties"]
            if properties["kind"] == "unit":
                km2 = properties["km2"]
                islands[properties["code"]] = {"area": round(km2, 1) if km2 < 100 else round(km2)}
    mountains = {
        feature["properties"]["code"]: {"height": feature["properties"]["rank"]}
        for feature in read("svalbard-fjell.geojson")
        if feature["properties"]["rank"]
    }
    facts = {"oy": islands, "fjell": mountains}
    path = WORK / "svalbard-fakta.json"
    path.write_text(json.dumps(facts, ensure_ascii=False, indent=1, sort_keys=True) + "\n")
    print(f"{path}: {len(islands)} øyer med areal, {len(mountains)} fjell med høyde")


if __name__ == "__main__":
    {"oyer": oyer, "steder": steder, "jan-mayen": jan_mayen, "fakta": fakta}[sys.argv[1]]()
