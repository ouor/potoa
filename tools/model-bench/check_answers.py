"""A local page for checking the model's answers: click only the photos it got wrong.

Listens on 127.0.0.1 only and writes the answers next to the result file.

  python check_answers.py <photo_dir> <result.json> <truth.json> [port]
"""
import io
import json
import sys
from functools import lru_cache
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import unquote, urlparse

from PIL import Image, ImageOps

from bench import QUESTIONS

photo_dir, result_file, truth_file = map(Path, sys.argv[1:4])
port = int(sys.argv[4]) if len(sys.argv) > 4 else 8765
answers = json.loads(result_file.read_text("utf-8"))["answers"]
names = list(answers)
TITLES = {"kind": "사진 종류", "people": "사람 수", "child": "아이 있음", "place": "실내·실외", "food": "음식",
          "pet": "반려동물", "venue": "장소 종류", "selfie": "셀카", "event": "행사", "poor": "흔들리거나 어두운 사진"}


def tags():
    for key, q in QUESTIONS["ko-all"].items():
        if key not in answers[names[0]]:
            continue
        values = q.get("criteria") or {"yes": "예", "no": "아니오"}
        ai = [a[key]["choice"] if "choice" in a[key] else ("yes" if a[key]["noul"] >= .5 else "no")
              for a in answers.values()]
        yield {"key": key, "title": TITLES[key], "question": q["instructions"], "values": values, "ai": ai}


@lru_cache(maxsize=2000)
def thumb(i: int, side: int) -> bytes:
    with Image.open(photo_dir / names[i]) as im:
        im = ImageOps.exif_transpose(im).convert("RGB")
        im.thumbnail((side, side))
        buf = io.BytesIO()
        im.save(buf, "JPEG", quality=85)
        return buf.getvalue()


PAGE = """<!doctype html><html lang=ko><meta charset=utf-8><title>정답 확인</title><style>
body{font:15px/1.5 "Malgun Gothic",sans-serif;margin:0;background:#fff;color:#1c1c1a}
header{position:sticky;top:0;background:#fff;border-bottom:1px solid #ddd;padding:14px 24px;display:flex;gap:20px;align-items:center;z-index:2}
h1{font-size:19px;margin:0}header p{margin:0;color:#555}header div{flex:1}
button{font:inherit;padding:9px 18px;border:1px solid #bbb;border-radius:6px;background:#fff;cursor:pointer}
#next{background:#1f5f4a;border-color:#1f5f4a;color:#fff}button:disabled{opacity:.4}
main{padding:8px 24px 60px}h2{font-size:16px;margin:22px 0 8px}
.g{display:grid;grid-template-columns:repeat(auto-fill,minmax(190px,1fr));gap:8px}
.p{position:relative;padding:0;border:3px solid transparent;border-radius:6px;overflow:hidden;height:190px;background:#eee}
.p img{width:100%;height:100%;object-fit:contain;display:block}.p.fixed{border-color:#c2410c}
.p b{position:absolute;left:0;right:0;bottom:0;background:#c2410c;color:#fff;font-weight:600;padding:3px}
dialog{border:0;border-radius:10px;padding:18px;max-width:92vw}dialog::backdrop{background:#0009}
dialog img{max-width:80vw;max-height:66vh;display:block;margin:0 auto 14px}.v{display:flex;gap:8px;flex-wrap:wrap;justify-content:center}
.v .on{outline:3px solid #1f5f4a}</style>
<header><div><h1 id=t></h1><p id=q></p></div><button id=prev>이전</button><button id=next>저장하고 다음</button></header>
<main id=m></main><dialog id=d><img id=big alt=""><div class=v id=v></div></dialog><script>
let T,truth,n=0;const $=i=>document.getElementById(i);
const val=(t,i)=>truth[t.key]?.[i]??t.ai[i];
function show(){const t=T[n];$('t').textContent=`${n+1}/${T.length} ${t.title}`;$('q').textContent=`${t.question} 틀린 사진만 눌러 고치세요. 모두 맞으면 바로 다음으로 넘어가세요.`;
$('prev').disabled=n==0;$('next').textContent=n==T.length-1?'저장하고 끝내기':'저장하고 다음';$('m').replaceChildren();
for(const[k,label]of Object.entries(t.values)){const ids=t.ai.map((a,i)=>a==k?i:-1).filter(i=>i>=0);if(!ids.length)continue;
const h=document.createElement('h2');h.textContent=`AI의 답: ${label} (${ids.length}장)`;const g=document.createElement('div');g.className='g';
for(const i of ids){const b=document.createElement('button');b.className='p';const im=new Image();im.loading='lazy';im.src=`/img/${i}/400`;im.alt=`사진 ${i+1}`;b.append(im);mark(b,t,i);b.onclick=()=>open(b,t,i);g.append(b)}
$('m').append(h,g)}scrollTo(0,0)}
function mark(b,t,i){b.querySelector('b')?.remove();const v=val(t,i),f=v!=t.ai[i];b.classList.toggle('fixed',f);if(f){const s=document.createElement('b');s.textContent=v=='skip'?'잘 모르겠음':t.values[v];b.append(s)}}
function open(b,t,i){$('big').src=`/img/${i}/1400`;$('v').replaceChildren(...[...Object.entries(t.values),['skip','잘 모르겠음']].map(([k,l])=>{const x=document.createElement('button');x.textContent=l;x.className=val(t,i)==k?'on':'';x.onclick=()=>{(truth[t.key]??={})[i]=k;mark(b,t,i);$('d').close()};return x}));$('d').showModal()}
async function save(){const t=T[n];truth[t.key]=Object.fromEntries(t.ai.map((_,i)=>[i,val(t,i)]));const r=await fetch('/save',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(truth)});if(!r.ok)throw Error('저장하지 못했습니다')}
$('next').onclick=async()=>{const b=$('next');if(b.disabled)return;b.disabled=true;try{await save()}catch(e){alert(e.message);return}finally{b.disabled=false}if(n<T.length-1){n++;show()}else{$('next').disabled=$('prev').disabled=true;$('m').innerHTML='<h2>모두 저장했습니다. 이 창을 닫아도 됩니다.</h2>'}};
$('prev').onclick=()=>{n--;show()};$('d').onclick=e=>{if(e.target==$('d'))$('d').close()};
fetch('/data').then(r=>r.json()).then(d=>{T=d.tags;truth=d.truth;n=Math.max(0,T.findIndex(t=>!truth[t.key]));show()});
</script></html>"""


class Handler(BaseHTTPRequestHandler):
    def reply(self, body: bytes, kind: str, status: int = 200):
        self.send_response(status)
        self.send_header("Content-Type", kind)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def local(self) -> bool:
        """Refuse other sites' pages: the browser sends their name in Host or Origin."""
        own = {f"127.0.0.1:{port}", f"localhost:{port}"}
        origin = self.headers.get("Origin")
        return self.headers.get("Host") in own and (not origin or urlparse(origin).netloc in own)

    def do_GET(self):
        path = unquote(urlparse(self.path).path)
        if not self.local():
            return self.reply(b"", "text/plain", 403)
        if path == "/":
            return self.reply(PAGE.encode(), "text/html; charset=utf-8")
        if path == "/data":
            truth = json.loads(truth_file.read_text("utf-8")) if truth_file.exists() else {}
            by_index = {t: {i: v[n] for i, n in enumerate(names) if n in v} for t, v in truth.items()}
            return self.reply(json.dumps({"tags": list(tags()), "truth": by_index}).encode(), "application/json")
        parts = path.split("/")
        if len(parts) == 4 and parts[1] == "img" and parts[2].isdigit() and int(parts[2]) < len(names):
            return self.reply(thumb(int(parts[2]), 1400 if parts[3] == "1400" else 400), "image/jpeg")
        self.reply(b"", "text/plain", 404)

    def do_POST(self):
        if not self.local() or self.path != "/save":
            return self.reply(b"", "text/plain", 403)
        data = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        truth = {t: {names[int(i)]: v for i, v in d.items()} for t, d in data.items()}
        part = truth_file.with_suffix(".part")
        part.write_text(json.dumps(truth, ensure_ascii=False), "utf-8")
        part.replace(truth_file)
        self.reply(b"{}", "application/json")

    def log_message(self, *_):
        pass


print(f"http://127.0.0.1:{port}", flush=True)
ThreadingHTTPServer(("127.0.0.1", port), Handler).serve_forever()
