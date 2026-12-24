#!/usr/bin/env python3
"""Lager kraftverkene og kraftnettet som `kart-tools` leser, av NVEs data.

Kraftverkene er punkter i Norge-pakken: vannkraftverkene og vindkraftverkene
som er store nok. Kraftnettet er transmisjonsnettet, som tegnes som et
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
# To kraftverk på samme brett ligger minst så langt fra hverandre, i meter.
# Ligger de tettere, må reglene slå dem sammen eller holde ett utenfor.
APART = 1500
# Radene til ett kraftverk ligger høyst så langt fra hverandre, i meter.
SAME_PLANT = 1000
# Transmisjonsnettet i feltet `nvenettnivaa`.
TRANSMISSION = 1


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


def plants(rows, number, read, least, kind):
    """Kraftverkene i drift på minst `least` MW. Et kraftverk har noen ganger
    flere rader, én per bygning, med samme nummer."""
    found = {}
    for row in sorted(rows, key=lambda row: row["attributes"]["objectid"]):
        facts = row["attributes"]
        if facts["status"] != "D":
            continue
        plant = read(facts)
        if not plant["name"] or (plant["mw"] or 0) <= 0:
            continue
        at = [row["geometry"]["x"], row["geometry"]["y"]]
        code = f"{kind}-{facts[number]}"
        if code in found:
            if found[code]["mw"] != plant["mw"] or math.dist(found[code]["at"], at) > SAME_PLANT:
                sys.exit(f"{plant['name']} har rader som ikke stemmer med hverandre")
            continue
        found[code] = {**plant, "code": code, "at": at, "theme": kind, "least": least}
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


def ruled(found, rules):
    """Kraftverkene etter at reglene har slått sammen, holdt utenfor og gitt
    nye navn, og de som er store nok etterpå."""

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
        parts = sorted((take(part) for part in parts), key=lambda plant: -plant["mw"])
        if any(math.dist(part["at"], parts[0]["at"]) > APART for part in parts):
            sys.exit(f"delene av {name} ligger for langt fra hverandre til å slås sammen")
        turbines = [part["turbines"] for part in parts]
        found.append(
            {
                **parts[0],
                "name": name,
                "mw": sum(part["mw"] for part in parts),
                # Delene har hver sin fallhøyde, så det finnes ikke én.
                "head": None,
                "since": min(part["since"] for part in parts),
                "turbines": sum(turbines) if all(turbines) else None,
            }
        )
    for name in rules["skip"]:
        take(name)
    for name, new in rules["rename"].items():
        plant = take(name)
        found.append({**plant, "name": new})
    return [plant for plant in found if plant["mw"] >= plant["least"]]


def write(name, features):
    path = WORK / name
    path.write_text(json.dumps({"type": "FeatureCollection", "features": features}, ensure_ascii=False) + "\n")
    print(f"{path}: {len(features)}")


def main():
    rules = json.loads(Path("data/datasets/kraft.json").read_text(encoding="utf-8"))
    found = plants(load("vannkraft"), "vannkraftverknr", hydro, rules["hydro_mw"], "vann")
    found += plants(load("vindkraft"), "anleggsnr", wind, rules["wind_mw"], "vind")
    found = ruled(found, rules)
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

    found.sort(key=lambda plant: (plant["theme"], -plant["mw"], plant["name"]))
    write(
        "norge-kraftverk.geojson",
        [
            {
                "type": "Feature",
                "geometry": {"type": "Point", "coordinates": [round(x, 1) for x in plant["at"]]},
                "properties": {
                    "code": plant["code"],
                    "name_nb": plant["name"],
                    "alt": "|".join(rules["alt"].get(plant["name"], [])),
                    "theme": plant["theme"],
                    "rank": plant["mw"],
                    "plant": {
                        key: round(value, 1)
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
        print(f"  {theme}: {len(board)}, {sum(plant['mw'] for plant in board):.0f} MW")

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
