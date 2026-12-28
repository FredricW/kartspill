#!/usr/bin/env python3
"""Lager faktafilene som `kart-tools pack` leser: tallene spillet viser om
en forekomst når svaret er gitt.

    fakta.py norge    folketall og areal per kommune (SSB), høyden til fjell,
                      banene hver stasjon ligger på, folketall i byer og
                      steder (SSBs tettsteder)
    fakta.py natur    arealet til innsjøer, øyer og isbreer, og fylket de ligger i
    fakta.py bydeler  folketall (SSB) og areal per bydel
    fakta.py verden   folketall, areal og hovedstad per land
    fakta.py usa      folketall, areal og hovedstad per delstat

En faktafil er `{nivå: {kode: {population, area, height, within, capital, plant}}}`.
Svar fra nettet lagres i .cache/sources, så neste bygg ikke trenger nett.
Kjøres fra roten av repoet, etter at build.sh har skrevet råfilene.
"""

import csv
import json
import sys
import urllib.request
from pathlib import Path

import tettsteder

SOURCES = Path(".cache/sources")
WORK = Path(".cache/work")
AGENT = {"User-Agent": "stedsans-pipeline/1.0", "Content-Type": "application/json"}
# Byene uten bydeler hos SSB, med områdene vi har satt sammen selv.
CITY_AREAS = json.loads(Path("data/datasets/byomrader.json").read_text())
# Året SSB-tallene gjelder for: folketall og areal per 1. januar.
SSB_YEAR = "2026"
# Året Census Bureaus anslag for delstatene i USA gjelder for, per 1. juli.
CENSUS_YEAR = "2025"
# En flate hører til et fylke når minst så mye av den ligger der.
MIN_SHARE = 0.15


def cached(path, build):
    """Leser `path`, eller bygger innholdet og lagrer det."""
    if path.exists():
        return json.loads(path.read_text())
    value = build()
    path.write_text(json.dumps(value, ensure_ascii=False, indent=1, sort_keys=True) + "\n")
    return value


def write(name, facts):
    path = WORK / f"{name}-fakta.json"
    path.write_text(json.dumps(facts, ensure_ascii=False, indent=1, sort_keys=True) + "\n")
    print(f"{path}: " + ", ".join(f"{len(codes)} {level}" for level, codes in facts.items()))


def ssb(table, query, is_region=lambda code: len(code) == 4, dimension="Region"):
    """Henter en SSB-tabell og gir `{region: sum av verdiene}`. Uten
    `is_region` er regionene kommunenumre. `dimension` er navnet tabellen
    har på regionene."""
    body = {
        "query": [
            {"code": code, "selection": {"filter": kind, "values": values}}
            for code, kind, values in query
        ],
        "response": {"format": "json-stat2"},
    }
    request = urllib.request.Request(
        f"https://data.ssb.no/api/v0/no/table/{table}",
        data=json.dumps(body).encode(),
        headers=AGENT,
    )
    with urllib.request.urlopen(request, timeout=60) as response:
        data = json.load(response)
    # Regionen er første dimensjon. Resten summeres.
    regions = data["dimension"][dimension]["category"]["index"]
    per_region = len(data["value"]) // len(regions)
    totals = {}
    for code, index in regions.items():
        values = data["value"][index * per_region : (index + 1) * per_region]
        if is_region(code) and all(value is not None for value in values):
            totals[code] = sum(values)
    return totals


def ssb_settlements(municipalities):
    """Bosatte i den delen av hvert tettsted som ligger i hver kommune, som
    `{"kommune tettsted": antall}`."""
    body = {
        "query": [
            {"code": "Region", "selection": {"filter": "item", "values": municipalities}},
            {"code": "TettSted", "selection": {"filter": "all", "values": ["*"]}},
            {"code": "ContentsCode", "selection": {"filter": "item", "values": ["Bosatte"]}},
            {"code": "Tid", "selection": {"filter": "item", "values": [SSB_YEAR]}},
        ],
        "response": {"format": "json-stat2"},
    }
    request = urllib.request.Request(
        "https://data.ssb.no/api/v0/no/table/14216",
        data=json.dumps(body).encode(),
        headers=AGENT,
    )
    with urllib.request.urlopen(request, timeout=120) as response:
        data = json.load(response)
    regions, settlements = (
        sorted(index, key=index.get)
        for index in (data["dimension"][name]["category"]["index"] for name in data["id"][:2])
    )
    pairs = (f"{region} {settlement}" for region in regions for settlement in settlements)
    return {pair: count for pair, count in zip(pairs, data["value"]) if count}


def round_to(value, digits):
    """Runder til `digits` gjeldende sifre."""
    if value == 0:
        return 0
    text = f"{value:.{digits - 1}e}"
    return float(text)


def norge():
    everywhere = ("Region", "all", ["*"])
    year = ("Tid", "item", [SSB_YEAR])
    population = cached(
        SOURCES / f"ssb_folketall_{SSB_YEAR}.json",
        lambda: ssb("07459", [everywhere, year]),
    )
    # Land og ferskvann til sammen, i kvadratkilometer.
    area = cached(
        SOURCES / f"ssb_areal_{SSB_YEAR}.json",
        lambda: ssb("09280", [everywhere, ("Arealtype", "all", ["*"]), year]),
    )
    units = json.loads((WORK / "norge_land.geojson").read_text())["features"]
    kommuner = {}
    for unit in units:
        code = unit["properties"]["code"]
        if code not in population or code not in area:
            sys.exit(f"SSB mangler tall for kommune {code} i {SSB_YEAR}")
        kommuner[code] = {"population": population[code], "area": round(area[code], 1)}

    peaks = json.loads((WORK / "natur-fjell.geojson").read_text())["features"]
    # Noen fjell har ingen høyde i N1000. De står uten fakta.
    fjell = {
        peak["properties"]["code"]: {"height": int(peak["properties"]["rank"])}
        for peak in peaks
        if peak["properties"]["rank"] > 0
    }
    # Banene en stasjon ligger på står der andre steder har fylket.
    stations = json.loads((WORK / "norge-stasjoner.geojson").read_text())["features"]
    stasjoner = {
        station["properties"]["code"]: {"within": station["properties"]["lines"]}
        for station in stations
    }
    # Lengden av en bane er sporet Bane NOR fører under navnet dens.
    lines = json.loads((WORK / "norge-baner.geojson").read_text())["features"]
    baner = {line["properties"]["code"]: {"length": line["properties"]["length"]} for line in lines}
    # Effekten, fallhøyden og året til kraftverkene.
    plants = json.loads((WORK / "norge-kraftverk.geojson").read_text())["features"]
    kraftverk = {
        plant["properties"]["code"]: {"plant": plant["properties"]["plant"]} for plant in plants
    }
    # Byene står på to nivåer, med samme kode.
    settlements = cached(
        SOURCES / f"ssb_tettsteder_folketall_{SSB_YEAR}.json",
        lambda: ssb_settlements(sorted(kommuner)),
    )
    people = tettsteder.populations(
        {tuple(pair.split()): count for pair, count in settlements.items()}
    )
    steder = {code: {"population": count} for code, count in people.items()}
    towns = json.loads((WORK / "norge-byer.geojson").read_text())["features"]
    byer = {
        code: steder[code]
        for code in (town["properties"]["code"] for town in towns)
        if code in steder
    }
    write(
        "norge",
        {
            "kommune": kommuner,
            "by": byer,
            "sted": steder,
            "fjell": fjell,
            "stasjon": stasjoner,
            "bane": baner,
            "kraftverk": kraftverk,
        },
    )


def natur():
    # Arealet står i de ferdige kartene, etter at flatene er trukket fra hverandre.
    area = {}
    for name in ("land", "fjord"):
        topology = json.loads((WORK / f"natur-{name}.topojson").read_text())
        for geometry in topology["objects"]["map"]["geometries"]:
            properties = geometry["properties"]
            if properties["kind"] == "unit":
                area[properties["code"]] = properties["rank"]

    facts = {}
    for kind in ("innsjo", "isbre", "oy", "fjord"):
        # Arealet av hver flate i hvert fylke, fra build.sh.
        shares = {}
        with open(WORK / f"natur-{kind}-fylker.csv", newline="") as file:
            for row in csv.DictReader(file):
                county = row["fylkesnavn"].split(" - ")[0]
                by_county = shares.setdefault(row["code"], {})
                by_county[county] = by_county.get(county, 0.0) + float(row["km2"])
        for code, by_county in shares.items():
            if code not in area:
                continue  # flaten ble for liten til å komme med på kartet
            total = sum(by_county.values())
            ranked = sorted(by_county.items(), key=lambda item: -item[1])
            fact = {"within": [county for county, km2 in ranked[:3] if km2 >= total * MIN_SHARE]}
            # Fjordflatene er satt sammen av fjordkatalogens deler og sier
            # lite om hvor stor fjorden er, så de får ikke areal.
            if kind != "fjord":
                km2 = area[code]
                fact["area"] = round(km2, 1) if km2 < 100 else round(km2)
            facts[code] = fact
    write("norge-natur", {"natur": facts})


def bydeler():
    area = {}
    for city in ("oslo", "oslo-2028", "bergen", "stavanger", *CITY_AREAS):
        with open(WORK / f"bydeler-{city}-areal.csv", newline="") as file:
            # Kartene er flatetro, så arealet kan måles rett i dem.
            for row in csv.DictReader(file):
                area[row["code"]] = float(row["km2"])

    # Oslos bydeler har en bokstav etter koden i SSB-tabellen, fordi bydelene
    # fra før 2004 har de samme numrene.
    def region(code):
        return code + "a" if code.startswith("0301") else code

    # Tabellen har også de gamle bydelene, som står uten tall dette året.
    population = cached(
        SOURCES / f"ssb_bydeler_folketall_{SSB_YEAR}.json",
        lambda: ssb(
            "10826",
            [("Region", "all", ["*"]), ("Tid", "item", [SSB_YEAR])],
            is_region=lambda code: True,
        ),
    )
    counted = oslo_2028()
    for city in CITY_AREAS:
        counted.update(own_areas(city))
    bydel = {}
    for code, km2 in sorted(area.items()):
        if code in counted:
            people = counted[code]
        elif region(code) in population:
            people = population[region(code)]
        else:
            sys.exit(f"SSB mangler folketall for bydelen {code} i {SSB_YEAR}")
        bydel[code] = {"population": people, "area": round(km2, 1)}
    write("norge-bydeler", {"bydel": bydel})


def tract_population(city, municipality):
    """Folketallet i hver grunnkrets i kommunen."""
    return cached(
        SOURCES / f"ssb_{city}_grunnkretser_folketall_{SSB_YEAR}.json",
        lambda: ssb(
            "04317",
            [("Grunnkretser", "all", [f"{municipality}*"]), ("Tid", "item", [SSB_YEAR])],
            is_region=lambda code: True,
            dimension="Grunnkretser",
        ),
    )


def own_areas(city):
    """Folketallet i områdene i en by uten bydeler, summert fra kretsene."""
    definition = CITY_AREAS[city]
    per_krets = tract_population(city, definition["municipality"])
    # SSB har ingen rad for en krets der ingen bor.
    return {
        area["code"]: sum(per_krets.get(tract, 0) for tract in area["tracts"])
        for area in definition["areas"]
    }


def oslo_2028():
    """Folketallet i bydelene Oslo får i 2028: de som bor i hver grunnkrets i
    dag, lagt i den nye bydelen. I en krets den nye grensen går gjennom,
    deles de etter andelene Oslo kommune har regnet ut."""
    per_krets = tract_population("oslo", "0301")
    with open(WORK / "bydeler-oslo-2028-kretser.csv", newline="") as file:
        whole = {row["krets"]: row["bydel"] for row in csv.DictReader(file)}
    people = {}
    seen = set()
    with open(WORK / "bydeler-oslo-2028-andeler.csv", newline="") as file:
        for row in csv.DictReader(file):
            krets, share = row["krets"], row["andel"]
            # Uten andel bor det ingen der i kommunens tall. Har SSB likevel
            # noen, legges de i bydelen hele kretsen står i.
            if share == "":
                share = 1.0 if whole[krets] == row["bydel"] else 0.0
            here = float(share) * per_krets.get(krets, 0)
            people[row["bydel"]] = people.get(row["bydel"], 0) + here
            seen.add(krets)
    # Kretsen 9999 er de uten fast bosted og hører ikke til noen bydel.
    missing = sorted(
        krets
        for krets, count in per_krets.items()
        if count and krets not in seen and not krets.endswith("9999")
    )
    if missing:
        sys.exit(f"kretser med folk, men uten bydel i 2028: {missing}")
    return {code: round(count) for code, count in people.items() if code.startswith("oslo-2028")}


def verden():
    people, area = {}, {}
    with open(WORK / "ne-land-fakta.csv", newline="") as file:
        for row in csv.DictReader(file):
            code = row["code"]
            people[code] = people.get(code, 0) + float(row["pop"] or 0)
            area[code] = area.get(code, 0) + float(row["km2"] or 0)
    capitals = json.loads((WORK / "hovedsteder.geojson").read_text())["features"]
    capital_of = {capital["properties"]["code"]: capital["properties"] for capital in capitals}

    land = {}
    for code in sorted(people):
        fact = {}
        if people[code] > 0:
            fact["population"] = int(round_to(people[code], 3))
        # Arealet regnes fra kartet, og det er for grovt for de minste statene.
        if area[code] >= 100:
            fact["area"] = int(round_to(area[code], 3))
        if code in capital_of:
            capital = capital_of[code]
            fact["capital"] = {"nb": capital["name_nb"], "en": capital["name_en"]}
        land[code] = fact
    write("verden", {"land": land})


def usa():
    """Delstatene i USA. Folketallet er Census Bureaus anslag per 1. juli
    (filen hentes av `just data-fetch`), og arealet er flaten på kartet."""
    with open(WORK / "usa-areal.csv", newline="") as file:
        states = list(csv.DictReader(file))
    with open(SOURCES / "census" / f"NST-EST{CENSUS_YEAR}-ALLDATA.csv", newline="") as file:
        # Radene med SUMLEV 040 er delstatene, Washington D.C. og Puerto Rico.
        people = {
            row["NAME"]: int(row[f"POPESTIMATE{CENSUS_YEAR}"])
            for row in csv.DictReader(file)
            if row["SUMLEV"] == "040"
        }
    with open(WORK / "usa-hovedsteder.csv", newline="") as file:
        capital_of = {row["ADM1NAME"]: row["NAME"] for row in csv.DictReader(file)}

    delstat = {}
    for state in sorted(states, key=lambda state: state["code"]):
        name = state["name"]
        if name not in people:
            sys.exit(f"Census Bureau mangler folketall for {name} i {CENSUS_YEAR}")
        fact = {
            "population": int(round_to(people[name], 3)),
            "area": int(round_to(float(state["km2"]), 3)),
        }
        # Washington D.C. er hovedstaden i landet og har ingen egen.
        if name in capital_of:
            fact["capital"] = {"nb": capital_of[name], "en": capital_of[name]}
        elif state["code"] != "US-DC":
            sys.exit(f"Natural Earth mangler hovedstaden i {name}")
        delstat[state["code"]] = fact
    write("usa", {"delstat": delstat})


if __name__ == "__main__":
    commands = {
        "norge": norge,
        "natur": natur,
        "bydeler": bydeler,
        "verden": verden,
        "usa": usa,
    }
    if len(sys.argv) != 2 or sys.argv[1] not in commands:
        sys.exit(__doc__)
    commands[sys.argv[1]]()
