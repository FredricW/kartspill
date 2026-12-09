#!/usr/bin/env python3
"""Henter flagg og våpen til `kart-tools emblems`.

    emblemer.py land      flagget til hvert land
    emblemer.py fylke     fylkesvåpnene
    emblemer.py kommune   kommunevåpnene

Wikidata sier hvilket bilde som hører til en kode, og Wikimedia Commons gir
bildet som PNG og hvem som har laget det. Kodene det spørres etter er dem
registeret i `data/registry` har for nivået.

Bildene legges i `.cache/sources/emblemer/<nivå>/<kode>.png`. Listen over
filene, opphavet og lisensen skrives til `data/emblems/kilder-<nivå>.json` og
sjekkes inn. Den sier også hvilken fil som er brukt, så et nytt bygg gir samme
bilder til noen ber om nye med `--oppdater`.

Kjøres fra roten av repoet.
"""

import html
import json
import re
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path

SOURCES = Path(".cache/sources/emblemer")
CREDITS = Path("data/emblems")
AGENT = {"User-Agent": "kartspill-pipeline/1.0"}

# Nivå: registeret kodene står i, egenskapen i Wikidata som bærer koden, det
# som står foran koden der, egenskapen som bærer bildet, og høyden bildet
# hentes i. Høyden er det dobbelte av den appen lagrer, så nedskaleringen
# blir jevn.
LEVELS = {
    "land": ("verden", "P297", "", "P41", 240),
    "fylke": ("norge", "P300", "NO-", "P94", 288),
    "kommune": ("norge", "P2504", "", "P94", 288),
}

# Koder der Wikidata har flere gjeldende bilder, eller et annet enn det som
# brukes: `{nivå: {kode: filnavn på Commons}}`.
PICK = {}


def fetch(url, tries=5):
    """Henter en adresse, og venter og prøver igjen når tjeneren ber om det."""
    for attempt in range(tries):
        try:
            request = urllib.request.Request(url, headers=AGENT)
            with urllib.request.urlopen(request, timeout=90) as response:
                return response.read()
        except urllib.error.HTTPError as error:
            if error.code not in (429, 500, 502, 503) or attempt + 1 == tries:
                raise
            wait = int(error.headers.get("Retry-After") or 0) or 5 * (attempt + 1)
            time.sleep(wait)
        except urllib.error.URLError:
            if attempt + 1 == tries:
                raise
            time.sleep(5 * (attempt + 1))


def wanted(level):
    """Kodene registeret har for nivået."""
    registry = json.loads(Path(f"data/registry/{LEVELS[level][0]}.json").read_text())
    return sorted(key.split(":", 1)[1] for key in registry["ids"] if key.startswith(f"{level}:"))


def files(level):
    """`{kode: filnavn på Commons}` for bildene som gjelder i dag."""
    _, code_property, prefix, image_property, _ = LEVELS[level]
    # En kode eller et bilde med sluttdato er historie, som Bergens gamle
    # kommunenummer eller et flagg landet har byttet ut.
    query = f"""
        SELECT ?code ?image ?rank WHERE {{
          ?item p:{code_property} ?c. ?c ps:{code_property} ?code.
          FILTER NOT EXISTS {{ ?c pq:P582 ?codeEnd }}
          ?item p:{image_property} ?s. ?s ps:{image_property} ?image; wikibase:rank ?rank.
          FILTER NOT EXISTS {{ ?s pq:P582 ?imageEnd }}
          FILTER(?rank != wikibase:DeprecatedRank)
        }}"""
    url = "https://query.wikidata.org/sparql?" + urllib.parse.urlencode({"query": query, "format": "json"})
    found = {}
    for row in json.loads(fetch(url))["results"]["bindings"]:
        code = row["code"]["value"]
        if not code.startswith(prefix):
            continue
        name = urllib.parse.unquote(row["image"]["value"].rsplit("/", 1)[1]).replace("_", " ")
        preferred = row["rank"]["value"].endswith("PreferredRank")
        found.setdefault(code[len(prefix) :], set()).add((not preferred, name))
    chosen = {}
    for code in wanted(level):
        picked = PICK.get(level, {}).get(code)
        candidates = sorted(found.get(code, ()))
        # Et foretrukket bilde går foran de andre.
        candidates = [name for rank, name in candidates if rank == candidates[0][0]]
        if picked:
            chosen[code] = picked
        elif len(candidates) == 1:
            chosen[code] = candidates[0]
        elif candidates:
            sys.exit(f"{level} {code} har flere bilder: {candidates}. Velg ett i PICK")
    return chosen


def plain(markup):
    """Opphavet slik Commons skriver det, uten HTML."""
    text = html.unescape(re.sub(r"<[^>]+>", "", markup or ""))
    return re.sub(r"\s+", " ", text).strip()[:160]


def describe(names, height):
    """Det Commons vet om filene: adressen til en PNG, opphav og lisens."""
    described = {}
    for start in range(0, len(names), 50):
        batch = names[start : start + 50]
        query = urllib.parse.urlencode(
            {
                "action": "query",
                "format": "json",
                "prop": "imageinfo",
                "iiprop": "url|extmetadata",
                "iiurlheight": height,
                "iiextmetadatafilter": "LicenseShortName|Artist|LicenseUrl",
                "titles": "|".join(f"File:{name}" for name in batch),
            }
        )
        result = json.loads(fetch(f"https://commons.wikimedia.org/w/api.php?{query}"))["query"]
        # Commons skriver om titler, og svaret bruker den nye.
        renamed = {entry["to"]: entry["from"] for entry in result.get("normalized", [])}
        for page in result["pages"].values():
            title = renamed.get(page["title"], page["title"])
            if "imageinfo" in page:
                described[title.removeprefix("File:")] = page["imageinfo"][0]
    return described


def main(level, refresh):
    lock = CREDITS / f"kilder-{level}.json"
    locked = json.loads(lock.read_text()) if lock.exists() and not refresh else {}
    chosen = {code: entry["file"] for code, entry in locked.items()} or files(level)
    described = describe(sorted(set(chosen.values())), LEVELS[level][4])

    folder = SOURCES / level
    folder.mkdir(parents=True, exist_ok=True)
    credits = {}
    for code, name in sorted(chosen.items()):
        info = described.get(name)
        if info is None:
            sys.exit(f"{level} {code}: Commons har ikke filen {name}")
        meta = info.get("extmetadata", {})
        credits[code] = {
            "file": name,
            "artist": plain(meta.get("Artist", {}).get("value")),
            "license": plain(meta.get("LicenseShortName", {}).get("value")),
            "license_url": meta.get("LicenseUrl", {}).get("value", ""),
        }
        path = folder / f"{code}.png"
        # Et bilde som er hentet før, hentes på nytt bare når filen er byttet.
        if path.exists() and locked.get(code, {}).get("file") == name:
            continue
        path.write_bytes(fetch(info["thumburl"]))
        time.sleep(0.1)

    missing = [code for code in wanted(level) if code not in credits]
    CREDITS.mkdir(parents=True, exist_ok=True)
    lock.write_text(json.dumps(credits, ensure_ascii=False, indent=1, sort_keys=True) + "\n")
    print(f"{lock}: {len(credits)} bilder" + (f", mangler {', '.join(missing)}" if missing else ""))


if __name__ == "__main__":
    arguments = [argument for argument in sys.argv[1:] if not argument.startswith("--")]
    if len(arguments) != 1 or arguments[0] not in LEVELS:
        sys.exit(__doc__)
    main(arguments[0], "--oppdater" in sys.argv)
