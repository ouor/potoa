"""How often faces of different children end in one group, and how to avoid it.

  python child_faces.py photos <coco annotations_trainval2017.zip> <out_dir>
  python child_faces.py measure <coco_dir> <lfw_dir> <yunet.onnx> <sface.onnx>

`photos` downloads 600 photos of children from COCO train2017 whose licence allows
redistribution. `measure` chooses on one half and checks on the other; it prints the average
child (`CHILDHOOD` in crates/core/src/faces.rs) and aggregate numbers only.

Nearly every COCO photo shows other people, so two faces in one group are a mistake. Photos
that were uploaded to Flickr close together can show the same child: those pairs are not
judged. LFW (adults) tells whether photos of one person still find each other.
"""
import json
import random
import re
import sys
import zipfile
import zlib
from collections import Counter, defaultdict
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import numpy as np

CHILD = re.compile(r"\b(child|children|kid|kids|boy|boys|girl|girls|baby|babies|toddler|toddlers|infant)\b", re.I)
CLOSE_UPLOADS = 2_000_000
# Seen by eye in the photos that `photos` chooses: numbers of the found faces in order.
ADULTS = {17, 20, 26, 27, 30, 38, 43, 44, 52, 58, 69, 72, 75, 76, 89, 97, 112, 117, 124, 128, 136, 154, 166, 170, 180,
          184, 186, 191, 199, 237, 252, 253, 269, 271, 279, 292, 301, 304, 308, 309, 315, 322, 327, 329, 331, 342, 344,
          362, 369, 371, 373, 374, 382, 389, 397, 398, 405, 406, 428, 431, 433, 440, 468, 471, 473, 488, 490, 495, 497,
          498, 528, 551, 573, 576, 578, 584, 601, 604, 607, 609, 619, 623, 629, 654, 671, 689, 738, 791, 794, 797, 800,
          808, 810, 817, 821, 834, 836, 847, 848, 849, 871, 887, 888, 909}
NO_FACES = {93, 165, 215, 296, 312, 380, 448, 543, 630, 658, 687, 875}


def photos(annotations, out):
    import urllib.request
    out.mkdir(parents=True, exist_ok=True)
    archive = zipfile.ZipFile(annotations)
    captions = json.load(archive.open("annotations/captions_train2017.json"))
    # 4: BY, 5: BY-SA, 7: no known restrictions, 8: US government work
    images = {i["id"]: i for i in captions["images"] if i["license"] in (4, 5, 7, 8)}
    votes = Counter(a["image_id"] for a in captions["annotations"] if a["image_id"] in images and CHILD.search(a["caption"]))
    eyes = defaultdict(float)
    for a in json.load(archive.open("annotations/person_keypoints_train2017.json"))["annotations"]:
        k = a["keypoints"]
        if votes[a["image_id"]] >= 4 and all(k[3 * i + 2] == 2 for i in (0, 1, 2)):
            eyes[a["image_id"]] = max(eyes[a["image_id"]], np.hypot(k[3] - k[6], k[4] - k[7]))
    chosen = sorted(i for i, apart in eyes.items() if apart >= 18)
    random.Random(11).shuffle(chosen)

    def fetch(i):
        image = images[i]
        dest = out / image["file_name"]
        if not dest.exists():
            part = dest.with_suffix(".part")
            urllib.request.urlretrieve(f"http://images.cocodataset.org/train2017/{image['file_name']}", part)
            part.replace(dest)
        return {"file": image["file_name"], "source": image["flickr_url"], "license": image["license"]}

    with ThreadPoolExecutor(8) as pool:
        rows = list(pool.map(fetch, chosen[:600]))
    (out / "credits.json").write_text(json.dumps(rows, indent=1), "utf-8")


def unit(x):
    return x / np.linalg.norm(x, axis=1, keepdims=True)


def look(files, yunet, sface, only_middle):
    """Vectors, photo numbers and numbers among all faces of 24 px or more, for faces the app would keep."""
    import cv2
    detector = cv2.FaceDetectorYN.create(str(yunet), "", (320, 320), 0.6, 0.3, 200)
    recognizer = cv2.FaceRecognizerSF.create(str(sface), "")
    vectors, photo, number, count = [], [], [], 0
    for n, file in enumerate(files):
        image = cv2.imdecode(np.fromfile(file, np.uint8), cv2.IMREAD_COLOR)
        height, width = image.shape[:2]
        detector.setInputSize((width, height))
        found = detector.detect(image)[1]
        found = [r for r in found if min(r[2], r[3]) >= 24] if found is not None else []
        if only_middle and found:
            found = [min(found, key=lambda r: np.hypot(r[0] + r[2] / 2 - width / 2, r[1] + r[3] / 2 - height / 2))]
        for row in found:
            if min(row[2], row[3]) >= 32 and row[14] >= 0.7:
                vectors.append(recognizer.feature(recognizer.alignCrop(image, row)).ravel())
                photo.append(n)
                number.append(count)
            count += 1
    return unit(np.stack(vectors)), np.array(photo), np.array(number)


def group(vectors, photo, join):
    """Average linkage that never joins two faces of one photo."""
    s = (vectors @ vectors.T).astype(float)
    s[photo[:, None] == photo[None]] = -9
    size, label = np.ones(len(s)), np.arange(len(s))
    while True:
        i, j = np.unravel_index(s.argmax(), s.shape)
        if s[i, j] < join:
            return label
        never = (s[i] <= -8) | (s[j] <= -8)
        row = (s[i] * size[i] + s[j] * size[j]) / (size[i] + size[j])
        row[never] = -9
        s[i], s[:, i], s[j], s[:, j] = row, row, -9, -9
        size[i] += size[j]
        label[label == j] = i


def measure(coco, lfw, yunet, sface):
    files = sorted(coco.glob("*.jpg"))
    source = {r["file"]: int(re.search(r"/(\d+)_", r["source"])[1]) for r in json.loads((coco / "credits.json").read_text("utf-8"))}
    vectors, photo, number = look(files, yunet, sface, False)
    upload = np.array([source[files[p].name] for p in photo])
    child = ~np.isin(number, list(ADULTS | NO_FACES))
    # Uploads of one time stay in one half.
    half = np.array([zlib.crc32(str(u // 20_000_000).encode()) & 1 for u in upload])

    folders = [d for d in sorted(lfw.iterdir()) if d.is_dir() and len(list(d.glob("*.jpg"))) >= 4]
    folders = folders[::max(1, len(folders) // 200)][:200]
    adults = [(f, d.name) for d in folders for f in sorted(d.glob("*.jpg"))[:8]]
    adult_vectors, adult_photo, _ = look([f for f, _ in adults], yunet, sface, True)
    name = np.array([adults[p][1] for p in adult_photo])
    adult_half = np.array([zlib.crc32(f"lfw/{n}".encode()) & 1 for n in name])

    average = vectors[child & (half == 0)].mean(0)
    print("average child", json.dumps([round(float(v), 4) for v in average]))
    for part in (0, 1):
        a, b = half == part, adult_half == part
        both = np.concatenate([vectors[a], adult_vectors[b]])
        places = np.concatenate([photo[a], adult_photo[b] + len(files)])
        for corrected in (False, True):
            x = unit(both - average) if corrected else both
            for join in (0.40, 0.45, 0.50, 0.55, 0.60):
                label = group(x, places, join)
                wrong, children = 0, label[:a.sum()]
                for g in np.unique(children):
                    members = np.where(children == g)[0]
                    people = []  # one upload time for each different child
                    for m in members:
                        known = [p for p in people if abs(p - upload[a][m]) < CLOSE_UPLOADS]
                        people.append(known[0] if known else upload[a][m])
                    main = Counter(people).most_common(1)[0][0]
                    wrong += sum(p != main and child[a][m] for p, m in zip(people, members))
                grown, who = label[a.sum():], name[b]
                same = np.triu(who[:, None] == who[None], 1)
                recall = (same & (grown[:, None] == grown[None])).sum() / same.sum()
                print(json.dumps({"half": ["choose", "check"][part], "corrected": corrected, "join": join,
                                  "children": int(child[a].sum()), "wrongly_joined": int(wrong),
                                  "adult_pair_recall": round(float(recall), 3)}))


if __name__ == "__main__":
    {"photos": photos, "measure": measure}[sys.argv[1]](*map(Path, sys.argv[2:]))
