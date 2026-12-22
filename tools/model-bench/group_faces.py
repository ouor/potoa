"""Find and group faces in an unlabelled photo folder. Prints counts only; details stay in the output file.

  python group_faces.py <photo_dir> <yunet.onnx> <sface.onnx> <out.json>
"""
import json
import sys
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import cv2
import numpy as np
from scipy.cluster.hierarchy import fcluster, linkage
from scipy.spatial.distance import squareform

photo_dir, yunet, sface, out = map(Path, sys.argv[1:5])
DETECT_SIDE, MIN_FACE, WORKERS = 1280, 32, 4


def analyse(files):
    # OpenCV models are not thread-safe, so each worker owns a pair.
    det = cv2.FaceDetectorYN.create(str(yunet), "", (320, 320), 0.7, 0.3, 200)
    rec = cv2.FaceRecognizerSF.create(str(sface), "")
    rows, small, broken = [], 0, 0
    for f in files:
        im = cv2.imdecode(np.fromfile(f, np.uint8), cv2.IMREAD_COLOR)
        if im is None:
            broken += 1
            continue
        k = min(1.0, DETECT_SIDE / max(im.shape[:2]))
        im = cv2.resize(im, None, fx=k, fy=k, interpolation=cv2.INTER_AREA) if k < 1 else im
        h, w = im.shape[:2]
        det.setInputSize((w, h))
        _, found = det.detect(im)
        for r in found if found is not None else []:
            if min(r[2], r[3]) < MIN_FACE:
                small += 1
                continue
            v = rec.feature(rec.alignCrop(im, r)).ravel()
            rows.append({"file": f.name, "box": [float(r[0] / w), float(r[1] / h), float(r[2] / w), float(r[3] / h)],
                         "score": float(r[14]), "vec": v / np.linalg.norm(v)})
    return rows, small, broken


files = sorted(p for p in photo_dir.iterdir() if p.suffix.lower() in (".jpg", ".jpeg", ".png", ".webp"))
with ThreadPoolExecutor(WORKERS) as ex:
    parts = list(ex.map(analyse, [files[i::WORKERS] for i in range(WORKERS)]))
faces = [r for p in parts for r in p[0]]
print(json.dumps({"photos": len(files), "photos_with_face": len({f["file"] for f in faces}), "faces": len(faces),
                  "too_small": sum(p[1] for p in parts), "broken": sum(p[2] for p in parts)}))

vec = np.stack([f.pop("vec") for f in faces])
sim = vec @ vec.T
dist = np.clip(1 - sim, 0, 2)
np.fill_diagonal(dist, 0)
tree = linkage(squareform(dist, checks=False), "average")
name = np.array([f["file"] for f in faces])
for th in (.30, .35, .40, .45):
    g = fcluster(tree, 1 - th, "distance")
    sizes = sorted(Counter(g).values(), reverse=True)
    # One person appears once per photo, so two faces of one group in one photo mean a wrong merge.
    clash = sum(c - 1 for c in Counter(zip(g, name)).values() if c > 1)
    print(json.dumps({"threshold": th, "groups": len(sizes), "groups_of_3_or_more": sum(s >= 3 for s in sizes),
                      "largest": sizes[:8], "same_photo_clashes": clash}))
    if th == .40:
        for f, i in zip(faces, g):
            f["group"] = int(i)
        # Average similarity between groups big enough to matter: these become "same person?" questions.
        big = [i for i, s in Counter(g).items() if s >= 2]
        pairs = [(float(sim[np.ix_(g == a, g == b)].mean()), int(a), int(b)) for n, a in enumerate(big) for b in big[n + 1:]]
        ask = sorted((p for p in pairs if p[0] >= .25), reverse=True)
        print(json.dumps({"same_person_questions": len(ask)}))
out.write_text(json.dumps({"faces": faces, "ask": ask}, ensure_ascii=False), "utf-8")
