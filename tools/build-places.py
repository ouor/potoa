"""Makes the offline place data of the app: .local/geo/places.json.

    python -I tools/build-places.py [folder of the output]

Sources, downloaded into .local/download/geo when missing:
  * GeoNames (https://www.geonames.org), CC BY 4.0: Korean settlements with their
    provinces and cities, and cities of the world. Changed by us: reduced to coordinates,
    size and Korean names.
  * Natural Earth (https://www.naturalearthdata.com), public domain: borders and Korean
    names of countries and their first level regions, and Korean names of cities. Changed
    by us: simplified, and some names replaced by everyday ones.

Both sources change over time. After a new build, put its size and hash in
crates/assets/assets.json and run the tests of potoa-geo.
"""

import hashlib
import json
import math
import re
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
    "cities5000.zip": GEONAMES + "cities5000.zip",
    "ne_admin0.zip": NATURAL_EARTH + "ne_10m_admin_0_countries.zip",
    "ne_admin1.zip": NATURAL_EARTH + "ne_10m_admin_1_states_provinces.zip",
    "ne_places.zip": NATURAL_EARTH + "ne_10m_populated_places.zip",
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
# Ends that say what kind of region it is, where nobody says that aloud.
REGION_ENDS = re.compile(
    r"( 도시)? 지방 자치제| 지방 행정 구역| 지방 자치 도시| 도시 자치구| 토후국| 지방$"
)
REGION_NAMES = {
    ("US", "뉴욕"): "뉴욕주",
    ("US", "워싱턴"): "워싱턴주",
    ("TW", "타이중 시티"): "타이중시",
    ("CN", "파라셀 아일랜즈"): "파라셀 제도",
    ("ES", "발렌시아도"): "발렌시아",
    ("ES", "그라나다도"): "그라나다",
}
# Photos there are from the city. Its parts have names that nobody would look for.
CITY_STATES = {"SG", "HK", "MO"}

# Names of cities that the sources lack or spell in an unusual way.
CITY_FIXES = {
    "3201047": "두브로브니크",
    "1622846": "우붓",
    "1639002": "꾸따",
    "1640344": "켄다리",
    "3176959": "피렌체",
    "3164603": "베네치아",
    "1860026": "가루이자와",
    "11612342": "유후",
    "3466779": "카스카베우",
    # Paradise, Nevada: nobody knows that most of the Strip is not in Las Vegas.
    "5509952": "라스베이거스",
}
# Well-known places too small for the lists: name, country, latitude, longitude, reach.
SMALL_PLACES = [
    ("할슈타트", "AT", 47.5622, 13.6493, 5),
    ("산토리니", "GR", 36.4072, 25.4567, 12),
    ("미코노스", "GR", 37.4467, 25.3289, 12),
    ("사파", "VN", 22.3364, 103.8438, 12),
    ("보라카이", "PH", 11.9674, 121.9248, 6),
    ("지우펀", "TW", 25.1099, 121.8452, 3),
    ("체르마트", "CH", 46.0207, 7.7491, 10),
    ("그린델발트", "CH", 46.6242, 8.0414, 8),
    ("라우터브루넨", "CH", 46.5935, 7.9091, 6),
    ("괴레메", "TR", 38.6431, 34.8289, 6),
    ("마추픽추", "PE", -13.1631, -72.5450, 5),
    ("시라카와고", "JP", 36.2578, 136.9061, 6),
]

# GeoNames still prefers the old names, and calls Sejong a province without cities.
# Gwangju and Jeollanam-do became one on 2026-07-01.
PROVINCE_NAMES = {
    "06": "강원특별자치도",
    "03": "전북특별자치도",
    "16": "전남광주통합특별시",
    "18": "전남광주통합특별시",
}
SEJONG, INCHEON, DAEGU = "22", "12", "15"
CITY_NAMES = {"彌鄒忽區": "미추홀구", "계양": "계양구"}
# Gunwi moved from Gyeongsangbuk-do to Daegu on 2023-07-01.
MOVED = {("14", "37310"): (DAEGU, "37310")}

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


def incheon(city, latitude, longitude):
    """The districts since 2026-07-01, of which GeoNames has the codes from before."""
    if city == "23020":
        return "제물포구"
    if city == "23010":
        return "영종구" if longitude < 126.58 else "제물포구"
    if city == "23080":
        # The Ara canal runs between them.
        return "검단구" if latitude > 37.573 else "서해구"
    return None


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
            code = MOVED.get((admin1, admin2), (admin1, admin2))
            cities[code] = CITY_NAMES.get(names[place], names[place])
    # Most villages of Sejong, a city since 2012, still have their old province.
    regions = shapefile(folder / "ne_admin1.zip")
    (sejong,) = (rings for row, rings in regions if row["name_ko"] == "세종특별자치시")
    settlements, islands = [], []
    for row in rows:
        place = (float(row[4]), float(row[5]), *MOVED.get((row[10], row[11]), (row[10], row[11])))
        if row[10] not in provinces:
            continue
        if row[10] in ("05", "17") and contains(sejong, place[1], place[0]):
            place = (*place[:2], SEJONG, "")
        if row[6] == "P" or row[7] in ("ADM3", "ADM4"):
            # Some have no code of a city. Others are close enough.
            if place[2] == SEJONG or place[2:] in cities:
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
        name = cities.get((province, city))
        if province == INCHEON:
            name = incheon(city, latitude, longitude) or name
        area = areas.setdefault((provinces[province], name), len(areas))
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


def region_name(country, row):
    name = row["name_ko"]
    if country["code"] in CITY_STATES or name == country["name"]:
        return None
    # The parts of London are regions of their own.
    if country["code"] == "GB" and row["region"] == "Greater London":
        return "런던"
    if country["code"] in ("IT", "PT"):
        name = re.sub(r"[도현]$", "", name)
    name = REGION_NAMES.get((country["code"], name), REGION_ENDS.sub("", name))
    return re.sub(r" 준$", " 준주", name) or None


def city_name(country, name):
    """"교토시" and "교토 시" are "교토", like cities in countries without such ends."""
    ends = r" ?시$" if country in ("CN", "JP", "KP", "TW", "VN") else r" 시$"
    short = re.sub(ends, "", re.sub(r" [정촌구현]$", "", name))
    return short if len(short) > 1 else name


def reach_of(population):
    """How many kilometres from its centre a photo is still "in" a city."""
    return min(3 + math.sqrt(population) / 40, 40)


def distance(a, b):
    """Kilometres between two (latitude, longitude), for short ways."""
    wide = (a[1] - b[1] + 180) % 360 - 180
    return 111.2 * math.hypot(a[0] - b[0], wide * math.cos(math.radians(a[0])))


def cities(folder, regions):
    """Cities outside Korea. Those without a Korean name are kept too: a photo there must
    not get the name of the next city."""
    named, natural = {}, []
    for row, _ in shapefile(folder / "ne_places.zip"):
        named[row["GEONAMESID"].split(".")[0]] = row["NAME_KO"]
        natural.append(row)
    found, known = [], set()
    for row in geonames(folder / "cities5000.zip", "cities5000.txt"):
        place, kind, country = row[0], row[7], row[8]
        # Parts of a city, and what is there no more.
        if country == "KR" or country in CITY_STATES or kind in ("PPLX", "PPLH", "PPLQ", "PPLW"):
            continue
        hangul = [name for name in row[3].split(",") if re.fullmatch(r"[가-힣][가-힣 ·]*", name)]
        # Names with "시" are titles of Wikipedia, others may be old: "청두 시" and "성도".
        hangul.sort(key=lambda name: not name.endswith(" 시"))
        name = CITY_FIXES.get(place) or named.get(place) or next(iter(hangul), None)
        known.add(place)
        at = (float(row[4]), float(row[5]))
        found.append((country, at, reach_of(int(row[14])), name and city_name(country, name)))
    for row in natural:
        country = row["ISO_A2"]
        at = (float(row["LATITUDE"]), float(row["LONGITUDE"]))
        if row["GEONAMESID"].split(".")[0] in known or country == "KR" or country in CITY_STATES:
            continue
        name = city_name(country, row["NAME_KO"])
        if not any(c == country and n == name and distance(at, p) < 20 for c, p, _, n in found):
            found.append((country, at, reach_of(max(0, float(row["POP_MAX"]))), name))
    found += [(country, (lat, lon), reach, name) for name, country, lat, lon, reach in SMALL_PLACES]
    # Suburbs without a Korean name belong to their large neighbour.
    large = [(c, at, reach) for c, at, reach, name in found if name and reach > 8]
    by_country = {}
    for country, at, reach in large:
        by_country.setdefault(country, []).append((at, reach))
    found = [
        (country, at, reach, name)
        for country, at, reach, name in found
        if name
        or not any(
            wider > reach and abs(at[0] - centre[0]) < 0.2 and distance(at, centre) < wider / 2
            for centre, wider in by_country.get(country, [])
        )
    ]
    parts = {}
    for index, region in enumerate(regions):
        for ring in region["corners"]:
            ys, xs = [y for _, y in ring], [x for x, _ in ring]
            box = (min(ys), max(ys), min(xs), max(xs))
            parts.setdefault(region["country"], {}).setdefault(index, []).append((box, ring))
    names, points, homeless = {}, [], 0
    for country, at, reach, name in found:
        region = region_at(at, parts.get(country, {}))
        if region is None:
            homeless += 1
            continue
        # "파리 파리" and "도쿄도 도쿄" say nothing more.
        around = regions[region]["name"]
        if name and around and re.fullmatch(re.escape(name) + r"( ?(시|도|직할시|특별시))?", around):
            name = None
        number = names.setdefault(name, len(names)) if name else -1
        points.append((round(at[0] * SCALE), round(at[1] * SCALE), region, round(reach * 10), number))
    points = sorted(set(points))
    print("cities", len(points), "names", len(names), "without a region", homeless)
    return {"names": list(names), "points": [number for point in points for number in point]}


def region_at(at, parts):
    """The region around a city, or the nearest one of its country for those on the shore."""
    latitude, longitude = at
    for index, rings in parts.items():
        close = [
            ring
            for (south, north, west, east), ring in rings
            if south <= latitude <= north and west <= longitude <= east
        ]
        if close and contains(close, longitude, latitude):
            return index
    corners = (
        (distance(at, (y, x)), index)
        for index, rings in parts.items()
        for (south, north, west, east), ring in rings
        if south - 0.5 <= latitude <= north + 0.5 and west - 0.5 <= longitude <= east + 0.5
        for x, y in ring
    )
    km, index = min(corners, default=(math.inf, None))
    return index if km < 30 else None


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
        rings = [simplify(ring) for ring in rings]
        regions.append(
            {
                "country": country["code"],
                "country_name": country["name"],
                # A country without parts, like Singapore, is its own region.
                "name": region_name(country, row),
                "rings": [packed(ring) for ring in rings],
                "corners": rings,
            }
        )
    print("regions", len(regions), "corners", sum(len(r) // 2 for x in regions for r in x["rings"]))
    found = cities(folder, regions)
    for region in regions:
        del region["corners"]
    return regions, found


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    sources = ROOT / ".local" / "download" / "geo"
    target = Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / ".local" / "geo"
    download(sources)
    regions, found = world(sources)
    data = {"korea": korea(sources), "world": regions, "cities": found}
    target.mkdir(parents=True, exist_ok=True)
    text = json.dumps(data, ensure_ascii=False, separators=(",", ":"))
    (target / "places.json").write_text(text, encoding="utf-8", newline="\n")
    done = (target / "places.json").read_bytes()
    print("places.json", len(done), hashlib.sha256(done).hexdigest())


main()
