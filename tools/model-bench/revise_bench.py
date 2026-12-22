"""Measure whether a proposed revision (PRD TAG-5) makes a user tag better.

For each case: draft a tag from the request, ask the decision model about labelled COCO photos, let the
COCO label answer the ten photos closest to the pass score, ask the draft model for a revision, and
compare both wordings on the photos that were not asked about.

  python revise_bench.py <llama-server.exe> <models dir> <coco photos> <instances_val2017.json> <out.json> [case ...]
"""
import json
import random
import subprocess
import sys
import time
import urllib.request
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
from bench import encode

PROMPTS = Path(sys.argv[0]).resolve().parents[2] / "crates/llama/src"
PASS, ASKED, NEGATIVES = 0.80, 10, 90
# request -> COCO categories that make the right answer "yes"
CASES = {
    "자동차 나온 사진 모아줘": ["car"],
    "가방이 보이는 사진": ["handbag", "backpack", "suitcase"],
    "휴대폰이 보이는 사진": ["cell phone"],
    "소파가 있는 사진": ["couch"],
    "벤치가 있는 사진 모아줘": ["bench"],
    "우산 나온 사진": ["umbrella"],
    "책이 보이는 사진": ["book"],
    "컵이 나온 사진": ["cup", "wine glass"],
}


def post(port, path, body):
    req = urllib.request.Request(f"http://127.0.0.1:{port}{path}", json.dumps(body).encode(),
                                 {"Content-Type": "application/json"})
    with urllib.request.urlopen(req, timeout=120) as r:
        return json.load(r)


def chat(system, user, schema):
    body = {"messages": [{"role": "system", "content": system}, {"role": "user", "content": user}],
            "temperature": 0, "max_tokens": 600, "chat_template_kwargs": {"enable_thinking": False},
            "response_format": {"type": "json_schema", "json_schema": {"name": "answer", "schema": schema}}}
    return json.loads(post(9952, "/v1/chat/completions", body)["choices"][0]["message"]["content"])


def text(limit):
    return {"type": "string", "minLength": 1, "maxLength": limit}


def draft(request):
    schema = {"type": "object", "additionalProperties": False,
              "required": ["route", "name", "type", "values", "criterion"],
              "properties": {"route": {"enum": ["tag", "place", "date", "person"]}, "name": text(20),
                             "type": {"enum": ["yes_no", "choice"]},
                             "values": {"type": "array", "maxItems": 8, "items": text(20)}, "criterion": text(120)}}
    d = chat((PROMPTS / "draft-prompt.txt").read_text("utf-8").strip(), f'요청 "{request}"', schema)
    subject = d["name"].removesuffix("사진").strip()
    return {"name": d["name"], "question": f"{subject} 사진인가?", "yes": d["criterion"], "no": "위에 해당하지 않음"}


def revise(tag, feedback):
    lines = [f"태그: {tag['name']}", f"question: {tag['question']}", f"criterion0 (예): {tag['yes']}",
             f"criterion1 (아니오): {tag['no']}", "", "사람이 확인한 사진:"]
    for f in feedback:
        verdict = "맞음" if f["model"] == f["human"] else "틀림"
        lines.append(f"- {verdict}. 모델: {f['model']}, 사람: {f['human']}")
    schema = {"type": "object", "additionalProperties": False, "required": ["question", "criterion0", "criterion1"],
              "properties": {"question": text(120), "criterion0": text(120), "criterion1": text(120)}}
    r = chat((PROMPTS / "revise-prompt.txt").read_text("utf-8").strip(), "\n".join(lines) + "\n", schema)
    return {"name": tag["name"], "question": r["question"], "yes": r["criterion0"], "no": r["criterion1"]}


def ask(tag, name):
    question = {"type": "noul", "instructions": tag["question"], "criteria": {"true": tag["yes"], "false": tag["no"]}}
    body = {"state": None, "images": [image(name)], "questions": {"tag": question}}
    return post(9951, "/v1/systemone", body)["answers"]["tag"]["noul"]


images = {}


def image(name):
    if name not in images:
        images[name] = encode(photos / name, 640)
    return images[name]


def score(answers, truth):
    n = len(answers)
    sure = {k: p for k, p in answers.items() if max(p, 1 - p) >= PASS}
    wrong = sum((p >= .5) != truth[k] for k, p in sure.items())
    yes, no = [p for k, p in answers.items() if truth[k]], [p for k, p in answers.items() if not truth[k]]
    auc = sum((a > b) + (a == b) / 2 for a in yes for b in no) / max(1, len(yes) * len(no))
    return {"photos": n, "yes": len(yes), "accuracy": round(sum((p >= .5) == truth[k] for k, p in answers.items()) / n, 3),
            "unsure": n - len(sure), "auto_wrong": wrong, "auc": round(auc, 3)}


server, models, photos = Path(sys.argv[1]).resolve(), Path(sys.argv[2]), Path(sys.argv[3])
data, out = json.loads(Path(sys.argv[4]).read_text("utf-8")), Path(sys.argv[5])
categories = {c["id"]: c["name"] for c in data["categories"]}
files = {i["id"]: i["file_name"] for i in data["images"] if (photos / i["file_name"]).exists()}
seen = {name: set() for name in files.values()}
for a in data["annotations"]:
    if a["image_id"] in files:
        seen[files[a["image_id"]]].add(categories[a["category_id"]])

common = ["-ngl", "99", "-np", "1", "--host", "127.0.0.1", "--offline"]
decision = ["-m", models / "d1-2B-Q4_K_M.gguf", "--mmproj", models / "mmproj-d1-2B-Q8_0.gguf",
            "-c", "2048", "-b", "2048", "-ub", "2048", "--port", "9951"]
language = ["-m", models / "Qwen3.5-2B-Q4_K_M.gguf", "-c", "4096", "--jinja", "--port", "9952"]
servers = [subprocess.Popen([str(server), *map(str, args), *common], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
           for args in (decision, language)]
results = json.loads(out.read_text("utf-8")) if out.exists() else {}
try:
    for port in (9951, 9952):
        for _ in range(240):
            try:
                urllib.request.urlopen(f"http://127.0.0.1:{port}/health", timeout=2)
                break
            except OSError:
                time.sleep(.5)
    for number in map(int, sys.argv[6:] or range(len(CASES))):
        request, wanted = list(CASES.items())[number]
        truth = {name: bool(found & set(wanted)) for name, found in seen.items()}
        yes = sorted(k for k, v in truth.items() if v)
        no = random.Random(7).sample(sorted(k for k, v in truth.items() if not v), NEGATIVES)
        first = draft(request)
        before = {name: ask(first, name) for name in yes + no}
        asked = sorted(before, key=lambda k: abs(max(before[k], 1 - before[k]) - PASS))
        asked = [k for k in asked if max(before[k], 1 - before[k]) < PASS][:ASKED]
        word = {True: "예", False: "아니오"}
        feedback = [{"model": word[before[k] >= .5], "human": word[truth[k]]} for k in asked]
        rest = [k for k in before if k not in asked]
        row = {"draft": first, "asked": len(asked), "feedback": feedback,
               "before": score({k: before[k] for k in rest}, truth)}
        if feedback:
            second = revise(first, feedback)
            row |= {"revised": second, "after": score({k: ask(second, k) for k in rest}, truth)}
        results[request] = row
        print(json.dumps({request: row}, ensure_ascii=False, indent=1))
finally:
    for process in servers:
        process.terminate()
        process.wait()
    out.write_text(json.dumps(results, ensure_ascii=False, indent=1), "utf-8")
