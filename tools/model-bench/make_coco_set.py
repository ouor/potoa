"""Build a small labelled photo set from COCO val2017 (only photos whose licence allows redistribution).

  python make_coco_set.py <instances_val2017.json> <out_dir>
"""
import json
import random
import sys
import urllib.request
from collections import defaultdict
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ann_file, out_dir = Path(sys.argv[1]), Path(sys.argv[2])
out_dir.mkdir(parents=True, exist_ok=True)
data = json.loads(ann_file.read_text("utf-8"))
# 4: BY, 5: BY-SA, 7: no known restrictions, 8: US government work
images = {i["id"]: i for i in data["images"] if i["license"] in (4, 5, 7, 8)}
cats = {c["id"]: c for c in data["categories"]}
seen, crowded = defaultdict(list), set()
for a in data["annotations"]:
    if a["image_id"] in images:
        seen[a["image_id"]].append(cats[a["category_id"]])
        if a["iscrowd"]:
            crowded.add(a["image_id"])

labels = {}
for i, im in images.items():
    if i in crowded:
        continue
    people = sum(c["name"] == "person" for c in seen[i])
    labels[i] = {"people": ["0", "1", "2"][people] if people < 3 else "many",
                 "food": any(c["supercategory"] == "food" for c in seen[i]),
                 "pet": any(c["name"] in ("cat", "dog") for c in seen[i])}

rng = random.Random(7)
chosen: set[int] = set()


def take(test, n):
    pool = sorted(i for i, t in labels.items() if i not in chosen and test(t))
    chosen.update(rng.sample(pool, min(n, len(pool))))


for p in ("0", "1", "2", "many"):
    take(lambda t: t["people"] == p and not t["food"] and not t["pet"], 45)
take(lambda t: t["food"], 60)
take(lambda t: t["pet"], 60)

order = sorted(chosen)
rng.shuffle(order)


def fetch(i):
    im = images[i]
    dest = out_dir / im["file_name"]
    if not dest.exists():
        # Download under another name first, so an interrupted run never leaves a cut-off photo behind.
        part = dest.with_suffix(".part")
        urllib.request.urlretrieve(f"http://images.cocodataset.org/val2017/{im['file_name']}", part)
        part.replace(dest)


with ThreadPoolExecutor(24) as ex:
    list(ex.map(fetch, order))
(out_dir / "labels.json").write_text(json.dumps({images[i]["file_name"]: labels[i] for i in order}), "utf-8")
credits = [{"file": images[i]["file_name"], "source": images[i]["flickr_url"], "license": images[i]["license"]}
           for i in order]
(out_dir / "credits.json").write_text(json.dumps(credits, indent=1), "utf-8")
print(len(order), "photos")
