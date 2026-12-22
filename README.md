# 포토아

내 사진을 이 PC 안에서 AI로 정리하고 찾는 Windows 앱.

- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md): 구조, 지킬 것, 흔한 변경을 하는 법
- [docs/REQUIREMENTS.md](docs/REQUIREMENTS.md): 코드 주석의 `PRD TAG-2` 같은 번호의 뜻

## 처음 할 일

필요한 것: Windows 11, Rust 1.96(MSVC 도구 포함), Node 26, pnpm 11, PowerShell 7. 지명 자료를 만들 때만 Python 3.11.

1. `pnpm install`
2. `pnpm dev:mock`: Rust와 모델 없이 가짜 자료로 화면을 봅니다(http://localhost:1420).
3. `pwsh tools/dev-assets.ps1`: 없는 실행 파일과 모델을 보여줍니다. `-Get`을 붙이면 받아서 해시를 확인합니다(모두 약 2.8GB).
4. `python -I tools/build-places.py`: 지명 자료를 만듭니다. 원본을 내려받아 `.local/geo/places.json`을 만드는데, 원본이 자주 바뀌어 해시가 `crates/assets/assets.json`과 다를 수 있습니다. 개발에는 써도 되지만, 배포하려면 새 크기, 해시, 날짜를 `assets.json`에 적고 `potoa-geo`의 시험을 돌립니다.
5. `pnpm app`: 앱을 켭니다. [폴더 고르기]를 처음 누르면 창 없이 저장소의 `test` 폴더를 추가합니다.
6. `pwsh tools/check.ps1`: 전부 검사합니다. 합치기 전에도 이것을 돌립니다.

3과 4를 건너뛰어도 앱은 켜지지만, 사진을 불러오려면 ExifTool이, 태그와 얼굴과 장소에는 각각의 자료가 필요합니다.

## 명령

| 명령 | 하는 일 |
| --- | --- |
| `pwsh tools/check.ps1` | 서식, 린트, 모든 시험, 화면 빌드. `-NoModels`는 AI 모델 시험을 뺌 |
| `cargo test --workspace` | 빠른 Rust 시험. **진짜 파일에 쓰는 시험은 들어 있지 않음** |
| `cargo test -p potoa-engine --lib -- --ignored` | 파일에 태그 쓰기와 강제 종료 뒤 복구 시험. 진짜 ExifTool이 필요하고, 중간에 끊지 않음 |
| `pnpm check`, `pnpm lint`, `pnpm test`, `pnpm build` | 화면 검사, 시험, 빌드 |
| `pnpm bindings` | Rust 명령이나 자료형을 바꾼 뒤 TypeScript 쪽 다시 만들기 |
| `pnpm format` | 전체 서식 맞추기 |

`#[ignore]`가 붙은 시험은 `.local`의 실행 파일, 모델, 공개 사진이나 `external`의 표본이 필요합니다. `check.ps1`은 있는 것만 돌리고 건너뛴 것을 `SKIPPED`로 알립니다. 같은 `target`을 쓰는 cargo 명령은 한 번에 하나만 돌립니다.

## `.local`과 환경 변수

`.local`은 git에 넣지 않는 개발용 폴더입니다. 개발 빌드는 설치된 앱의 자료를 건드리지 않고 여기만 씁니다.

| 폴더 | 내용 |
| --- | --- |
| `bin`, `faces`, `geo`, `models` | 실행 파일, 얼굴 모델, 지명 자료, 큰 모델. 목록은 `crates/assets/assets.json` |
| `dev-data` | 개발 빌드의 DB, 캐시, 로그. 지우면 처음부터 시작 |
| `download` | 받은 원본 |
| `photos`, `faces/lfw` | 시험용 공개 사진(COCO, LFW). 직접 받아 넣음 |

| 변수 | 뜻 |
| --- | --- |
| `POTOA_DEV_ASSETS` | 실행 파일과 모델을 읽을 다른 `.local`의 전체 경로. 작업 폴더(worktree) 여럿이 함께 씀 |
| `POTOA_DEV_DATA` | 다른 자료 폴더. 이미 켜진 앱 옆에 하나 더 켤 수 있음 |
| `POTOA_DEV_PHOTOS` | `test` 대신 처음 추가할 사진 폴더 |

세 변수는 개발 빌드에서만 듣습니다. 배포 빌드에는 이름조차 없고, `release.ps1`이 이를 확인합니다.

개인 사진은 `test/photo`에만 둡니다. git에 들어가지 않고, 자동 시험도 쓰지 않습니다.

## 지킬 것

- 배포한 마이그레이션 파일은 고치지 않고 새 파일을 더합니다. 먼저 [변경하는 법](docs/ARCHITECTURE.md#8-변경하는-법)을 읽으세요.
- 로그와 오류에 경로, 이름, 태그 값, 위치를 적지 않습니다.
- pnpm은 나온 지 하루가 안 된 패키지를 거절합니다. 예외를 넣지 말고 이전 버전을 씁니다.

## 배포

1. `Cargo.toml`의 `[workspace.package]`에 있는 `version`을 올립니다. 버전은 여기 한 곳뿐입니다. `cargo check`로 `Cargo.lock`도 맞추고 커밋합니다.
2. `pwsh tools/check.ps1`이 건너뛴 것 없이 통과해야 합니다.
3. `pwsh tools/release.ps1`: 자료의 해시 확인 → 라이선스 목록 → 빌드 → 이 PC의 경로와 개발용 변수가 들어가지 않았는지 확인 → 설치 파일의 해시. 라이선스 목록이 바뀌면 멈추므로 보고 커밋한 뒤 다시 돌립니다. 필요한 원본이 `.local/download`에 없으면 `-Get`을 붙입니다. Visual Studio의 C++ 재배포 파일도 쓰고, 처음에는 Tauri가 설치 파일을 만드는 도구(NSIS)를 내려받습니다.
4. **개발 도구가 없는 깨끗한 Windows**에 설치해 봅니다: 처음 켜기, 사진 불러오기, 이전 버전의 DB로 켜기, 덮어 설치, 제거. 개발 PC에서는 빠진 DLL이 드러나지 않습니다.
5. 커밋에 `v버전` 태그를 달고, 바뀐 점과 해시를 함께 적어 둡니다.

설치 파일은 관리자 권한을 묻지 않고 사용자 폴더에 설치합니다. WebView2가 없는 PC에서는 설치 프로그램이 Microsoft에서 받습니다. 제거해도 앱 자료는 사용자가 고를 때만 지워집니다. 서명과 업데이트 방법 등은 아직 [정하지 않았습니다](docs/ARCHITECTURE.md#9-배포와-남은-결정).
