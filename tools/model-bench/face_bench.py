"""Compare face embedding models by how well they group photos of the same person.

Photos must be laid out as <dir>/<person>/<photo>.jpg. Only aggregate numbers are printed.

  python face_bench.py <photo_dir> <yunet.onnx> <sface.onnx> <auraface.onnx> <sface|auraface>

Run once per model; the runs are independent, so they can go side by side.
"""
import json
import sys
import time
from pathlib import Path

import cv2
import numpy as np
import onnxruntime as ort

photo_dir, yunet, sface, auraface = map(Path, sys.argv[1:5])
only = sys.argv[5]
# A sample of about a thousand faces gives stable rates and finishes in about a minute.
MIN_PHOTOS, MAX_PHOTOS, MAX_PEOPLE = 4, 8, 200

detector = cv2.FaceDetectorYN.create(str(yunet), "", (320, 320), 0.7, 0.3, 50)
aligner = cv2.FaceRecognizerSF.create(str(sface), "")


def imread(p):
    return cv2.imdecode(np.fromfile(p, np.uint8), cv2.IMREAD_COLOR)


crops, people, missed, detect_s = [], [], 0, 0.0
folders = [d for d in sorted(photo_dir.iterdir()) if d.is_dir() and len(list(d.glob("*.jpg"))) >= MIN_PHOTOS]
folders = folders[::max(1, len(folders) // MAX_PEOPLE)][:MAX_PEOPLE]
for d in folders:
    files = sorted(d.glob("*.jpg"))
    for f in files[:MAX_PHOTOS]:
        im = imread(f)
        t = time.perf_counter()
        detector.setInputSize((im.shape[1], im.shape[0]))
        _, found = detector.detect(im)
        detect_s += time.perf_counter() - t
        if found is None:
            missed += 1
            continue
        # LFW centres the labelled person, so take the face closest to the middle.
        centre = np.array([im.shape[1] / 2, im.shape[0] / 2])
        face = min(found, key=lambda r: np.linalg.norm(r[:2] + r[2:4] / 2 - centre))
        crops.append(aligner.alignCrop(im, face))
        people.append(d.name)

ids = np.unique(people, return_inverse=True)[1]
bgr = np.stack(crops).astype(np.float32)
inputs = {
    sface: bgr[..., ::-1].transpose(0, 3, 1, 2),
    auraface: ((bgr[..., ::-1] - 127.5) / 127.5).transpose(0, 3, 1, 2),
}
print(json.dumps({"faces": len(ids), "people": int(ids.max() + 1), "missed": missed,
                  "detect_ms": round(1000 * detect_s / (len(ids) + missed), 1)}))


def group(sim, threshold):
    """Average-linkage clustering, cut at a cosine similarity."""
    from scipy.cluster.hierarchy import fcluster, linkage
    from scipy.spatial.distance import squareform
    dist = np.clip(1 - sim, 0, 2)
    np.fill_diagonal(dist, 0)
    return fcluster(linkage(squareform(dist, checks=False), "average"), 1 - threshold, "distance")


same = ids[:, None] == ids[None]
upper = np.triu(np.ones_like(same), 1)
for path, x in inputs.items():
    if path != {"sface": sface, "auraface": auraface}[only]:
        continue
    sess = ort.InferenceSession(str(path), providers=ort.get_available_providers())
    name = sess.get_inputs()[0].name
    batch = sess.get_inputs()[0].shape[0]
    step = 32 if not isinstance(batch, int) else batch
    t = time.perf_counter()
    e = np.concatenate([sess.run(None, {name: np.ascontiguousarray(x[i:i + step])})[0]
                        for i in range(0, len(x), step)])
    ms = 1000 * (time.perf_counter() - t) / len(x)
    e /= np.linalg.norm(e, axis=1, keepdims=True)
    sim = e @ e.T
    print(json.dumps({"model": path.name, "on": sess.get_providers()[0], "dim": e.shape[1], "ms_per_face": round(ms, 1),
                      "same_mean": round(float(sim[same & upper].mean()), 3),
                      "diff_p999": round(float(np.quantile(sim[~same & upper], .999)), 3)}))
    for th in (.15, .2, .25, .3, .35, .4, .45):
        g = group(sim, th)
        joined = (g[:, None] == g[None]) & upper
        right = (joined & same).sum()
        print(json.dumps({"model": path.name, "threshold": th, "groups": int(g.max()),
                          "pair_precision": round(float(right / max(1, joined.sum())), 4),
                          "pair_recall": round(float(right / (same & upper).sum()), 4)}))
