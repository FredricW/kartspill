#!/usr/bin/env python3
"""Skriver hvilken bydel hver grunnkrets hører til, slik build.sh trenger det.

    bydeler.py    .cache/work/bydeler-kretser.csv med krets, bydel og navn

Bydelene er SSBs standard for bydelsinndeling (klassifikasjon 103), og
korrespondansen til grunnkretsene sier hvilke flater hver bydel består av.
Svaret fra nettet lagres i .cache/sources, så neste bygg ikke trenger nett.
Kjøres fra roten av repoet.
"""

import csv
import json
import urllib.request
from pathlib import Path

SOURCES = Path(".cache/sources")
WORK = Path(".cache/work")
AGENT = {"User-Agent": "stedsans-pipeline/1.0", "Accept": "application/json"}
# «Bydelsinndeling 2020 - Delområde- og grunnkretsinndeling 2026» i SSB Klass.
# Hver årgang av grunnkretsene har sin egen tabell.
TABLE = 2815
YEAR = "2026"


def fetch():
    url = f"https://data.ssb.no/api/klass/v1/correspondencetables/{TABLE}"
    request = urllib.request.Request(url, headers=AGENT)
    with urllib.request.urlopen(request, timeout=60) as response:
        return json.load(response)["correspondenceMaps"]


def main():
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
    out = WORK / "bydeler-kretser.csv"
    with open(out, "w", newline="") as file:
        writer = csv.writer(file)
        writer.writerow(["krets", "bydel", "navn"])
        writer.writerows(rows)
    print(f"{out}: {len(rows)} grunnkretser i {len({row[1] for row in rows})} bydeler")


if __name__ == "__main__":
    main()
