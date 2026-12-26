#!/usr/bin/env python3
"""Skriver hvilken bydel hver grunnkrets hører til, slik build.sh trenger det.

    bydeler.py    .cache/work/bydeler-kretser.csv med krets, bydel og navn,
                  og det samme for Oslos bydeler fra 2028 i
                  .cache/work/bydeler-oslo-2028-kretser.csv, og for områdene
                  i byer uten bydeler i .cache/work/bydeler-<by>-kretser.csv

Bydelene er SSBs standard for bydelsinndeling (klassifikasjon 103), og
korrespondansen til grunnkretsene sier hvilke flater hver bydel består av.
Bydelene Oslo får i 2028, står ikke hos SSB ennå. De kommer fra
koblingstabellen Oslo kommune har laget for å regne om statistikk. Områdene i
byer uten bydeler er våre egne og står i data/datasets/byomrader.json.
Svarene fra nettet lagres i .cache/sources, så neste bygg ikke trenger nett.
Kjøres fra roten av repoet.
"""

import csv
import json
import re
import sys
import urllib.request
import zipfile
from pathlib import Path
from xml.etree import ElementTree

SOURCES = Path(".cache/sources")
WORK = Path(".cache/work")
AREAS = Path("data/datasets/byomrader.json")
AGENT = {"User-Agent": "stedsans-pipeline/1.0", "Accept": "application/json"}
# «Bydelsinndeling 2020 - Delområde- og grunnkretsinndeling 2026» i SSB Klass.
# Hver årgang av grunnkretsene har sin egen tabell.
TABLE = 2815
YEAR = "2026"
# «Koblingstabell nye bydeler (2028)» fra Oslo kommune, versjonen fra
# 10. desember 2026. Grensene er foreløpige til de trer i kraft, og kommunen
# legger ut en ny fil når de endres. Da byttes adressen her.
OSLO_2028 = (
    "https://www.oslo.kommune.no/get-file/2808770/"
    "b4e8f51bfe9b2559c8ac921b3a8425e7b3280edafab191bb8b7276994a8ce994"
)
# Marka er det samme området før og etter reformen og beholder koden sin.
MARKA = ("030117", "Marka")
SHEET = "{http://schemas.openxmlformats.org/spreadsheetml/2006/main}"
RELATION = "{http://schemas.openxmlformats.org/officeDocument/2006/relationships}id"


def fetch():
    url = f"https://data.ssb.no/api/klass/v1/correspondencetables/{TABLE}"
    request = urllib.request.Request(url, headers=AGENT)
    with urllib.request.urlopen(request, timeout=60) as response:
        return json.load(response)["correspondenceMaps"]


def write(name, header, rows):
    out = WORK / name
    with open(out, "w", newline="") as file:
        writer = csv.writer(file)
        writer.writerow(header)
        writer.writerows(rows)
    return out


def today():
    path = SOURCES / f"ssb_bydeler_{YEAR}.json"
    if path.exists():
        pairs = json.loads(path.read_text())
    else:
        pairs = fetch()
        path.write_text(json.dumps(pairs, ensure_ascii=False, indent=1, sort_keys=True) + "\n")
    rows = sorted(
        (pair["targetCode"], pair["sourceCode"], pair["sourceName"])
        for pair in pairs
        # 99 er «uoppgitt» og har ingen flate.
        if not pair["sourceCode"].endswith("99")
    )
    out = write("bydeler-kretser.csv", ["krets", "bydel", "navn"], rows)
    print(f"{out}: {len(rows)} grunnkretser i {len({row[1] for row in rows})} bydeler")


def sheet(book, name):
    """Radene i et ark i en xlsx-fil, som `{kolonneoverskrift: tekst}`."""
    workbook = ElementTree.fromstring(book.read("xl/workbook.xml"))
    targets = {
        relation.get("Id"): relation.get("Target")
        for relation in ElementTree.fromstring(book.read("xl/_rels/workbook.xml.rels"))
    }
    (entry,) = [entry for entry in workbook.iter(f"{SHEET}sheet") if entry.get("name") == name]
    # Stien er enten fra roten av fila eller fra mappen xl.
    target = targets[entry.get(RELATION)]
    target = target[1:] if target.startswith("/") else "xl/" + target
    rows = []
    for row in ElementTree.fromstring(book.read(target)).iter(f"{SHEET}row"):
        cells = {}
        for cell in row.iter(f"{SHEET}c"):
            # Fila har teksten i cellene. En fil med delte strenger må leses
            # på en annen måte, så den stoppes her.
            assert cell.get("t") != "s", "xlsx-fila har delte strenger"
            column = re.match("[A-Z]+", cell.get("r")).group(0)
            cells[column] = "".join(cell.itertext())
        rows.append(cells)
    header = rows[0]
    # En tom celle står ikke i fila.
    return [{title: row.get(column, "") for column, title in header.items()} for row in rows[1:]]


def oslo_2028():
    path = SOURCES / "oslo_bydeler_2028.xlsx"
    if not path.exists():
        request = urllib.request.Request(OSLO_2028, headers={"User-Agent": AGENT["User-Agent"]})
        with urllib.request.urlopen(request, timeout=60) as response:
            path.write_bytes(response.read())

    def district(number, name):
        return MARKA if number == "99" else (f"oslo-2028-{number}", name)

    with zipfile.ZipFile(path) as book:
        # En krets som den nye grensen går gjennom, står i sin helhet i
        # bydelen der flest bor. Raden uten bydel er «uten registrert adresse».
        rows = sorted(
            ("0301" + row["Grunnkrets 2017"], *district(row["Bydelsnr. 2028"], row["Bydel 2028"]))
            for row in sheet(book, "Grunnkrets")
            if row["Bydelsnr. 2028"]
        )
        # Andelen av de som bor i kretsen, som hører til hver bydel. Den er tom
        # når ingen bor der.
        shares = sorted(
            (
                "0301" + row["Kode"],
                district(row["Bydelsnr. 2028"], row["Bydel 2028"])[0],
                row["Andel befolkning"],
            )
            for row in sheet(book, "Andelsnøkler")
            if row["Nivå"] == "Grunnkrets" and row["Bydelsnr. 2028"]
        )
    out = write("bydeler-oslo-2028-kretser.csv", ["krets", "bydel", "navn"], rows)
    write("bydeler-oslo-2028-andeler.csv", ["krets", "bydel", "andel"], shares)
    print(f"{out}: {len(rows)} grunnkretser i {len({row[1] for row in rows})} bydeler")



def own_areas():
    """Områdene i byer som ikke har bydeler hos SSB."""
    for city, definition in json.loads(AREAS.read_text()).items():
        rows = sorted(
            (tract, area["code"], area["name"])
            for area in definition["areas"]
            for tract in area["tracts"]
        )
        tracts = [row[0] for row in rows]
        twice = sorted({tract for tract in tracts if tracts.count(tract) > 1})
        if twice:
            sys.exit(f"{city}: grunnkretser i flere områder: {twice}")
        out = write(f"bydeler-{city}-kretser.csv", ["krets", "bydel", "navn"], rows)
        print(f"{out}: {len(rows)} grunnkretser i {len(definition['areas'])} områder")


if __name__ == "__main__":
    today()
    oslo_2028()
    own_areas()
