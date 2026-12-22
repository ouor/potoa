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
- `unsafe`는 `platform`에만 둡니다. 자식 프로세스는 `platform::BoundChild`로만 켭니다. 앱이 강제로 꺼져도 함께 끝납니다.

## 2. 자료

정본은 `crates/store/migrations`입니다.

- **AI의 답(`ai_answer`), 사람의 결정(`human_*`), 계산된 상태(`photo_tag`)는 다른 표입니다.** 모델, 기준, 통과 점수를 바꿔도 사람의 결정이 남고, 점수를 바꿀 때 AI를 다시 돌리지 않습니다. 계산된 상태는 바탕이 바뀐 트랜잭션 안에서 다시 만듭니다(`store::tags::rebuild`).
- **사진(`photo`)과 파일(`photo_file`)도 나눕니다.** 사진은 사진 정보를 뺀 이미지 내용의 해시로 알아봅니다. 복사, 이동, 태그 저장 뒤에도 같은 사진입니다.
- 답은 모델, 요청 모양, 질문 묶음까지 같아야 같은 조건의 답입니다(`analysis_setup`). 함께 물은 질문은 서로 영향을 줍니다.
- 되돌리기는 하나입니다. 사람이 한 일은 바뀌기 전 값과 함께 `change_batch`에 남고 마지막 한 단계를 되돌립니다(`store::undo`). 파일 저장은 따로입니다(6장).
- 몇몇 자료형은 **DB에도 JSON으로 저장됩니다**: `SearchQuery`, `SaveOptions`, `Settings`, `UnfinishedTag`, 작업 범위, 되돌리기와 저장의 `Before`/`After`. 칸을 더할 때는 옛 JSON이 읽혀야 합니다.

## 3. 화면과의 계약

- 화면은 `src/lib/api`로만 Rust와 닿습니다(ESLint가 확인). `bindings.ts`는 Rust에서 만들어 커밋하고, 시험이 어긋남을 잡습니다.
- 오류는 `code`로 오고 한국어 문구는 화면이 고릅니다. 예외로 `invalidInput`은 화면이 `detail`도 읽습니다.
- 이벤트는 "바뀌었으니 다시 물어보라"는 신호입니다. 놓쳐도 틀린 화면이 남지 않습니다.
- 사진은 `pictureUrl(...)` 주소로만 받고, 폴더와 파일 고르기 창은 Rust가 엽니다.

## 4. 화면 코드

`src/lib/app`은 여러 화면이 함께 쓰는 상태와 문구, `src/lib/ui`는 공용 컴포넌트, `src/screens/이름`은 화면 하나입니다. `src/lib/api/mock`은 `pnpm dev:mock`과 시험에만 쓰는 가짜 자료입니다. Rust의 규칙을 여기에 다시 만들지 마세요. 제품 이름은 `tauri.conf.json`의 `productName`에만 적습니다. 식별자이자 자료 폴더 이름인 `potoa`는 바꾸지 않습니다.

## 5. 작업

| 일꾼 스레드 | 하는 일 |
| --- | --- |
| AI | 시험, 태그, 초안. 모델을 혼자 가지므로 GPU의 모델은 언제나 하나 |
| CPU | 저장·되돌리기(이때 다른 작업은 멈춤), 얼굴, 불러오기 |

순서는 저장·되돌리기 > 시험 > 태그 > 얼굴 > 불러오기입니다(`JobKind::rank`).

- 작업은 `Work` 트레이트로 "다음 한 걸음"만 구현합니다. 멈춤, 순서, 진행률, 절전 방지는 스케줄러가 맡습니다.
- **남은 일은 저장하지 않고 DB에서 계산합니다.** 한 걸음의 결과를 저장한 뒤 다음으로 가므로 강제 종료해도 잃는 것은 마지막 한 걸음입니다.
- 앱을 켤 때 열려 있던 작업은 사용자가 누를 때만 잇습니다. 불러오기만 스스로 잇습니다.
- 요청이 실패하면 한 번 더, 서버를 다시 켜고 한 번 더 묻고, 그래도 안 되면 그 사진만 실패로 둡니다. 연속 5장이 실패하면 작업을 멈춥니다. GPU 메모리가 부족하면 설정을 낮춰 한 번 더 해 보고, 스스로 CPU로 바꾸지는 않습니다.
- 사진 하나와 질문 하나가 모델의 한 묶음(2,048토큰)에 들어가야 합니다. 그래서 기준 문장과 값의 수에 제한이 있습니다.

## 6. 파일에 쓰기

원본을 바꾸는 유일한 길은 `engine/src/save/work.rs`입니다.

1. **계획:** 파일을 다시 읽어 저장 전 값과 해시를 DB에 적고 `replacing`으로 표시합니다.
2. **사본:** 같은 폴더에 새 값을 담은 사본을 만듭니다. ExifTool은 원본을 바꾸지 않습니다.
3. **확인:** 이미지 내용이 같고 바꾸려던 칸만 바뀌었는지 봅니다. 사본의 해시를 `saved_hash`(되돌릴 때는 `restored_hash`)에 적습니다.
4. **바꾸기:** 원본이 그사이 바뀌지 않았으면 `ReplaceFileW`로 바꾸고 `saved`로 적습니다.

언제 꺼져도 파일은 옛것이거나 새것이고, 다음 시작 때 해시로 가려냅니다(`settle`). 둘 다 아니면 다른 프로그램이 바꾼 것이므로 건드리지 않습니다. RAW는 원본 대신 옆의 `.xmp`에 씁니다. 앱이 쓴 낱말만 앱이 뺄 수 있습니다(`written_keyword`).

**여기를 고치면** 단계마다 프로세스를 죽여 보는 시험을 먼저 돌리세요: `cargo test -p potoa-engine --lib -- --ignored`. ExifTool이 도는 시험을 중간에 끊지 마세요.

## 7. 사생활과 보안

- 사진, 얼굴, 태그, 위치를 밖으로 보내는 코드는 없습니다. 앱의 외부 통신은 사용자가 누른 모델 내려받기(`assets`)뿐이고, 주소와 해시는 `assets.json`에 고정되어 있습니다.
- **막지 못한 것:** 앱 창을 그리는 WebView2가 시작 직후 Microsoft에 스스로 연결합니다. Edge의 계정 구성요소로 추정하며, 실행 인자와 프록시로는 막히지 않았습니다. 설정 화면이 이를 알립니다. "외부 통신이 없다"고 쓰지 마세요.
- 화면은 엄격한 CSP와 이벤트 권한만 갖습니다. 파일, 셸, HTTP 플러그인을 넣지 않습니다.
- 모델 서버는 127.0.0.1의 임의 포트에서, 켤 때마다 새로 만든 키로만 답합니다.
- **로그와 `AppError.detail`에는 id, 수, 코드, 시간만 씁니다.** 경로, 파일 이름, 태그 값, 사람, 계정, 장소는 안 됩니다. SQLite와 Windows의 오류 문장도 값을 담을 수 있어 번호만 남깁니다.

## 8. 변경하는 법

경로의 앞부분 `crates/`는 뺐습니다. 어느 경우든 끝나면 `pwsh tools/check.ps1`입니다.

**명령 추가.** `engine`에 메서드 → `src-tauri/src/commands.rs`의 `commands!`에 한 줄 → `pnpm bindings` → `src/lib/api/mock`에 답.

**DB 칸 추가.**
- `store/migrations`에 새 파일, `store/src/migrate.rs`에 한 줄. 배포한 마이그레이션은 고치지 않습니다. 이어서 `store/src/photos.rs`, `engine/src/photos.rs`, `mock/photos.ts`, 화면.
- 사람이 정하는 값이면 `undo::Before`, `store/src/library.rs`의 `take_over_decisions`와 `has_decisions`에도 넣습니다.
- `ADD COLUMN`은 안전합니다. CHECK 목록을 바꾸려면 표를 새로 만들어야 하는데, **외래 키가 켜진 채로 옛 표를 지우면 딸린 사람의 결정까지 지워지고 `foreign_key_check`는 이를 모릅니다.** 자료가 든 DB로 줄 수를 비교하세요.

**검색 조건 추가.**
- `core/src/search.rs`, `store/src/search.rs`, `engine/src/search.rs`(제안, 이름, 하나씩 빼기).
- 화면은 `src/lib/app/query.ts`, `search.svelte.ts`, `src/screens/photos/SearchBar.svelte`, `NoResults.svelte`, 가짜 자료는 `mock/library.ts`, `mock/photos.ts`.
- 잊어도 오류가 나지 않는 곳: `query.ts`의 `hasConditions`, `search.svelte.ts`의 `size`, `store/tests/search.rs`의 `random_query`. `SearchQuery`는 DB에도 저장됩니다(2장).

**기본 태그 추가나 문장 변경.**
- `core/src/builtin.rs`와 `tools/model-bench/builtin-questions.json`. 품질은 `core/src/redirect.rs`(같은 말), `src/lib/app/review-words.ts`, `src/screens/setup/Tags.svelte`.
- `QUESTION_SET`을 올려야 합니다. 안 올리면 이미 분석한 사진에는 묻지 않습니다. 올리면 모든 사진을 다시 묻습니다.
- 이미 만들어진 DB의 기본 태그는 문장과 값이 저절로 바뀌지 않습니다. 사용자가 같은 이름의 태그를 이미 만든 경우도 확인하세요.
- 질문 하나가 다른 답도 바꾸므로 모델 시험(`tools/model-bench`)을 다시 합니다.

**태그 모델 교체.**
- `assets/assets.json`. **`path`의 파일 이름도 바꾸세요.** 파일이 있으면 검증된 것으로 보기 때문에, 이름이 같으면 옛 모델을 새 모델로 압니다.
- 다시 잴 것: 통과 점수(`core/src/tag.rs`), 시간 비율(`engine/src/jobs/plan.rs`), 메모리가 부족할 때의 층 수(`llama/src/server.rs`). 요청 모양이 바뀌면 `llama/src/decision.rs`와 `PROMPT_VERSION`.
- 얼굴 모델은 다릅니다. 이미 찾은 얼굴을 다시 찾지 않으므로, 옛 얼굴과 새 얼굴이 섞이지 않게 하는 코드가 먼저 필요합니다.

**파일 형식 추가.**
- `core/src/photo.rs`, `engine/src/import.rs`, `exiftool/src/tags.rs`, `media/src/lib.rs`, `engine/src/save/work.rs`, `store/src/convert.rs`, `store/src/library.rs`, 그리고 `photo.format`의 CHECK를 바꾸는 마이그레이션(위의 주의).
- 컴파일러는 이 가운데 일부만 알려 줍니다. RAW 확장자만 더할 때도 `import.rs`, `exiftool/src/tags.rs`, `engine/src/save/plan.rs`의 `RAW_EXTENSIONS` 세 곳입니다.

**파일 이름 규칙 추가.** `core/src/file_name.rs`의 `RULES`에 넣고 `RULES_VERSION`을 올립니다. 저장된 이름만 다시 읽습니다.

## 9. 배포와 남은 결정

설치 파일을 만드는 법은 [README](../README.md#배포)에 있습니다. 실행 파일과 작은 모델, 지명 자료는 설치 파일에 들어가고 큰 모델 셋은 앱이 받습니다(`assets.json`의 `downloaded`). 앱 자료는 `%LOCALAPPDATA%\potoa`에 있습니다.

정해야 할 것:

- **서명.** 지금은 서명하지 않으므로 SmartScreen이 경고할 수 있습니다. 인증서의 종류와 보관 방법을 정해야 합니다.
- **업데이트.** 지금은 새 설치 파일을 직접 받아 덮어 설치합니다. 앱이 새 버전을 확인하게 하려면 새 외부 통신이 생기므로 7장과 화면 문구도 함께 정해야 합니다.
- **사용 조건.** 태그 모델의 LFM Open License 1.0은 연 매출 1천만 달러 이상인 조직의 상업적 이용을 허락하지 않고, HEIC(HEVC)에는 특허 문제가 있습니다. 공개 배포 전에 확인합니다. HEIC는 `media`의 cargo 기능 `heic`로 뺄 수 있습니다.
