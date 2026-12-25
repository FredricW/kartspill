#!/usr/bin/env python3
"""Lager kraftverkene og kraftnettet som `kart-tools` leser, av NVEs data.

Kraftverkene er punkter i Norge-pakken: alle vannkraftverkene og
vindkraftverkene i drift. De store er med på brettene over hele landet, og
alle på brettet til fylket sitt. Kraftnettet er transmisjonsnettet, som tegnes som et
terrenglag.

Valgene står i `data/datasets/POLICY-kraft.md` og reglene i
`data/datasets/kraft.json`. Kjøres fra roten av repoet av `build.sh kraft`.
"""

import json
import math
import sys
from datetime import datetime
from pathlib import Path
from zoneinfo import ZoneInfo

SOURCES = Path(".cache/sources/nve")
WORK = Path(".cache/work")
OSLO = ZoneInfo("Europe/Oslo")
# Kartet er i UTM-sone 33.
MAP_WKID = 25833
# To kraftverk på et brett over hele landet ligger minst så langt fra hverandre, i meter.
# Ligger de tettere, må reglene slå dem sammen eller holde ett til fylkesbrettet.
APART = 1500
# Radene til ett kraftverk ligger høyst så langt fra hverandre, i meter.
SAME_PLANT = 1000
# Kraftverk av samme slag som ligger nærmere hverandre enn dette, i meter, blir
# ett. De kan ikke skilles på kartet, selv når det er zoomet helt inn.
SAME_SPOT = 200
# En del av et sammenslått kraftverk er nesten alt når den har så stor andel av
# effekten.
MOST = 0.9
# Så langt utenfor landflatene kan et kraftverk ligge og likevel høre til
# kommunen der, i meter.
SHORE = 1000
# Transmisjonsnettet i feltet `nvenettnivaa`.
TRANSMISSION = 1
# Pumpene i feltet `vannkraftverktype`.
PUMP = "P"


def load(name):
    """Forekomstene i en fil fra kartjenesten til NVE."""
    data = json.loads((SOURCES / f"{name}.json").read_text(encoding="utf-8"))
    if "error" in data:
        sys.exit(f"{name}: NVE svarte med en feil: {data['error']}")
    if data.get("exceededTransferLimit"):
        sys.exit(f"{name}: NVE ga ikke alle radene, så hentingen må deles opp")
    if data["spatialReference"].get("latestWkid", data["spatialReference"]["wkid"]) != MAP_WKID:
        sys.exit(f"{name} er ikke i UTM-sone 33")
    return data["features"]


def plants(rows, number, read, kind):
    """Kraftverkene i drift. Et kraftverk har noen ganger flere rader, én per
    bygning, med samme nummer."""
    found = {}
    for row in sorted(rows, key=lambda row: row["attributes"]["objectid"]):
        facts = row["attributes"]
        # En pumpe løfter vann til et magasin og lager ikke strøm.
        if facts["status"] != "D" or facts.get("vannkraftverktype") == PUMP:
            continue
        plant = read(facts)
        # Et punkt uten navn og nummer kan ikke spørres om.
        if not plant["name"]:
            continue
        # Noen få små mangler effekten. De får 0.
        plant["mw"] = max(plant["mw"] or 0, 0)
        at = [row["geometry"]["x"], row["geometry"]["y"]]
        code = f"{kind}-{facts[number]}"
        if code in found:
            if found[code]["mw"] != plant["mw"] or math.dist(found[code]["at"], at) > SAME_PLANT:
                sys.exit(f"{plant['name']} har rader som ikke stemmer med hverandre")
            continue
        found[code] = {**plant, "code": code, "at": at, "kind": kind, "alt": []}
        # NVE oppgir ikke noe fylke for dem som ligger i Sverige.
        found[code]["inland"] = bool(facts.get("fylke") or facts.get("fylkenavn"))
    return list(found.values())


def hydro(facts):
    head = facts["bruttofallhoyde_m"]
    return {
        "name": (facts["vannkraftverknavn"] or "").strip(),
        "mw": facts["maksytelse_mw"],
        "head": math.floor(head + 0.5) if head else None,
        "since": facts["idriftsattaar"],
        "turbines": None,
    }


def wind(facts):
    first = facts["forsteidriftdato"]
    return {
        "name": (facts["anleggnavn"] or "").strip(),
        "mw": facts["effekt_mw_idrift"],
        "head": None,
        "since": datetime.fromtimestamp(first / 1000, OSLO).year if first else None,
        "turbines": facts["antallturbiner"] or None,
    }


def joined(parts, name):
    """Flere kraftverk på samme sted som ett. Det største gir koden og stedet."""
    parts = sorted(parts, key=lambda plant: -plant["mw"])
    turbines = [part["turbines"] for part in parts]
    total = sum(part["mw"] for part in parts)
    # Delene har hver sin fallhøyde. Den største sier bare noe om helheten
    # når den er nesten alt.
    whole = parts[0]["mw"] >= MOST * total
    return {
        **parts[0],
        "name": name,
        "mw": total,
        "head": parts[0]["head"] if whole else None,
        "since": min((part["since"] for part in parts if part["since"]), default=None),
        "turbines": sum(turbines) if all(turbines) else None,
        "alt": [part["name"] for part in parts if part["name"] != name],
    }


def shared_name(names):
    """Navnet på kraftverk på samme sted: ordene navnene begynner med, som i
    «Suldal I» og «Suldal II», eller alle navnene."""
    words = []
    for column in zip(*(name.split() for name in names)):
        if len(set(column)) > 1:
            break
        words.append(column[0])
    if words and words[0] not in ("Nedre", "Øvre", "Østre", "Vestre") or len(words) > 1:
        return " ".join(words)
    return "/".join(dict.fromkeys(names))


def ruled(found, rules):
    """Kraftverkene etter at reglene har slått sammen og gitt nye navn, og
    dem på samme sted er blitt ett."""

    def take(name):
        """Tar ut det største kraftverket med navnet. To små kan hete det
        samme som et stort."""
        named = [plant for plant in found if plant["name"] == name]
        if not named:
            sys.exit(f"kraft.json nevner {name}, som ikke er et kraftverk i drift")
        plant = max(named, key=lambda plant: plant["mw"])
        found.remove(plant)
        return plant

    for name, parts in rules["merge"].items():
        parts = [take(part) for part in parts]
        if any(math.dist(part["at"], parts[0]["at"]) > APART for part in parts):
            sys.exit(f"delene av {name} ligger for langt fra hverandre til å slås sammen")
        found.append(joined(parts, name))

    # Kraftverk av samme slag som ligger så tett at de ikke kan skilles.
    groups = []
    for plant in found:
        near = [
            group
            for group in groups
            if any(
                plant["kind"] == other["kind"] and math.dist(plant["at"], other["at"]) < SAME_SPOT
                for other in group
            )
        ]
        groups = [group for group in groups if group not in near]
        groups.append([plant, *(other for group in near for other in group)])
    found = []
    for group in groups:
        if len(group) > 1:
            group.sort(key=lambda plant: (-plant["mw"], plant["name"]))
            name = shared_name([plant["name"] for plant in group])
            print(f"  samme sted: {name} ({', '.join(plant['name'] for plant in group)})")
            found.append(joined(group, name))
        else:
            found.append(group[0])
    for name, new in rules["rename"].items():
        plant = take(name)
        found.append({**plant, "name": new})
    for plant in found:
        big = plant["mw"] >= rules["hydro_mw" if plant["kind"] == "vann" else "wind_mw"]
        plant["theme"] = plant["kind"] if big and plant["name"] not in rules["local"] else ""
    for name in rules["local"]:
        if name not in {plant["name"] for plant in found}:
            sys.exit(f"kraft.json nevner {name}, som ikke er et kraftverk i drift")
    return found


def inside(at, polygon):
    """Om et sted ligger i en flate med hull."""
    x, y = at
    hit = False
    for ring in polygon:
        for (ax, ay), (bx, by) in zip(ring, ring[1:]):
            if (ay > y) != (by > y) and x < (bx - ax) * (y - ay) / (by - ay) + ax:
                hit = not hit
    return hit


def placed(found):
    """Kraftverkene med kommunen og fylket de ligger i på kartet. Mange ligger i
    fjæra, og kystlinjen på kartet er forenklet. De flyttes inn på land. De som
    ligger i Sverige eller til havs, er ikke med."""
    areas = []
    for unit in json.loads((WORK / "norge_land.geojson").read_text(encoding="utf-8"))["features"]:
        shape = unit["geometry"]
        polygons = [shape["coordinates"]] if shape["type"] == "Polygon" else shape["coordinates"]
        for polygon in polygons:
            xs, ys = zip(*polygon[0])
            areas.append((min(xs), min(ys), max(xs), max(ys), polygon, unit["properties"]))
    kept = []
    for plant in found:
        x, y = plant["at"]
        for west, south, east, north, polygon, unit in areas:
            if west <= x <= east and south <= y <= north and inside(plant["at"], polygon):
                kept.append({**plant, "unit": unit["name"], "parent": unit["parent"]})
                break
        else:
            shore = ashore(plant["at"], areas) if plant["inland"] else None
            if shore:
                at, away, unit = shore
                print(f"  flyttet {away:.0f} m inn på land: {plant['name']}")
                kept.append({**plant, "at": at, "unit": unit["name"], "parent": unit["parent"]})
                continue
            print(f"  utenfor landet: {plant['name']} ({plant['mw']} MW)")
            if plant["theme"]:
                sys.exit(f"{plant['name']} er stort og kan ikke utelates")
    return kept


def ashore(at, areas):
    """Det nærmeste stedet på land, avstanden dit og kommunen, eller `None` når
    det er lenger unna enn `SHORE`."""
    x, y = at
    best = None
    for west, south, east, north, polygon, unit in areas:
        if not (west - SHORE <= x <= east + SHORE and south - SHORE <= y <= north + SHORE):
            continue
        for ring in polygon:
            for (ax, ay), (bx, by) in zip(ring, ring[1:]):
                dx, dy = bx - ax, by - ay
                t = ((x - ax) * dx + (y - ay) * dy) / ((dx * dx + dy * dy) or 1)
                t = max(0, min(1, t))
                edge = [ax + t * dx, ay + t * dy]
                away = math.dist(at, edge)
                if away <= SHORE and (best is None or away < best[0]):
                    best = (away, edge, polygon, unit)
    if not best:
        return None
    # Litt innenfor kanten, i den retningen som er på land.
    _, edge, polygon, unit = best
    for step in (50, 20, 5):
        for turn in range(16):
            angle = math.tau * turn / 16
            spot = [edge[0] + step * math.cos(angle), edge[1] + step * math.sin(angle)]
            if inside(spot, polygon):
                return spot, math.dist(at, spot), unit
    return None


def told_apart(found):
    """Gir kraftverkene i et fylke ulike navn. Et vindkraftverk som heter det
    samme som et vannkraftverk får slaget i navnet, og ellers får de
    kommunen."""

    def clashes():
        named = {}
        for plant in found:
            named.setdefault((plant["parent"], plant["name"].lower()), []).append(plant)
        return [plants for plants in named.values() if len(plants) > 1]

    # Delene av et sammenslått kraftverk er andre navn på det. Heter et annet
    # kraftverk i fylket det samme, er navnet det kraftverkets.
    named = {(plant["parent"], plant["name"].lower()) for plant in found}
    for plant in found:
        for name in [name for name in plant["alt"] if name != plant["name"]]:
            if (plant["parent"], name.lower()) in named:
                print(f"  {name} er et annet kraftverk enn {plant['name']}")
                plant["alt"].remove(name)
        plant["name_en"] = plant["name"]
    for same in clashes():
        if len({plant["kind"] for plant in same}) > 1:
            for plant in same:
                if plant["kind"] == "vind":
                    plant["alt"] = [plant["name"], *plant["alt"]]
                    plant["name_en"] = f"{plant['name']} wind farm"
                    plant["name"] = f"{plant['name']} vindkraftverk"
    for same in clashes():
        for plant in same:
            plant["alt"] = [plant["name"], *plant["alt"]]
            plant["name"] = plant["name_en"] = f"{plant['name']} ({plant['unit']})"
    for same in clashes():
        # Samme navn i samme kommune: effekten skiller dem.
        for plant in same:
            place = plant["name"][:-1]
            plant["name"] = f"{place}, {size(plant['mw']).replace('.', ',')})"
            plant["name_en"] = f"{place}, {size(plant['mw'])})"
    if clashes():
        sys.exit(f"to kraftverk i samme fylke heter det samme: {clashes()}")


def size(mw):
    return f"{mw * 1000:.0f} kW" if mw < 1 else f"{mw:.1f} MW"


def write(name, features):
    path = WORK / name
    path.write_text(json.dumps({"type": "FeatureCollection", "features": features}, ensure_ascii=False) + "\n")
    print(f"{path}: {len(features)}")


def main():
    rules = json.loads(Path("data/datasets/kraft.json").read_text(encoding="utf-8"))
    found = plants(load("vannkraft"), "vannkraftverknr", hydro, "vann")
    found += plants(load("vindkraft"), "anleggsnr", wind, "vind")
    found = placed(ruled(found, rules))
    told_apart(found)
    names = {plant["name"] for plant in found}
    for name in rules["alt"]:
        if name not in names:
            sys.exit(f"kraft.json har andre navn på {name}, som ikke er med")
    for theme in ("vann", "vind"):
        board = [plant for plant in found if plant["theme"] == theme]
        if len({plant["name"] for plant in board}) != len(board):
            sys.exit(f"to kraftverk på brettet {theme} heter det samme")
        for index, plant in enumerate(board):
            for other in board[index + 1 :]:
                away = math.dist(plant["at"], other["at"])
                if away < APART:
                    sys.exit(f"{plant['name']} og {other['name']} ligger {away:.0f} m fra hverandre")

    found.sort(key=lambda plant: (plant["kind"], -plant["mw"], plant["name"], plant["code"]))
    write(
        "norge-kraftverk.geojson",
        [
            {
                "type": "Feature",
                "geometry": {"type": "Point", "coordinates": [round(x, 1) for x in plant["at"]]},
                "properties": {
                    "code": plant["code"],
                    "name_nb": plant["name"],
                    "name_en": plant["name_en"],
                    "alt": "|".join(rules["alt"].get(plant["name"], []) + plant["alt"]),
                    "theme": plant["theme"],
                    "parent": plant["parent"],
                    "rank": plant["mw"],
                    "plant": {
                        key: round(value, 3)
                        for key in ("mw", "head", "since", "turbines")
                        if (value := plant[key]) is not None
                    },
                },
            }
            for plant in found
        ],
    )
    for theme in ("vann", "vind"):
        board = [plant for plant in found if plant["theme"] == theme]
        print(f"  {theme}: {len(board)} store, {sum(plant['mw'] for plant in board):.0f} MW")
    counties = {}
    for plant in found:
        counties[plant["parent"]] = counties.get(plant["parent"], 0) + 1
    print(f"  per fylke: {dict(sorted(counties.items()))}")

    lines = [
        row
        for name in ("transmisjonsnett", "sjokabler")
        for row in load(name)
        if row["attributes"]["nvenettnivaa"] == TRANSMISSION and row.get("geometry")
    ]
    write(
        "kraftnett.geojson",
        [
            {
                "type": "Feature",
                "geometry": {"type": "MultiLineString", "coordinates": row["geometry"]["paths"]},
                "properties": {"kv": row["attributes"]["spenning_kv"]},
            }
            for row in lines
        ],
    )


if __name__ == "__main__":
    main()
