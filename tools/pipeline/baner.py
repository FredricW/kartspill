#!/usr/bin/env python3
"""Lager stasjonene og banene som `kart-tools pack` leser, av Bane NORs
banenettverk og rutedataene til Entur.

Banenettverket har alle stasjoner og holdeplasser som har funnes, også dem
ingen tog stopper på lenger. Rutedataene sier hvor togene stopper i dag.
Stasjonene i spillet er dem togene stopper på. Stedet og banen kommer fra
Bane NOR, og navnet er det de reisende ser hos Entur. Banene det spørres om
er dem togene stopper langs.

Valgene står i `data/datasets/POLICY-baner.md` og reglene i
`data/datasets/baner.json`. Kjøres fra roten av repoet, etter at
`build.sh baner` har skrevet råfilene.
"""

import csv
import heapq
import json
import math
import sys
from pathlib import Path

SOURCES = Path(".cache/sources")
WORK = Path(".cache/work")
ENTUR = SOURCES / "entur"
# Togslaget i rutedataene, både for ruter og for plattformer.
RAIL = "2"
# Så langt kan Enturs stasjon ligge fra Bane NORs, i meter.
SAME_STATION = 500
# En stasjon ligger på en bane når sporet går nærmere enn dette, i meter.
ON_LINE = 60
# En by har stasjon når den ligger nærmere bysenteret enn dette, i meter.
IN_TOWN = 2500
# En stasjon i rutedataene som ligger nærmere banenettet enn dette, i meter,
# og som Bane NOR ikke har, stopper bygget. Storlien ligger 3,5 km inne i
# Sverige.
IN_NORWAY = 2500
# Så langt fra en stasjon kan en bane begynne og likevel regnes til den, i
# meter.
BEGINS_NEAR = 5000
# En bane det spørres om har minst så mange stasjoner med tog, og er minst så
# lang, i meter. Med bare de to i endene er det ikke sikkert at toget går der.
ASKED_STATIONS = 3
ASKED_LENGTH = 10_000
# To spor møtes når endene ligger nærmere hverandre enn dette, i meter.
JOINED = 25
# Et hull i en bane skjøtes med sporet som ligger der når omveien er kortere
# enn dette, i meter.
BRIDGE = 10_000
# Et hull uten spor i kilden blir stående når det er kortere enn dette, i
# meter. Det synes ikke på kartet.
HOLE = 100


def slug(name):
    """Navnet med små bokstaver og bindestreker, til bruk som kode."""
    table = str.maketrans({"æ": "ae", "ø": "o", "å": "a", "é": "e", "ö": "o", "ä": "a"})
    text = name.lower().translate(table)
    return "-".join("".join(c if c.isalnum() else " " for c in text).split())


def public(name):
    """Navnet hos Entur uten «stasjon» til slutt."""
    return name.removesuffix(" stasjon")


def utm33(lon, lat):
    """Lengde- og breddegrad til meter i UTM-sone 33 på GRS80, som kartet er i."""
    a, f = 6378137.0, 1 / 298.257222101
    n = f / (2 - f)
    radius = a / (1 + n) * (1 + n**2 / 4 + n**4 / 64)
    alpha = (
        n / 2 - 2 * n**2 / 3 + 5 * n**3 / 16,
        13 * n**2 / 48 - 3 * n**3 / 5,
        61 * n**3 / 240,
    )
    phi, lam = math.radians(lat), math.radians(lon - 15)
    c = 2 * math.sqrt(n) / (1 + n)
    t = math.sinh(math.atanh(math.sin(phi)) - c * math.atanh(c * math.sin(phi)))
    xi = math.atan2(t, math.cos(lam))
    eta = math.atanh(math.sin(lam) / math.hypot(1, t))
    east = eta + sum(k * math.cos(2 * j * xi) * math.sinh(2 * j * eta) for j, k in enumerate(alpha, 1))
    north = xi + sum(k * math.sin(2 * j * xi) * math.cosh(2 * j * eta) for j, k in enumerate(alpha, 1))
    return [500_000 + 0.9996 * radius * east, 0.9996 * radius * north]


def train_stops():
    """Stasjonene tog stopper på i Enturs rutedata: navn og sted på kartet."""

    def rows(name):
        with open(ENTUR / name, encoding="utf-8", newline="") as file:
            yield from csv.DictReader(file)

    routes = {row["route_id"] for row in rows("routes.txt") if row["route_type"] == RAIL}
    trips = {row["trip_id"] for row in rows("trips.txt") if row["route_id"] in routes}
    stops = {row["stop_id"]: row for row in rows("stops.txt")}
    # Filen er på nesten én gigabyte, så den leses linje for linje uten csv.
    # Turen og plattformen er de to første feltene, og ingen av dem har komma.
    called = set()
    with open(ENTUR / "stop_times.txt", encoding="utf-8") as file:
        if not file.readline().startswith("trip_id,stop_id,"):
            sys.exit("stop_times.txt har fått en annen rekkefølge på feltene")
        for line in file:
            trip, stop, _ = line.split(",", 2)
            if trip in trips:
                called.add(stop)
    # Buss for tog står på togrutene, men stopper ved en bussholdeplass.
    stations = {}
    for stop in called:
        quay = stops[stop]
        parent = stops.get(quay["parent_station"])
        if quay["vehicle_type"] == RAIL and parent:
            stations[parent["stop_id"]] = {
                "name": parent["stop_name"],
                "at": utm33(float(parent["stop_lon"]), float(parent["stop_lat"])),
            }
    return sorted(stations.values(), key=lambda station: station["name"])


def segment_distance(p, a, b):
    dx, dy = b[0] - a[0], b[1] - a[1]
    length = dx * dx + dy * dy
    t = 0.0 if length == 0 else max(0.0, min(1.0, ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / length))
    return math.hypot(p[0] - a[0] - t * dx, p[1] - a[1] - t * dy)


class Lines:
    """Sporene i drift, samlet per bane."""

    def __init__(self, links, part_of):
        # Banene har en kode uten understrek, som DOVB. Korte forbindelsesspor
        # har koden til banen de går fra og banen de går til, som DOVB_RAUB,
        # og regnes til banen de fører til. Sidespor og terminaler har en
        # annen ending og er ikke med. `part_of` sier hvilken bane et spor
        # hører til når koden ikke gjør det.
        self.names = {}
        for link in links:
            properties = link["properties"]
            if "_" not in properties["banekortnavn"]:
                self.names[properties["banekortnavn"]] = properties["banenavn"]
        self.part_of = {short: self.by_name(name) for short, name in part_of.items()}
        shorts = {link["properties"]["banekortnavn"] for link in links}
        for short in self.part_of:
            if short not in shorts:
                sys.exit(f"baner.json har sporet {short}, som ikke finnes")
        self.parts = []
        # Lengden av sporet Bane NOR fører under navnet til banen, i meter.
        self.length = dict.fromkeys(self.names, 0.0)
        for link in links:
            short = link["properties"]["banekortnavn"]
            code = self.code(short)
            if code is None:
                continue
            for line in link["geometry"]["coordinates"]:
                points = [(point[0], point[1]) for point in line]
                xs, ys = [x for x, _ in points], [y for _, y in points]
                self.parts.append((code, (min(xs), min(ys), max(xs), max(ys)), points))
                if short == code:
                    self.length[code] += sum(math.dist(a, b) for a, b in zip(points, points[1:]))

    def code(self, short):
        """Koden til banen et spor hører til, eller `None` for sidespor."""
        if short in self.part_of:
            return self.part_of[short]
        code = short.split("_")[-1]
        return code if code in self.names else None

    def home(self, short):
        """Koden til banen en stasjon hører til. En stasjon på et sidespor
        hører til banen sidesporet går fra."""
        return self.code(short) or self.code(short.split("_")[0])

    def by_name(self, name):
        for code, line in self.names.items():
            if line == name:
                return code
        sys.exit(f"baner.json nevner {name}, som ikke er en bane i drift")

    def distances(self, at, reach):
        """Avstanden fra `at` til hver bane som går nærmere enn `reach`."""
        found = {}
        for code, box, points in self.parts:
            if not (box[0] - reach <= at[0] <= box[2] + reach and box[1] - reach <= at[1] <= box[3] + reach):
                continue
            away = min(segment_distance(at, a, b) for a, b in zip(points, points[1:]))
            if away <= min(reach, found.get(code, reach)):
                found[code] = away
        return found


def bridged(links, lines, asked):
    """Strekene til hver bane i `asked`, med hullene skjøtt.

    Bane NOR fører hvert spor under én bane. Der to baner deler spor, eller
    hovedsporet går gjennom et kryssingsspor med egen kode, får den ene et
    hull. Hullet fylles med den korteste veien langs sporene i hele nettet
    mellom de to bitene. Noen få steder mangler kilden noen meter spor, og
    der blir hullet stående.
    """
    # Hvert punkt på hvert spor er et kryss i et nett, og to spor møtes der
    # de har samme punkt. Et spor som ender inntil et annet, møter det der.
    tracks = []
    for link in links:
        short = link["properties"]["banekortnavn"]
        for line in link["geometry"]["coordinates"]:
            tracks.append((short, [(point[0], point[1]) for point in line]))
    ids = {}
    place = []
    nodes = []
    for _, points in tracks:
        row = []
        for point in points:
            key = (round(point[0], 1), round(point[1], 1))
            if key not in ids:
                ids[key] = len(place)
                place.append(point)
            row.append(ids[key])
        nodes.append(row)
    around = [[] for _ in place]
    for row in nodes:
        for a, b in zip(row, row[1:]):
            step = math.dist(place[a], place[b])
            around[a].append((b, step))
            around[b].append((a, step))
    cells = {}
    for index, (x, y) in enumerate(place):
        cells.setdefault((int(x // JOINED), int(y // JOINED)), []).append(index)
    # Endene, og punktene på andre spor som ligger inntil dem.
    beside = {}
    for row in nodes:
        for end in (row[0], row[-1]):
            x, y = place[end]
            cx, cy = int(x // JOINED), int(y // JOINED)
            for dx in (-1, 0, 1):
                for dy in (-1, 0, 1):
                    for other in cells.get((cx + dx, cy + dy), []):
                        step = math.dist(place[other], (x, y))
                        if other != end and step <= JOINED:
                            beside.setdefault(end, set()).add(other)
                            around[end].append((other, step))
                            around[other].append((end, step))

    result = {}
    for code in asked:
        rows = [row for (short, _), row in zip(tracks, nodes) if lines.code(short) == code]
        # Bitene banen består av: sporene som henger sammen. Hullene som blir
        # stående, regnes som skjøtt.
        piece = {node: node for row in rows for node in row}

        def root(node):
            while piece[node] != node:
                piece[node] = piece[piece[node]]
                node = piece[node]
            return node

        def join(a, b):
            piece[root(a)] = root(b)

        for row in rows:
            for node in row[1:]:
                join(row[0], node)
        for end, others in beside.items():
            for other in others:
                if end in piece and other in piece:
                    join(end, other)
        ends = {row[i] for row in rows for i in (0, -1)}
        while True:
            pieces = {}
            for node in piece:
                pieces.setdefault(root(node), []).append(node)
            if len(pieces) == 1:
                break
            # Den korteste veien fra den minste biten til en annen bit.
            start = set(min(pieces.values(), key=len))
            best = dict.fromkeys(start, 0.0)
            came = {}
            queue = [(0.0, node) for node in start]
            heapq.heapify(queue)
            reached = None
            while queue:
                far, node = heapq.heappop(queue)
                if far > best.get(node, math.inf) or far > BRIDGE:
                    continue
                if node in piece and node not in start:
                    reached = node
                    break
                for other, step in around[node]:
                    if far + step < best.get(other, math.inf):
                        best[other] = far + step
                        came[other] = node
                        heapq.heappush(queue, (far + step, other))
            name = lines.names[code]
            if reached is None:
                gap, a, b = min(
                    (math.dist(place[a], place[b]), a, b) for a in ends & start for b in ends - start
                )
                if gap > HOLE:
                    sys.exit(f"{name} har en bit som ligger {gap:.0f} m fra resten, uten spor mellom")
                print(f"  {name} har et hull på {gap:.0f} m i kilden")
                join(a, b)
                continue
            path = [reached]
            while path[-1] in came:
                path.append(came[path[-1]])
            print(f"  {name} skjøtes med {best[reached]:.0f} m spor fra andre baner")
            for node in path:
                piece.setdefault(node, node)
                join(node, reached)
            rows.append(path)
        result[code] = [[place[node] for node in row] for row in rows]
    return result


def main():
    rules = json.loads(Path("data/datasets/baner.json").read_text())
    nodes = json.loads((WORK / "bane-stasjoner.geojson").read_text())["features"]
    links = json.loads((WORK / "bane-lenker.geojson").read_text())["features"]
    towns = json.loads((WORK / "norge-byer.geojson").read_text())["features"]
    lines = Lines(links, rules["part_of"])
    parallel = {lines.by_name(name) for name in rules["parallel"]}

    # Omregningen til kartets koordinater skal treffe Bane NORs egne.
    for node in nodes:
        properties = node["properties"]
        if math.dist(utm33(properties["lon"], properties["lat"]), node["geometry"]["coordinates"][:2]) > 1:
            sys.exit(f"utm33 bommer på {properties['stasjonsnavn']}")

    # Hver stasjon i rutedataene er den nærmeste hos Bane NOR med samme navn.
    # En holdeplass som er lagt ned og åpnet igjen, står to ganger i
    # nettverket, så de åpne prøves først.
    nodes.sort(key=lambda node: node["properties"]["gyldigtil"] is not None)
    stations = {}
    silent = {
        node["properties"]["stasjonsnavn"]
        for node in nodes
        if node["properties"]["gyldigtil"] is None and node["properties"]["baneformal"] in ("P", "B")
    }
    for stop in train_stops():
        name = public(stop["name"])
        known = [name, *rules["same"].get(name, [])]
        near = [
            node
            for node in nodes
            if math.dist(stop["at"], node["geometry"]["coordinates"][:2]) <= SAME_STATION
            and any(slug(node["properties"]["stasjonsnavn"]) == slug(other) for other in known)
        ]
        if near:
            properties = near[0]["properties"]
            station = {
                "name": name,
                # Navnet hos Bane NOR godtas også som svar når det er et annet.
                "alt": [properties["stasjonsnavn"]] if slug(properties["stasjonsnavn"]) != slug(name) else [],
                "at": near[0]["geometry"]["coordinates"][:2],
                "codes": [lines.home(properties["banekortnavn"])],
            }
            silent.discard(properties["stasjonsnavn"])
        elif name in rules["new"]:
            # Åpnet etter at Bane NOR laget nettverket.
            station = {"name": name, "alt": [], "at": stop["at"], "codes": []}
        elif lines.distances(stop["at"], IN_NORWAY):
            sys.exit(f"{stop['name']} har tog, men Bane NOR har ingen stasjon med det navnet der")
        else:
            continue  # i utlandet
        if name in stations:
            sys.exit(f"to stasjoner i rutedataene heter {name}")
        stations[name] = station
    for name in rules["new"]:
        if name not in stations:
            sys.exit(f"baner.json har den nye stasjonen {name}, som ikke står i rutedataene")
    # Baner med tog som ikke står i rutedataene.
    for name in rules["include"]:
        node = next((node for node in nodes if node["properties"]["stasjonsnavn"] == name), None)
        if node is None or name not in silent:
            sys.exit(f"baner.json tar med {name}, som ikke er en åpen stasjon uten tog hos Bane NOR")
        stations[name] = {
            "name": name,
            "alt": [],
            "at": node["geometry"]["coordinates"][:2],
            "codes": [lines.home(node["properties"]["banekortnavn"])],
        }
        silent.discard(name)

    # Banene hver stasjon ligger på. Banen Bane NOR fører stasjonen under
    # står først.
    for key in ("also", "only"):
        for name in rules[key]:
            if name not in stations:
                sys.exit(f"baner.json har {name} under {key}, som ikke er en stasjon")
    for name, station in stations.items():
        near = lines.distances(station["at"], BEGINS_NEAR)
        codes = [code for code in station["codes"] if code is not None]
        codes += sorted(code for code, away in near.items() if away <= ON_LINE and code not in parallel)
        codes += [lines.by_name(line) for line in rules["also"].get(name, [])]
        if name in rules["only"]:
            codes = [lines.by_name(line) for line in rules["only"][name]]
        station["codes"] = list(dict.fromkeys(codes))
        if not station["codes"]:
            sys.exit(f"{name} ligger ikke på noen bane")
        for code in station["codes"]:
            if code not in near:
                sys.exit(f"{name} ligger mer enn {BEGINS_NEAR} m fra {lines.names[code]}")
        station["code"] = slug(name)
    if len({station["code"] for station in stations.values()}) != len(stations):
        sys.exit("to stasjoner får samme kode")

    # Knutepunkter: stasjoner der baner møtes, stasjonen i hver by, og noen
    # få fra en liste.
    hubs = {}
    for name, station in stations.items():
        if len(set(station["codes"]) - parallel) >= 2:
            hubs[name] = "møte"
    for town in towns:
        at = town["geometry"]["coordinates"]
        name = min(stations, key=lambda name: math.dist(stations[name]["at"], at))
        if math.dist(stations[name]["at"], at) <= IN_TOWN:
            hubs.setdefault(name, "by")
    for name in rules["hubs"]:
        if name not in stations:
            sys.exit(f"baner.json har knutepunktet {name}, som ikke er en stasjon")
        if name in hubs:
            sys.exit(f"baner.json har knutepunktet {name}, som alt er med som {hubs[name]}")
        hubs[name] = "liste"

    features = [
        {
            "type": "Feature",
            "geometry": {"type": "Point", "coordinates": station["at"]},
            "properties": {
                "code": station["code"],
                "name_nb": name,
                "name_en": name,
                "alt": "|".join(station["alt"] + rules["alt"].get(name, [])),
                "theme": "knutepunkt" if name in hubs else "",
                "lines": [lines.names[code] for code in station["codes"]],
            },
        }
        for name, station in sorted(stations.items())
    ]
    path = WORK / "norge-stasjoner.geojson"
    path.write_text(json.dumps({"type": "FeatureCollection", "features": features}, ensure_ascii=False) + "\n")

    per_line = {}
    for feature in features:
        for line in feature["properties"]["lines"]:
            per_line.setdefault(line, []).append(feature["properties"]["name_nb"])
    print(f"{path}: {len(stations)} stasjoner, {len(hubs)} knutepunkter, {len(per_line)} baner")

    # Banene det spørres om: dem togene stopper langs. En bane som følger en
    # eldre bane, kan ikke skilles fra den på kartet og er ikke med. Strekene
    # er alle sporene til banen, slik de står i kilden, med hullene skjøtt.
    # `build.sh` slår dem sammen og forenkler dem.
    unasked = {lines.by_name(name) for name in rules["unasked"]}
    asked = {}
    for code, name in lines.names.items():
        long = lines.length[code] >= ASKED_LENGTH
        served = len(per_line.get(name, [])) >= ASKED_STATIONS
        if code in unasked and not (long and served):
            sys.exit(f"baner.json holder {name} utenfor, men den ville ikke vært med uansett")
        if long and served and code not in unasked:
            asked[code] = name
    whole = bridged(links, lines, asked)
    tracks = [
        {
            "type": "Feature",
            "geometry": {"type": "MultiLineString", "coordinates": whole[code]},
            "properties": {
                "code": slug(name),
                "name_nb": name,
                "name_en": name,
                "alt": "|".join(rules["alt"].get(name, [])),
                "length": round(lines.length[code] / 1000, 1),
            },
        }
        for code, name in sorted(asked.items(), key=lambda item: item[1])
    ]
    for name in rules["alt"]:
        if name not in stations and name not in asked.values():
            sys.exit(f"baner.json har andre navn på {name}, som verken er en stasjon eller en bane det spørres om")
    track_path = WORK / "bane-linjer.geojson"
    track_path.write_text(json.dumps({"type": "FeatureCollection", "features": tracks}, ensure_ascii=False) + "\n")

    for line in sorted(lines.names.values()):
        code = lines.by_name(line)
        note = "spørres om" if code in asked else ""
        print(f"  {line:28} {len(per_line.get(line, [])):3} stasjoner {lines.length[code] / 1000:6.1f} km  {note}")
    print(f"{track_path}: {len(tracks)} baner det spørres om")
    for kind in ("møte", "by", "liste"):
        print(f"  knutepunkt ({kind}): {', '.join(sorted(name for name in hubs if hubs[name] == kind))}")
    renamed = sorted(f"{name} ({station['alt'][0]})" for name, station in stations.items() if station["alt"])
    print(f"  annet navn hos Bane NOR ({len(renamed)}): {', '.join(renamed)}")
    print(f"  åpne hos Bane NOR, men uten tog ({len(silent)}): {', '.join(sorted(silent))}")


if __name__ == "__main__":
    main()
