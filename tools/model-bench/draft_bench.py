"""Compare small language models at turning a Korean request into a tag draft.

  python draft_bench.py <llama-server.exe> <model.gguf> <port> <out.json>
"""
import json
import subprocess
import sys
import time
import urllib.request
from pathlib import Path

server_exe, model, port, out = Path(sys.argv[1]).resolve(), Path(sys.argv[2]), int(sys.argv[3]), Path(sys.argv[4])

# (request, expected route, expected answer type or None)
CASES = [
    ("자전거 타는 사진 모아줘", "tag", "yes_no"),
    ("꽃 사진만 따로 보고 싶어", "tag", "yes_no"),
    ("눈 오는 날 찍은 사진", "tag", "yes_no"),
    ("책이나 메모가 찍힌 사진", "tag", "yes_no"),
    ("안경 쓴 사람 나온 거", "tag", "yes_no"),
    ("야경 사진 찾아줘", "tag", "yes_no"),
    ("자동차가 크게 나온 사진", "tag", "yes_no"),
    ("웃고 있는 사진만", "tag", "yes_no"),
    ("흑백 사진 골라줘", "tag", "yes_no"),
    ("한복 입은 사진", "tag", "yes_no"),
    ("날씨별로 나눠줘. 맑음, 흐림, 비, 눈", "tag", "choice"),
    ("계절별로 봄 여름 가을 겨울 나눠줘", "tag", "choice"),
    ("얼굴만 나온 건지 상반신인지 전신인지 구분해줘", "tag", "choice"),
    ("아침, 낮, 저녁, 밤으로 분류", "tag", "choice"),
    ("제주도에서 찍은 사진 모아줘", "place", None),
    ("부산 사진", "place", None),
    ("2023년 사진 모아줘", "date", None),
    ("작년 여름에 찍은 것들", "date", None),
    ("첫째 사진 모아줘", "person", None),
    ("엄마 나온 사진", "person", None),
]
SYSTEM = """너는 사진 정리 프로그램에서 사용자의 요청을 태그 초안으로 바꾼다. JSON으로만 답한다.
route: 요청의 종류
- tag: 사진을 눈으로 보고 판단할 수 있는 내용
- place: 도시나 관광지 같은 실제 지명
- date: 연도, 달, 기간처럼 언제 찍었는지
- person: 특정한 한 사람(가족 호칭이나 이름)
name: 짧은 한국어 태그 이름. 20자 이하, 쉼표 없음
type: 한 가지가 있는지 없는지 묻는 요청이면 yes_no, 여러 종류로 나누는 요청이면 choice
values: choice일 때만 사용자가 말한 종류를 2~8개. yes_no이면 빈 배열
criterion: 사진에서 무엇이 보여야 하는지 한국어 한 문장. 사용자가 말하지 않은 조건을 더하지 않는다
예) 요청 "고양이 사진 모아줘" → {"route":"tag","name":"고양이","type":"yes_no","values":[],"criterion":"고양이가 사진에 분명히 보임"}
예) 요청 "실내용 신발인지 운동화인지 구두인지 나눠줘" → {"route":"tag","name":"신발 종류","type":"choice","values":["실내용 신발","운동화","구두"],"criterion":"사진에 가장 크게 보이는 신발의 종류를 고름"}"""
SCHEMA = {"type": "object", "additionalProperties": False,
          "required": ["route", "name", "type", "values", "criterion"],
          "properties": {"route": {"enum": ["tag", "place", "date", "person"]},
                         "name": {"type": "string", "minLength": 1, "maxLength": 20},
                         "type": {"enum": ["yes_no", "choice"]},
                         "values": {"type": "array", "maxItems": 8, "items": {"type": "string", "maxLength": 20}},
                         "criterion": {"type": "string", "minLength": 1, "maxLength": 120}}}

log = open(out.with_suffix(".server.log"), "w", encoding="utf-8")
proc = subprocess.Popen([str(server_exe), "-m", str(model), "-ngl", "99", "-c", "4096", "-np", "1", "--jinja",
                         "--host", "127.0.0.1", "--port", str(port)], stdout=log, stderr=log)
rows = []
try:
    for _ in range(180):
        if proc.poll() is not None:
            raise SystemExit("server exited, see " + log.name)
        try:
            urllib.request.urlopen(f"http://127.0.0.1:{port}/health", timeout=2)
            break
        except OSError:
            time.sleep(.5)
    for text, route, kind in CASES:
        body = {"messages": [{"role": "system", "content": SYSTEM}, {"role": "user", "content": f'요청 "{text}"'}],
                "temperature": 0, "max_tokens": 400, "chat_template_kwargs": {"enable_thinking": False},
                "response_format": {"type": "json_schema", "json_schema": {"name": "draft", "schema": SCHEMA}}}
        t = time.perf_counter()
        req = urllib.request.Request(f"http://127.0.0.1:{port}/v1/chat/completions", json.dumps(body).encode(),
                                     {"Content-Type": "application/json"})
        with urllib.request.urlopen(req, timeout=60) as r:
            raw = json.load(r)["choices"][0]["message"]["content"]
        row = {"request": text, "s": round(time.perf_counter() - t, 2), "raw": raw}
        try:
            d = json.loads(raw)
            shape = (len(d["values"]) >= 2) == (d["type"] == "choice") and "," not in d["name"]
            row |= {"draft": d, "route_ok": d["route"] == route, "type_ok": kind is None or d["type"] == kind,
                    "shape_ok": kind is None or shape}
        except (ValueError, KeyError):
            row |= {"route_ok": False, "type_ok": False, "shape_ok": False}
        rows.append(row)
finally:
    proc.terminate()
    proc.wait()
    log.close()
out.write_text(json.dumps(rows, ensure_ascii=False, indent=1), "utf-8")
n = len(rows)
print(model.name, {k: f"{sum(r[k] for r in rows)}/{n}" for k in ("route_ok", "type_ok", "shape_ok")},
      "median s", sorted(r["s"] for r in rows)[n // 2])
for r in rows:
    d = r.get("draft")
    mark = "" if r["route_ok"] and r["type_ok"] and r["shape_ok"] else " <<<"
    print("-", r["request"], "=>", f"{d['route']}|{d['name']}|{d['type']}|{'/'.join(d['values'])}|{d['criterion']}" if d
          else r["raw"][:120], mark)
