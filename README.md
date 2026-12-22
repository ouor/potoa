# 포토아

내 사진을 이 PC 안에서 AI로 정리하고 찾는 Windows 앱.

## 준비

- Windows 11, Rust 1.96(MSVC 도구 포함), Node 26, pnpm 11
- `pnpm install`
- `pwsh tools/dev-assets.ps1`: `.local`에 없는 실행 파일과 모델을 보여줍니다. `-Get`을 붙이면 받아서 해시를 확인합니다(모두 약 2.8GB).

## 명령

| 명령 | 하는 일 |
| --- | --- |
| `pnpm app` | 앱 실행. 자료는 `.local/dev-data`에만 저장. [폴더 고르기]를 처음 누르면 창 없이 `test` 폴더를 추가 |
| `pnpm dev:mock` | Rust 없이 가짜 자료로 화면만 실행(http://localhost:1420) |
| `cargo test --workspace` | Rust 시험 |
| `cargo clippy --workspace --all-targets -- -D warnings` | Rust 검사 |
| `pnpm check`, `pnpm lint`, `pnpm test`, `pnpm build` | 화면 검사, 시험, 빌드 |
| `pnpm bindings` | Rust 명령이나 자료형을 바꾼 뒤 TypeScript 쪽 다시 만들기 |
| `pnpm format` | 전체 서식 맞추기 |

같은 `target`을 쓰는 cargo 명령은 한 번에 하나만 돌립니다.
