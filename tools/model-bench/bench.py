"""Measure a d1 decision model on labelled photos: accuracy, speed and GPU memory.

Everything runs on this machine. Only aggregate numbers are printed, never photo content.

  python bench.py --server <llama-server.exe> --model <gguf> --mmproj <gguf> \
      --photos <dir> --labels <labels.json> --out <result.json>

labels.json: {"file.jpg": {"people": "0|1|2|many", "food": true, "pet": false}, ...}
"""
import argparse
import base64
import io
import json
import statistics
import subprocess
import time
import urllib.request
from pathlib import Path

from PIL import Image, ImageOps

QUESTIONS = {
    "ko": {
        "kind": {"type": "choice", "instructions": "이 이미지는 어떤 종류인가?",
                 "criteria": {"photo": "카메라로 찍은 일반 사진", "screenshot": "휴대폰이나 컴퓨터 화면 캡처",
                              "document": "문서나 영수증을 찍거나 스캔한 것"}},
        "people": {"type": "choice", "instructions": "사진에 보이는 사람은 몇 명인가?",
                   "criteria": {"0": "사람이 없음", "1": "한 명", "2": "두 명", "many": "세 명 이상"}},
        "child": {"type": "noul", "instructions": "초등학생 이하로 보이는 아이가 보이는가?"},
        "place": {"type": "choice", "instructions": "사진을 찍은 곳은 실내인가 실외인가?",
                  "criteria": {"indoor": "실내", "outdoor": "실외", "unknown": "모르겠음"}},
        "food": {"type": "noul", "instructions": "음식이 보이는가?"},
        "pet": {"type": "noul", "instructions": "개나 고양이가 보이는가?"},
    },
    "en": {
        "kind": {"type": "choice", "instructions": "What kind of image is this?",
                 "criteria": {"photo": "An ordinary photo taken with a camera",
                              "screenshot": "A phone or computer screen capture",
                              "document": "A photographed or scanned document or receipt"}},
        "people": {"type": "choice", "instructions": "How many people are visible in the photo?",
                   "criteria": {"0": "No people", "1": "One person", "2": "Two people",
                                "many": "Three or more people"}},
        "child": {"type": "noul", "instructions": "Is a child of elementary school age or younger visible?"},
        "place": {"type": "choice", "instructions": "Was the photo taken indoors or outdoors?",
                  "criteria": {"indoor": "Indoors", "outdoor": "Outdoors", "unknown": "I don't know"}},
        "food": {"type": "noul", "instructions": "Is food visible?"},
        "pet": {"type": "noul", "instructions": "Is a dog or a cat visible?"},
    },
}

# Every built-in tag of the app, for photos whose answers a person will check afterwards.
QUESTIONS["ko-all"] = QUESTIONS["ko"] | {
    "venue": {"type": "choice", "instructions": "사진을 찍은 장소의 종류는 무엇인가?",
              "criteria": {"home": "집 안", "restaurant": "식당이나 카페", "sea": "바다나 해변", "mountain": "산이나 숲",
                           "city": "도심의 거리나 건물", "none": "해당 없음"}},
    "selfie": {"type": "noul", "instructions": "찍은 사람이 직접 자신을 찍은 셀카인가?"},
    "event": {"type": "choice", "instructions": "어떤 행사의 사진인가?",
              "criteria": {"birthday": "생일", "wedding": "결혼식", "graduation": "졸업식", "none": "해당 없음"}},
    "poor": {"type": "noul", "instructions": "사진이 흔들렸거나 너무 어두운가?"},
}


def encode(path: Path, side: int) -> str:
    """Resize so the long side equals `side`; small photos are enlarged to keep the cost realistic."""
    with Image.open(path) as im:
        im = ImageOps.exif_transpose(im).convert("RGB")
        k = side / max(im.size)
        im = im.resize((round(im.width * k), round(im.height * k)), Image.LANCZOS)
        buf = io.BytesIO()
        im.save(buf, "JPEG", quality=90)
    return "data:image/jpeg;base64," + base64.b64encode(buf.getvalue()).decode()


def gpu_mb(pid: int) -> int:
    """Dedicated GPU memory of one process, from the Windows performance counters."""
    cmd = (f"((Get-Counter '\\GPU Process Memory(pid_{pid}_*)\\Dedicated Usage').CounterSamples"
           " | Measure-Object CookedValue -Sum).Sum / 1MB")
    out = subprocess.run(["pwsh", "-NoProfile", "-Command", cmd], capture_output=True, text=True).stdout
    try:
        return round(float(out.strip()))
    except ValueError:
        return -1


def post(port: int, body: dict) -> dict:
    req = urllib.request.Request(f"http://127.0.0.1:{port}/v1/systemone", json.dumps(body).encode(),
                                 {"Content-Type": "application/json"})
    with urllib.request.urlopen(req, timeout=180) as r:
        return json.load(r)


def score(answers: dict, labels: dict) -> dict:
    out = {}
    pairs = [(answers[f]["people"], t["people"]) for f, t in labels.items() if f in answers and "people" in t]
    if pairs:
        out["people_acc"] = sum(a["choice"] == t for a, t in pairs) / len(pairs)
        out["has_person_acc"] = sum((a["choice"] == "0") == (t == "0") for a, t in pairs) / len(pairs)
        sure = [(a, t) for a, t in pairs if max(a["probabilities"].values()) >= 0.8]
        out["people_sure_share"] = len(sure) / len(pairs)
        out["people_sure_acc"] = sum(a["choice"] == t for a, t in sure) / max(1, len(sure))
    for q in ("food", "pet"):
        ps = [(answers[f][q]["noul"], t[q]) for f, t in labels.items() if f in answers and q in t]
        if not ps:
            continue
        tp = sum(p >= .5 and t for p, t in ps)
        out[q + "_precision"] = tp / max(1, sum(p >= .5 for p, _ in ps))
        out[q + "_recall"] = tp / max(1, sum(t for _, t in ps))
        out[q + "_unsure_share"] = sum(.2 < p < .8 for p, _ in ps) / len(ps)
    return {k: round(v, 3) for k, v in out.items()}


def main() -> None:
    ap = argparse.ArgumentParser()
    for name in ("server", "model", "mmproj", "photos", "labels", "out"):
        ap.add_argument("--" + name, required=True)
    ap.add_argument("--lang", choices=QUESTIONS, default="ko")
    ap.add_argument("--questions", help="JSON file with questions to use instead of a built-in set")
    ap.add_argument("--set-size", type=int, default=16, help="1 reads every question on its own")
    ap.add_argument("--side", type=int, default=1024)
    ap.add_argument("--ubatch", type=int, default=2048)
    ap.add_argument("--limit", type=int, default=0)
    ap.add_argument("--port", type=int, default=9941)
    a = ap.parse_args()

    questions = json.loads(Path(a.questions).read_text("utf-8")) if a.questions else QUESTIONS[a.lang]
    labels = json.loads(Path(a.labels).read_text("utf-8"))
    names = list(labels)[: a.limit or None]
    log = open(Path(a.out).with_suffix(".server.log"), "w", encoding="utf-8")
    server = subprocess.Popen(
        [str(Path(a.server).resolve()), "-m", a.model, "--mmproj", a.mmproj, "-ngl", "99", "-c", str(a.ubatch), "-np", "1",
         "-b", str(a.ubatch), "-ub", str(a.ubatch), "--host", "127.0.0.1", "--port", str(a.port)],
        stdout=log, stderr=log)
    try:
        for _ in range(240):
            if server.poll() is not None:
                raise SystemExit(f"server exited with {server.returncode}, see {log.name}")
            try:
                urllib.request.urlopen(f"http://127.0.0.1:{a.port}/health", timeout=2)
                break
            except OSError:
                time.sleep(.5)
        answers, times, tokens, errors, peak = {}, [], [], [], gpu_mb(server.pid)
        for i, name in enumerate(names):
            image = encode(Path(a.photos) / name, a.side)
            t0 = time.perf_counter()
            try:
                r = post(a.port, {"state": None, "images": [image], "questions": questions,
                                   "set_size": a.set_size})
            except urllib.error.HTTPError as e:
                errors.append(e.read().decode()[:200])
                continue
            times.append(time.perf_counter() - t0)
            answers[name] = r["answers"]
            tokens.append(r["usage"]["input_tokens"])
            if i % 50 == 5:
                peak = max(peak, gpu_mb(server.pid))
        peak = max(peak, gpu_mb(server.pid))
    finally:
        server.terminate()
        server.wait()
        log.close()
    warm = sorted(times[3:]) or [0]
    summary = {"model": Path(a.model).name, "runtime": Path(a.server).parent.name, "lang": a.lang, "side": a.side,
               "ubatch": a.ubatch, "photos": len(answers), "errors": len(errors), "first_error": errors[:1],
               "ms_median": round(statistics.median(warm) * 1000), "ms_p95": round(warm[int(len(warm) * .95)] * 1000),
               "tokens_median": statistics.median(tokens or [0]), "gpu_mb_peak": peak, **score(answers, labels)}
    Path(a.out).write_text(json.dumps({"summary": summary, "answers": answers}, ensure_ascii=False), "utf-8")
    print(json.dumps(summary, ensure_ascii=False))


if __name__ == "__main__":
    main()
