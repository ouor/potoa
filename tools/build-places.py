"""Makes the offline place data of the app: .local/geo/places.json.

    python -I tools/build-places.py [folder of the output]

Sources, downloaded into .local/download/geo when missing:
  * GeoNames (https://www.geonames.org), CC BY 4.0: Korean settlements with their
    provinces and cities. Changed by us: reduced to coordinates and Korean names.
  * Natural Earth (https://www.naturalearthdata.com), public domain: borders and Korean
    names of countries and their first level regions. Changed by us: simplified.

Both sources change over time. After a new build, put its size and hash in
crates/assets/assets.json and run the tests of potoa-geo.
"""

import hashlib
import json
import struct
import sys
import urllib.request
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
GEONAMES = "https://download.geonames.org/export/dump/"
NATURAL_EARTH = "https://naciscdn.org/naturalearth/10m/cultural/"
SOURCES = {
    "KR.zip": GEONAMES + "KR.zip",
    "alt-KR.zip": GEONAMES + "alternatenames/KR.zip",
    "ne_admin0.zip": NATURAL_EARTH + "ne_10m_admin_0_countries.zip",
    "ne_admin1.zip": NATURAL_EARTH + "ne_10m_admin_1_states_provinces.zip",
}

# Everyday names instead of the formal ones of Natural Earth.
COUNTRY_NAMES = {
    "CHN": "중국",
    "PRK": "북한",
    "TWN": "대만",
    "TUR": "튀르키예",
    "AUS": "호주",
    "ZAF": "남아프리카공화국",
}
# GeoNames still prefers the old names, and calls Sejong a province without cities.
PROVINCE_NAMES = {"06": "강원특별자치도", "03": "전북특별자치도"}
SEJONG = "22"
CITY_NAMES = {"彌鄒忽區": "미추홀구", "계양": "계양구"}

# Coordinates are stored as whole ten-thousandths of a degree, about 11 metres.
SCALE = 10_000
# Borders may move by this much, about 200 metres.
TOLERANCE = 0.002


def download(folder):
    folder.mkdir(parents=True, exist_ok=True)
    for name, url in SOURCES.items():
        target = folder / name
        if not target.exists():
            print("download", url)
            with urllib.request.urlopen(url) as answer:
                target.write_bytes(answer.read())
        print(name, hashlib.sha256(target.read_bytes()).hexdigest())


def geonames(path, member):
    text = zipfile.ZipFile(path).read(member).decode("utf-8")
    return [line.split("\t") for line in text.split("\n") if line]


def korean_names(path):
    """GeoNames id to its Korean name: the preferred one, else the longest current one."""
    best = {}
    for row in geonames(path, "KR.txt"):
        _, place, language, name, preferred, short, colloquial, historic = (row + [""] * 8)[:8]
        if language != "ko" or historic == "1" or colloquial == "1":
            continue
        rank = (preferred == "1", short != "1", len(name))
        if place not in best or rank > best[place][0]:
            best[place] = (rank, name)
    return {place: name for place, (_, name) in best.items()}


def contains(rings, longitude, latitude):
    inside = False
    for ring in rings:
        for (ax, ay), (bx, by) in zip(ring, ring[1:]):
            if (ay > latitude) != (by > latitude):
                inside ^= longitude < (bx - ax) * (latitude - ay) / (by - ay) + ax
    return inside


def korea(folder):
    rows = geonames(folder / "KR.zip", "KR.txt")
    names = korean_names(folder / "alt-KR.zip")
    provinces, cities = {}, {}
    for row in rows:
        place, kind, admin1, admin2 = row[0], row[7], row[10], row[11]
        if kind == "ADM1":
            provinces[admin1] = PROVINCE_NAMES.get(admin1) or names[place]
        elif kind == "ADM2" and place in names:
            cities[admin1, admin2] = CITY_NAMES.get(names[place], names[place])
    # Most villages of Sejong, a city since 2012, still have their old province.
    regions = shapefile(folder / "ne_admin1.zip")
    (sejong,) = (rings for row, rings in regions if row["name_ko"] == "세종특별자치시")
    settlements, islands = [], []
    for row in rows:
        place = (float(row[4]), float(row[5]), row[10], row[11])
        if row[10] not in provinces:
            continue
        if row[10] in ("05", "17") and contains(sejong, place[1], place[0]):
            place = (*place[:2], SEJONG, "")
        if row[6] == "P" or row[7] in ("ADM3", "ADM4"):
            settlements.append(place)
        elif row[7] in ("ISL", "ISLS"):
            islands.append(place)
    # Islands have no city code: they belong to the nearest settlement of their province.
    # Without them Dokdo would be nowhere.
    for latitude, longitude, province, _ in islands:
        near = min(
            (place for place in settlements if place[2] == province),
            key=lambda place: (place[0] - latitude) ** 2 + ((place[1] - longitude) * 0.8) ** 2,
        )
        settlements.append((latitude, longitude, province, near[3]))
    areas, points = {}, []
    for latitude, longitude, province, city in settlements:
        area = areas.setdefault((provinces[province], cities.get((province, city))), len(areas))
        points.append((round(latitude * SCALE), round(longitude * SCALE), area))
    points = sorted(set(points))
    print("provinces", len(provinces), "cities", len(cities), "points", len(points))
    return {
        "areas": [{"region": region, "city": city} for region, city in areas],
        "points": [number for point in points for number in point],
    }


def attributes(data):
    """The rows of a .dbf table."""
    count, header, length = struct.unpack("<IHH", data[4:12])
    fields, at = [], 32
    while data[at] != 0x0D:
        fields.append((data[at : at + 11].split(b"\0")[0].decode(), data[at + 16]))
        at += 32
    for index in range(count):
        at, row = header + index * length + 1, {}
        for name, size in fields:
            row[name] = data[at : at + size].decode("utf-8").strip(" \0")
            at += size
        yield row


def polygons(data):
    """The rings of every record of a .shp file, as lists of (longitude, latitude)."""
    at = 100
    while at < len(data):
        (words,) = struct.unpack(">4xI", data[at : at + 8])
        record = data[at + 8 : at + 8 + words * 2]
        at += 8 + words * 2
        rings = []
        if struct.unpack("<I", record[:4])[0] == 5:
            parts, count = struct.unpack("<II", record[36:44])
            starts = [*struct.unpack(f"<{parts}I", record[44 : 44 + 4 * parts]), count]
            numbers = struct.unpack_from(f"<{2 * count}d", record, 44 + 4 * parts)
            points = list(zip(numbers[::2], numbers[1::2]))
            rings = [points[a:b] for a, b in zip(starts, starts[1:])]
        yield rings


def simplify(ring):
    """Douglas-Peucker. Keeps tiny islands: a ring never gets below a triangle."""
    middle = len(ring) // 2
    keep = {0, middle // 2, middle, len(ring) - 1}
    open_parts = [(0, middle), (middle, len(ring) - 1)]
    while open_parts:
        first, last = open_parts.pop()
        (ax, ay), (bx, by) = ring[first], ring[last]
        dx, dy = bx - ax, by - ay
        length = dx * dx + dy * dy
        worst, worst_at = 0.0, None
        for index in range(first + 1, last):
            px, py = ring[index][0] - ax, ring[index][1] - ay
            t = max(0.0, min(1.0, (px * dx + py * dy) / length)) if length else 0.0
            distance = (px - t * dx) ** 2 + (py - t * dy) ** 2
            if distance > worst:
                worst, worst_at = distance, index
        if worst_at is not None and worst > TOLERANCE**2:
            keep.add(worst_at)
            open_parts += [(first, worst_at), (worst_at, last)]
    return [ring[index] for index in sorted(keep)]


def shapefile(path):
    archive = zipfile.ZipFile(path)
    member = {Path(name).suffix: name for name in archive.namelist()}
    table = attributes(archive.read(member[".dbf"]))
    return list(zip(table, polygons(archive.read(member[".shp"]))))


def packed(ring):
    """Differences to the point before, latitude first: small numbers, small file."""
    numbers, before = [], (0, 0)
    for longitude, latitude in ring:
        point = (round(latitude * SCALE), round(longitude * SCALE))
        numbers += [point[0] - before[0], point[1] - before[1]]
        before = point
    return numbers


def world(folder):
    countries = {}
    for row, _ in shapefile(folder / "ne_admin0.zip"):
        code = row["ISO_A2_EH"]
        countries[row["ADM0_A3"]] = {
            "code": code if len(code) == 2 else row["ADM0_A3"],
            "name": COUNTRY_NAMES.get(row["ADM0_A3"], row["NAME_KO"]),
        }
    regions = []
    for row, rings in shapefile(folder / "ne_admin1.zip"):
        country = countries.get(row["adm0_a3"])
        if country is None or not rings:
            print("left out:", row["adm0_a3"], row["name"])
            continue
        name = row["name_ko"]
        regions.append(
            {
                "country": country["code"],
                "country_name": country["name"],
                # A country without parts, like Singapore, is its own region.
                "name": name if name and name != country["name"] else None,
                "rings": [packed(simplify(ring)) for ring in rings],
            }
        )
    print("regions", len(regions), "corners", sum(len(r) // 2 for x in regions for r in x["rings"]))
    return regions


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    sources = ROOT / ".local" / "download" / "geo"
    target = Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / ".local" / "geo"
    download(sources)
    data = {"korea": korea(sources), "world": world(sources)}
    target.mkdir(parents=True, exist_ok=True)
    text = json.dumps(data, ensure_ascii=False, separators=(",", ":"))
    (target / "places.json").write_text(text, encoding="utf-8", newline="\n")
    done = (target / "places.json").read_bytes()
    print("places.json", len(done), hashlib.sha256(done).hexdigest())


main()
