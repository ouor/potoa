# 구조

왜 이렇게 나눴는지, 무엇을 지켜야 하는지, 흔한 변경을 어떻게 하는지를 적습니다. 자세한 내용은 코드와 주석이 정본입니다. 요구사항 번호의 뜻은 [REQUIREMENTS.md](REQUIREMENTS.md)에 있습니다.

## 1. 층

```
Svelte 화면 ── 명령 / AppEvent / http://photo.localhost ── src-tauri (조립, 얇은 명령)
                                                             │
                                 engine (기능, 작업 순서) ───┤
                                  │          │               │
                               store       core ◄── media, exiftool, llama, faces, geo, assets, platform
                             (SQLite)   (규칙, ports)          (바깥 세계 어댑터)
```

- **`core`**: 순수한 규칙과 바깥 세계의 트레이트(`ports`). **`store`**: SQLite와 모든 SQL. **`engine`**: 화면이 부르는 기능 전부. 어댑터는 `ports`의 트레이트를 구현합니다. `testkit`은 가짜 어댑터입니다.
- **`engine`은 어댑터를 모릅니다.** 조립은 `src-tauri/src/backend.rs` 한 곳입니다. 그래서 진짜 모델 없이 기능을 시험할 수 있습니다.
- **규칙은 한 곳에만 둡니다.** 값 몇 개로 정해지면 `core`, 자료를 모아야 하면 `store`의 SQL입니다(인물 상태 `people::rebuild`, 저장할 낱말 `save::wanted_words`, 뷰 `not_ordinary`). 검색만 두 곳에 있고, 기준인 `core::search::matches`와 SQL을 무작위 시험이 비교합니다.
- **동기 코드입니다.** 스레드와 채널만 씁니다. 동시에 하는 일이 두세 개뿐이라 async보다 읽기 쉽습니다.
- `unsafe`는 `platform`에만 둡니다. 자식 프로세스는 `platform::BoundChild`로만 켭니다. 처음부터 작업 개체(Job) 안에서 만들기 때문에(`PROC_THREAD_ATTRIBUTE_JOB_LIST`) 앱이 언제 강제로 꺼져도 함께 끝납니다. 표준 라이브러리로 켠 뒤 넣으면 그 사이에 꺼질 때 남습니다.

## 2. 자료

정본은 `crates/store/migrations`입니다.

- **AI의 답(`ai_answer`), 사람의 결정(`human_*`), 계산된 상태(`photo_tag`)는 다른 표입니다.** 모델, 기준, 통과 점수를 바꿔도 사람의 결정이 남고, 점수를 바꿀 때 AI를 다시 돌리지 않습니다. 계산된 상태는 바탕이 바뀐 트랜잭션 안에서 다시 만듭니다(`store::tags::rebuild`).
- **사진(`photo`)과 파일(`photo_file`)도 나눕니다.** 사진은 사진 정보를 뺀 이미지 내용의 해시로 알아봅니다. 복사, 이동, 태그 저장 뒤에도 같은 사진입니다.
- 답은 모델, 요청 모양, 질문 묶음까지 같아야 같은 조건의 답입니다(`analysis_setup`). 함께 물은 질문은 서로 영향을 줍니다.
- 되돌리기는 하나입니다. 사람이 한 일은 바뀌기 전 값과 함께 `change_batch`에 남고 마지막 한 단계를 되돌립니다(`store::undo`). 파일 저장은 따로입니다(6장).
- 백업(`store::backup`)은 `backups`에 날마다 마지막 것 하나씩, 최근 3일치를 둡니다. 앱을 켤 때와 불러오기 뒤에는 하루가 지났을 때만, 저장과 되돌리기가 끝나면 항상 만듭니다. 옛 백업은 파일 속 어떤 낱말이 앱 것인지 몰라 그 저장을 되돌릴 수 없기 때문입니다. 사진이 없거나 손상된 DB는 백업하지 않습니다. 얼굴 정보를 지우면 옛 사본도 모두 지우고 새로 하나만 만듭니다.
- 복구는 DB가 손상됐을 때만, 다음에 켤 때 가장 새 온전한 백업으로 합니다. 손상된 파일은 옆에 남깁니다. 마이그레이션 직전의 사본(`potoa.before-v번호.db`)은 따로 있고, 앱이 저절로 돌아가지는 않습니다.
- 몇몇 자료형은 **DB에도 JSON으로 저장됩니다**: `SearchQuery`, `SaveOptions`, `Settings`, `UnfinishedTag`, 작업 범위, 되돌리기와 저장의 `Before`/`After`. 칸을 더할 때는 `#[serde(default)]` 등으로 옛 JSON이 읽히게 하고, 옛 글자를 시험에 남깁니다.

## 3. 화면과의 계약

- 화면은 `src/lib/api`로만 Rust와 닿습니다(ESLint가 확인). `bindings.ts`는 Rust에서 만들어 커밋하고, 시험이 어긋남을 잡습니다.
- 오류는 `code`로 오고 한국어 문구는 화면이 고릅니다. 예외로 `invalidInput`은 화면이 `detail`도 읽습니다.
- 이벤트는 "바뀌었으니 다시 물어보라"는 신호입니다. 놓쳐도 틀린 화면이 남지 않습니다.
- **화면이 보여 준 것에만 합니다.** 그사이 달라졌으면 아무것도 하지 않고 `stale`로 답하고, 화면이 다시 묻습니다. 보여 준 것을 가리키는 방법은 셋이고, 새 명령은 이 가운데 하나를 씁니다.
  - 미리 본 뒤 시작하는 일(파일에 쓰기, 복사)은 미리보기의 번호: `engine/src/shown.rs`. 번호는 다시 쓰지 않습니다.
  - 뒤에서 저절로 바뀌는 묶음(얼굴)은 번호와 화면에 있던 얼굴: `store::people`의 `SeenGroup`.
  - 되돌리기는 `Change`의 번호.
- 사진은 `pictureUrl(...)` 주소로만 받고, 폴더와 파일 고르기 창은 Rust가 엽니다.

## 4. 화면 코드

`src/lib/app`은 여러 화면이 함께 쓰는 상태와 문구, `src/lib/ui`는 공용 컴포넌트, `src/screens/이름`은 화면 하나입니다. `src/lib/api/mock`은 `pnpm dev:mock`과 시험에만 쓰는 가짜 자료입니다. Rust의 규칙을 여기에 다시 만들지 마세요. 제품 이름은 `tauri.conf.json`의 `productName`에만 적습니다. 식별자이자 자료 폴더 이름인 `potoa`는 바꾸지 않습니다.

## 5. 작업

| 일꾼 스레드 | 하는 일 |
| --- | --- |
| AI | 시험, 태그, 초안. 모델을 혼자 가지므로 GPU의 모델은 언제나 하나 |
| CPU | 저장·되돌리기(이때 다른 작업은 멈춤), 폴더로 복사, 얼굴, 불러오기 |

순서는 저장·되돌리기 > 복사 > 시험 > 태그 > 얼굴 > 불러오기입니다(`JobKind::rank`).

- 작업은 `Work` 트레이트로 "다음 한 걸음"만 구현합니다. 멈춤, 순서, 진행률, 절전 방지는 스케줄러가 맡습니다.
- **남은 일은 저장하지 않고 DB에서 계산합니다.** 한 걸음의 결과를 저장한 뒤 다음으로 가므로 강제 종료해도 잃는 것은 마지막 한 걸음입니다.
- 앱을 켤 때 열려 있던 작업은 사용자가 누를 때만 잇습니다. 불러오기만 스스로 잇습니다.
- 앱을 켤 때마다 폴더가 바뀌었는지 조용히 한 번 확인합니다(`ImportScope::quiet`). 바뀐 파일이나 문제가 나올 때까지는 작업 목록에 보이지 않습니다.
- **작은 그림은 가장 늦게 요청한 것부터 만듭니다**(`engine/src/pictures.rs`의 `Line`). WebView2는 화면이 요청을 거둔 것을 알려 주지 않아서, 300개가 넘게 밀리면 오래된 것을 돌려보내고 아직 보이는 타일이 한 번 더 요청합니다. 얼굴 찾기는 화면이 기다리는 동안 자리를 내줍니다.
- 얼굴 찾기와 태그 분석은 사진을 푼 김에 작은 그림도 남깁니다. 남기지 못해도 작업은 계속합니다. 그래서 파일이 바뀌거나 폴더가 끊겨도 볼 그림이 있습니다. 그림만 만들려고 도는 작업은 없습니다.
- **얼굴은 사용자가 "찾기"라고 답한 뒤에만 찾습니다**(`may_look_for_faces`). 답은 `set_faces_enabled`로만 바뀌고, 설정 전체를 저장하는 `update_settings`는 그 칸을 무시합니다. 얼굴은 100장, 200장, 400장째처럼 두 배가 될 때마다 묶습니다. 오래 걸리는 걸음은 `wanted`를 물어 멈춥니다.
- **사진을 읽지 못한 이유는 셋으로 나눕니다**(`ErrorCode::while_reading`). 내용이 손상됐으면 문제로 기록하고, 지금만 못 읽는 것(없음, 사용 중, 클라우드에만 있음, 불러온 뒤 바뀜)은 이번에 건너뛰어 수만 알리고 다음 작업이 다시 봅니다. 디스크 부족처럼 사진과 상관없는 것은 작업을 멈춥니다.
- **모델이 답하지 않으면** 한 번 더, 서버를 다시 켜고 한 번 더 묻습니다. 그래도 안 되면 그 사진만 실패로 두되, 모델이 다른 사진에 답한 뒤에야 기록합니다. 고장 난 모델이 멀쩡한 사진에 표시를 남기지 않게 하기 위해서입니다. 연속 5장이면 멈춥니다. GPU 메모리가 부족하면 설정을 낮춰 한 번 더 해 보고, 스스로 CPU로 바꾸지는 않습니다.
- GPU를 쓸 때 모델 서버의 CPU 스레드는 하나입니다. 더 주어도 GPU를 기다리며 헛돌 뿐 빨라지지 않습니다. 프로세스의 우선순위를 낮추면 바쁜 PC에서 아예 나아가지 못합니다(`llama/src/server.rs`).
- 사진 하나와 질문 하나가 모델의 한 묶음(2,048토큰)에 들어가야 합니다. 그래서 문장마다, 그리고 질문과 기준을 모두 합친 길이에 제한이 있습니다(`core::criteria`).

## 6. 파일에 쓰기

화면의 "파일에 태그 쓰기"가 코드에서는 `save`입니다. 원본의 내용을 바꾸는 유일한 길은 `engine/src/save/work.rs`입니다.

1. **기록:** 파일을 다시 읽어 저장 전 값과 해시를 DB에 적고 `replacing`(되돌릴 때는 `restoring`)으로 표시합니다.
2. **사본:** 같은 폴더에 새 값을 담은 사본을 만들고, 이미지 내용이 같고 바꾸려던 칸만 바뀌었는지 확인합니다. ExifTool은 원본을 바꾸지 않습니다.
3. **미리 되돌려 보기:** 그 사본을 저장 전으로 되돌린 사본을 하나 더 만들어 똑같이 확인하고 지웁니다. 되돌릴 수 없는 파일에는 쓰지 않습니다. RAW의 새 `.xmp`는 지우면 되므로 하지 않습니다. 확인이 끝난 사본의 해시를 `saved_hash`(되돌릴 때는 `restored_hash`)에 적습니다.
4. **바꾸기:** 원본이 그사이 바뀌지 않았으면 바꾸고, 원본은 백업 이름으로 남깁니다. `settle`이 결과를 해시로 확인한 뒤 백업을 지우고 `saved`로 적습니다.

언제 꺼져도 파일은 옛것이거나 새것이고, 다음 시작 때 같은 `settle`이 해시로 가려냅니다. 마지막 순간에 다른 프로그램이 원본을 바꿨으면 그 내용을 돌려놓고, 둘 다 아니면 건드리지 않습니다. DB를 옛 백업으로 되돌려 저장 기록이 사라졌어도, 백업 이름에 원래 이름이 들어 있어 다음 불러오기가 제자리에 돌려놓습니다. 그 자리에 파일이 있으면 덮지 않고 문제로 알립니다. 한 번에 파일 세 개를 다루며, 파일끼리는 나누는 것이 없습니다. RAW는 원본 대신 옆의 `.xmp`에 씁니다. 앱이 쓴 낱말과 해시태그만 앱이 뺄 수 있습니다(`written_keyword`, `written_hashtag`).

**여기를 고치면** 단계마다 프로세스를 죽여 보는 시험을 먼저 돌리세요: `cargo test -p potoa-engine --lib -- --ignored`. ExifTool이 도는 시험을 중간에 끊지 마세요.

**폴더로 복사**(`engine/src/copy`)는 원본을 읽기만 합니다. 원본 경로를 받는 함수가 읽는 것뿐인 `CopyFiles`만 쓰고, 쓰는 함수(`CopyFolder`)는 앱이 만든 폴더 안의 이름만 받습니다. `.potoa-copy-…` 이름으로 쓰고 해시를 확인한 뒤 이름을 붙이며, 있는 이름은 Windows가 거절합니다. 이름과 해시를 먼저 DB에 적으므로, 언제 꺼져도 다음 시작 때 `settle`이 앱의 파일만 가려내 끝내거나 지웁니다. 불러온 뒤 바뀐 파일은 복사하지 않습니다.

두 작업은 순서가 비슷해 보여도 일부러 합치지 않았습니다. 쓰기는 있는 파일을 바꾸고 되돌려야 하고, 복사는 새 파일만 만듭니다. 함께 쓰는 것은 다른 프로그램이 잠깐 잡고 있는 파일을 기다리는 `engine/src/held.rs`와 `.potoa-` 이름뿐입니다. 복사가 쓰는 쪽 함수를 부르게 하지 마세요.

## 7. 사생활과 보안

- 사진, 얼굴, 태그, 위치를 밖으로 보내는 코드는 없습니다. 앱의 외부 통신은 사용자가 누른 모델 내려받기(`assets`)뿐이고, 주소와 해시는 `assets.json`에 고정되어 있습니다.
- **막지 못한 것:** 앱 창을 그리는 WebView2가 시작 직후 Microsoft에 스스로 연결합니다. Edge의 계정 구성요소로 추정하며, 실행 인자와 프록시로는 막히지 않았습니다. 설정 화면이 이를 알립니다. WebView2가 없는 PC에서는 설치 프로그램도 Microsoft에서 그것을 받습니다. 사진은 나가지 않지만, "외부 통신이 없다"고 쓰지 마세요.
- 화면은 엄격한 CSP와 이벤트 권한만 갖습니다. 파일, 셸, HTTP 플러그인을 넣지 않습니다.
- 모델 서버는 127.0.0.1의 임의 포트에서, 켤 때마다 새로 만든 키로만 답합니다.
- **로그와 `AppError.detail`에는 id, 수, 코드, 시간만 씁니다.** 경로, 파일 이름, 태그 값, 사람, 계정, 장소는 안 됩니다. SQLite와 Windows의 오류 문장도 값을 담을 수 있어 번호만 남깁니다.

## 8. 변경하는 법

경로의 앞부분 `crates/`는 뺐습니다. 어느 경우든 끝나면 `pwsh tools/check.ps1`입니다.

**명령 추가.** `engine`에 메서드 → `src-tauri/src/commands.rs`의 `commands!`에 한 줄 → `pnpm bindings` → `src/lib/api/mock`에 답.

**DB 칸 추가.**
- `store/migrations`에 새 파일, `migrations/data`에 그 버전의 자료, `store/src/migrate.rs`의 두 목록에 한 줄씩. 배포한 파일은 고치지 않습니다. 시험이 자료를 모두 채운 DB를 올려 잃는 줄이 없는지 봅니다. 이어서 `store/src/photos.rs`, `engine/src/photos.rs`, `mock/photos.ts`, 화면.
- 사람이 정하는 값이면 `undo::Before`, `store/src/library.rs`의 `take_over_decisions`와 `has_decisions`에도 넣습니다.
- `ADD COLUMN`은 간단합니다. CHECK나 자료형을 바꾸려면 표를 새로 만들어야 하고, 순서는 `migrate.rs`의 주석에 있습니다. 옮기는 동안 외래 키는 `migrate`가 끕니다. **켜진 채로 옛 표를 지우면 딸린 사람의 결정까지 지워집니다.**
- 늘어날 목록은 CHECK 대신 Rust의 열거형에만 두면 다음에 표를 다시 만들지 않아도 됩니다(예: `SkipReason`, `JobKind`).
- 화면이 들고 있을 번호를 지울 수 있는 표라면 `AUTOINCREMENT`로 만듭니다. 아니면 SQLite가 지운 번호를 다시 줘서 다른 것을 가리킵니다(0007).

**작업 종류 추가.**
- `engine/src/jobs.rs`의 `JobKind`와 `open`, `jobs/scheduler.rs` 앞부분의 `lane`, `rank`, `is_exclusive`, `waits_for_trial`, `changes_library`, `changes_what_is_left`. `open`, `lane`, `rank`는 컴파일러가 알려 주고 나머지는 알려 주지 않습니다. 규칙은 여기에 두고 스케줄러 안에서 종류를 비교하지 않습니다.
- 화면은 `src/lib/app/job-words.ts`. 마이그레이션은 필요 없습니다. 저장된 이름은 바꾸지 마세요. `store`의 SQL도 그 이름으로 찾습니다.

**검색 조건 추가.**
- `core/src/search.rs`, `store/src/search.rs`, `engine/src/search.rs`(제안, 이름, 하나씩 빼기).
- 화면은 `src/lib/app/query.ts`, `search.svelte.ts`, `src/screens/photos/SearchBar.svelte`, `NoResults.svelte`, 가짜 자료는 `mock/library.ts`, `mock/photos.ts`.
- 잊어도 오류가 나지 않는 곳: `query.ts`의 `hasConditions`, `search.svelte.ts`의 `size`, `store/tests/search.rs`의 `random_query`. `SearchQuery`는 DB에도 저장됩니다(2장).

**기본 태그 추가나 문장 변경.**
- `core/src/builtin.rs`와 `tools/model-bench/builtin-questions.json`. 품질은 `core/src/redirect.rs`(같은 말), `src/lib/app/review-words.ts`, `src/screens/setup/Tags.svelte`.
- `QUESTION_SET`을 올려야 합니다. 안 올리면 이미 분석한 사진에는 묻지 않습니다. 올리면 모든 사진을 다시 묻습니다.
- 이미 만들어진 DB의 기본 태그는 문장과 값이 저절로 바뀌지 않습니다. 사용자의 태그와 이름이 겹치면 기본 태그가 다른 이름을 받습니다.
- 질문 하나가 다른 답도 바꾸므로 모델 시험(`tools/model-bench`)을 다시 합니다.

**태그 모델 교체.**
- `assets/assets.json`. **`path`도 바꾸세요.** 있는 파일은 맞는 것으로 보기 때문에, 이름이 같으면 옛 모델을 새 모델로 압니다. `assets/src/lib.rs`의 시험이 한 번 쓴 경로를 기억합니다. 그 목록에는 더하기만 합니다.
- 다시 볼 값은 `llama/src/model.rs`에 모여 있습니다. 그 밖에 통과 점수(`core/src/tag.rs`)와 글자 수 제한(`core/src/criteria.rs`). 요청 모양이 바뀌면 `llama/src/decision.rs`와 `PROMPT_VERSION`.
- 얼굴 모델은 다릅니다. 다른 모델의 얼굴은 비교할 수 없어, 옛 얼굴이 있으면 얼굴 작업이 오류로 멈춥니다. 먼저 얼굴을 지우고 다시 찾게 하는 안내가 필요합니다.

**파일 형식 추가.**
- `core/src/photo.rs`(확장자와 저장되는 이름), `exiftool/src/tags.rs`, `media/src/lib.rs`, `engine/src/save/work.rs`, `store/src/convert.rs`, 그리고 `photo.format`의 CHECK를 바꾸는 마이그레이션(위의 주의).
- 컴파일러는 이 가운데 일부만 알려 줍니다. RAW 확장자만 더할 때는 `core/src/photo.rs`의 `RAW_EXTENSIONS` 한 곳입니다. 이미 있는 형식의 이름은 사진을 알아보는 데 쓰이니 바꾸지 마세요.

**파일 이름 규칙 추가.** `core/src/file_name.rs`의 `RULES`에 넣고 `RULES_VERSION`을 올립니다. 저장된 이름만 다시 읽습니다.

## 9. 배포와 남은 결정

설치 파일을 만드는 법은 [DEVELOPMENT.md](DEVELOPMENT.md#배포)에 있습니다. 실행 파일과 작은 모델, 지명 자료는 설치 파일에 들어가고 큰 모델 셋은 앱이 받습니다(`assets.json`의 `downloaded`). 앱 자료는 `%LOCALAPPDATA%\potoa`에 있습니다.

아직 정하지 않은 것과 권하는 답:

| 무엇 | 선택지 | 권하는 답 |
| --- | --- | --- |
| 서명 | (1) 서명 없음: SmartScreen이 경고. (2) 클라우드 서명 서비스: 매달 비용, 키를 직접 보관하지 않음. (3) OV·EV 인증서: 해마다 비용, 하드웨어 키 | 혼자 쓰면 (1), 남에게 주기 전에 (2). 한국의 개인이 가입할 수 있는지부터 확인 |
| 업데이트 | (1) 새 설치 파일을 직접 받아 덮어 설치. (2) 누를 때만 확인. (3) 자동 확인 | (1)로 시작, 필요해지면 (2). (2)와 (3)은 새 외부 통신이므로 7장과 화면 문구도 바꾸고, 업데이트 파일에 서명해야 함 |
| 태그 모델 | LFM Open License 1.0은 연 매출 1천만 달러 이상인 조직의 상업적 이용을 허락하지 않음. (1) 그대로 두고 알림. (2) 다른 모델로 교체 | 개인용과 작은 배포는 (1). 그런 조직에 주려면 (2) |
| HEIC | HEVC 특허. (1) 그대로. (2) `media`의 기능 `heic`를 끔: HEIC를 못 읽음. (3) Windows의 HEVC 확장을 쓰는 디코더를 만듦 | 개인용은 (1). 판매하거나 널리 배포하기 전에 전문가에게 확인 |
| WebView2 | (1) 없으면 설치할 때 받음: 설치 파일이 커지지 않음. (2) 전체를 설치 파일에 넣음: 약 280MB 늘고 인터넷이 없어도 설치됨 | (1). Windows 11에는 보통 이미 있음. (2)는 `webviewInstallMode`를 `offlineInstaller`로 |
