# 단축키, sori:// 링크, 파일 열기, 빠른 찾기

앱 밖에서 들어오는 요청(전역 단축키, `sori://` 링크, Finder의 "다음으로 열기")은 모두 같은 길로 화면에 전달됩니다.

```
전역 단축키 ─┐
sori:// 링크 ─┼─> actions::dispatch ──(app-action 이벤트)──> App.handleAction ──> sendCommand ──> Recorder, RecordingView
파일 열기 ────┘
앱 안 단축키 ─────────────────────────────────────────────> App.runCommand ───┘
```

녹음 상태와 처리 화면은 프론트가 들고 있습니다. 그래서 Rust는 할 일을 정해 넘기기만 하고, 실제 동작은 화면의 버튼과 같은 함수를 부릅니다.

| 위치 | 하는 일 |
|---|---|
| `src-tauri/src/actions.rs` `parse_url`, `dispatch`, `apply_shortcuts` | 링크 해석, 전역 단축키 등록, 화면이 준비되기 전 요청 보관 |
| `src-tauri/src/lib.rs` `run`, `frontend_ready`, `setup_deep_links` | 플러그인 등록, 파일 열기(`RunEvent::Opened`, Windows 실행 인자) |
| `src-tauri/src/search.rs` `search` | 제목, 요약, 전사 검색. 전사는 수정 시각으로 캐시 |
| `src/shortcuts.ts` `SHORTCUTS`, `matchShortcut`, `useCommands` | 앱 안 단축키 목록과 컴포넌트 사이 명령 전달 |
| `src/App.tsx` `handleAction`, `runCommand` | 요청을 화면 동작으로 바꿈 |
| `src/components/QuickOpen.tsx` | 빠른 찾기 창 (목록, 미리 보기, 마크다운 복사) |
| `src/markdown.ts` `recordingMarkdown` | 복사용 마크다운. `raycast/src/markdown.ts`와 형식이 같아야 함 |

## 전역 단축키

sori가 앞에 없어도 동작합니다. 설정에서 바꾸고, Backspace로 끕니다.

| 동작 | macOS | Windows |
|---|---|---|
| 녹음 시작/멈춤 | ⌥⇧⌘R | Ctrl+Alt+Shift+R |
| sori 창 앞으로 | ⌥⇧⌘S | Ctrl+Alt+Shift+S |
| 북마크 (녹음 중) | ⌥⇧⌘B | Ctrl+Alt+Shift+B |

녹음 토글은 창을 앞으로 가져오지 않습니다. 회의 앱을 보는 중에 누르는 키라서입니다. 다른 앱이 이미 쓰는 조합이면 등록이 실패하고, 설정은 저장되지 않은 채 이유를 보여 줍니다.

## 앱 안 단축키

⌘R(Windows는 Ctrl+R)은 화면을 새로 읽습니다. 녹음 중에는 화면을 새로 읽으면 녹음기가 진행 중인 녹음을 다시 잡지 못하므로 목록만 다시 읽고, 입력칸에서는 쓰던 글이 날아가지 않게 동작하지 않습니다(`App.runCommand`의 `reload`). 데스크톱 앱도 켤 때 새 버전을 확인해 이 OS 설치 파일이 붙은 Release가 있으면 위에 알립니다(`src/updateCheck.ts`).

⌘/(Windows는 Ctrl+/)로 앱 안에서 전체 목록을 봅니다. 목록의 원본은 `src/shortcuts.ts`의 `SHORTCUTS`입니다. ⌘(Windows는 Ctrl) 하나만 0.6초 누르고 있으면 화면의 버튼 위에 그 버튼의 단축키가 배지로 뜨고, 키를 떼거나 다른 키를 누르면 사라집니다(`src/App.tsx`의 `peekOpen`, `src/components/ShortcutOverlay.tsx`). ⌘C처럼 곧바로 다른 키를 누르는 평소 사용에는 뜨지 않고, ⌘Tab으로 앱을 옮기면 창 blur에서 닫습니다.

- 배지를 띄울 버튼에는 `data-shortcut="<명령>"`(`SHORTCUTS`의 `run`)을 붙입니다. 전역 단축키 버튼(녹음 시작, 멈추기)은 `data-shortcut-global="<설정 키>"`이고, 설정에서 바꾼 키를 그대로 보여 줍니다
- 배지는 단축키가 실제로 누르는 버튼에만 붙입니다. "설정 바꿔 다시 처리"는 ⌘↩와 하는 일이 달라(패널만 엶) 붙이지 않았습니다
- 숨은 탭, 스크롤 영역 밖, 다른 창에 가린 버튼은 `elementFromPoint`로 걸러 배지를 띄우지 않습니다
- 화면에 버튼이 없는 ⌘ 단축키(⌘↑, ⌘↓, ⌘J, ⌘/ 등)는 화면 아래 한 줄로 모아 보여 줍니다

- 글자 입력칸에 커서가 있으면 Space, 화살표, ⌘⌫ 같은 키는 입력칸의 원래 동작을 따릅니다. ⌘K, ⌘O, ⌘↩처럼 입력칸에서 쓰지 않는 조합만 동작합니다
- 한글 조합 중에 누른 키는 무시합니다. 조합 중 Enter와 Space는 글자를 완성하는 키입니다
- ⌘\(Windows는 Ctrl+\)로 사이드바를 접고 폅니다(0.14.0). 한글 자판에서는 같은 키가 ₩로 들어와 `matchShortcut`이 \로 바꿔 읽습니다. 사이드바 머리줄의 버튼으로도 접고, 접힌 동안은 창 왼쪽 위의 버튼으로 폅니다. 접은 상태는 다음 실행에도 기억합니다(`SidebarResizer.tsx` `useSidebarCollapsed`). 접어도 사이드바는 화면에서만 숨기고 컴포넌트는 그대로 둡니다. 녹음기가 사이드바 안에 있어서, 없애면 진행 중인 녹음을 다시 잡지 못합니다
- ⌘R은 쓰지 않습니다. 웹뷰가 새로고침으로 받을 수 있어, 녹음 중이면 화면 상태를 잃습니다

## sori:// 링크

| 링크 | 동작 | 창을 앞으로 |
|---|---|---|
| `sori://record/toggle?token=<토큰>` | 녹음 시작/멈춤 | 아니요 |
| `sori://record/start?token=..`, `sori://record/stop?token=..` | 녹음 시작, 멈춤 | 아니요 |
| `sori://record/bookmark?token=..` | 녹음 중인 지금 시각에 북마크 | 아니요 |
| `sori://show` | 창 앞으로 | 예 |
| `sori://open?id=<녹음 id>&t=<초>` | 녹음을 열고 그 시각으로 이동. `t`는 생략 가능 | 예 |
| `sori://import?path=<경로>&path=<경로>&process=1&token=<토큰>` | 파일을 가져옴. `process=1`이면 기본 설정으로 바로 처리, `process=0`이면 처리하지 않음, 없으면 설정의 자동 처리를 따름 | 예 |
| `sori://search?q=<검색어>` | 빠른 찾기 창을 그 검색어로 엶 | 예 |
| `sori://process?id=<녹음 id>&speakers=<n>&lang=<코드>&diarize=1&summarize=1&token=<토큰>` | 녹음을 받아 적고, `summarize=1`이면 이어서 요약. `lang`은 여러 번 줄 수 있음. 빠진 값은 앱 설정을 따름 | 아니요 |
| `sori://summarize?id=<녹음 id>&template=<템플릿 id>&token=<토큰>` | 이미 받아 적은 녹음을 다시 요약. `template`은 생략 가능 | 아니요 |
| `sori://speakers?id=<녹음 id>&name=<화자 번호>:<이름>&token=<토큰>` | 화자 이름 붙이기. 화자 번호는 0부터, `name`은 여러 번. 빈 이름은 지움 | 아니요 |
| `sori://title?id=<녹음 id>&title=<제목>&token=<토큰>` | 제목 바꾸기(1~120자). 사람이 고친 제목으로 남아 AI 정리가 덮지 않음 | 아니요 |
| `sori://reminders?id=<녹음 id>&todo=<할 일 id>&token=<토큰>` | 고른 할 일을 미리 알림에 넣음 | 아니요 |
| `sori://transcript?id=<녹음 id>&edits=<JSON>&token=<토큰>` | 전사 고치기. `edits`는 `[{"indices":[3,4],"find":"..","replace":".."}]`이고, 고른 문장(`indices`를 비우면 모든 문장) 안의 `find`를 모두 `replace`로 바꿈. 처음 받아 적은 글은 문장마다 남김 | 아니요 |
| `sori://transcript?id=<녹음 id>&restore=<JSON>&token=<토큰>` | 고친 문장 되돌리기. `restore`는 문장 번호 목록(`[3,4]`), 비우면(`[]`) 고친 문장 모두 | 아니요 |

처리와 요약 링크는 MCP 서버(`mcp/`)가 씁니다. 창을 앞으로 가져오지 않고 뒤에서 처리하며, 진행 표시는 목록과 녹음 화면에 평소처럼 나옵니다(`App.tsx` `handleAction`, `processOne`). 화면 버튼과 달리 링크는 아무 때나 오므로, 녹음 중이거나 이미 처리 중인 녹음은 건너뛰고 알립니다.

링크로 앱을 처음 띄우면 화면이 준비되기 전에 링크가 도착합니다. Rust가 요청을 보관해 두었다가, 화면이 이벤트 구독을 마치고 `frontend_ready`를 부를 때 넘깁니다.

macOS에서는 설치된 앱(.app)만 링크를 받습니다. `pnpm tauri dev`로는 시험할 수 없습니다. `pnpm tauri build --debug --bundles app`으로 묶은 뒤 `open -a <경로>/sori.app "sori://search?q=회의"`로 시험합니다.

### 링크 토큰

웹 페이지도 `sori://` 링크를 열 수 있습니다. 브라우저의 "sori를 여시겠습니까?" 확인창에서 "항상 허용"을 고른 사용자라면, 아무 웹 페이지나 몰래 녹음을 켤 수 있게 됩니다. 그래서 마이크를 켜는 링크(`record/*`), 이 컴퓨터의 파일을 읽는 링크(`import`), 전사와 요약을 덮어쓰거나 고치고 이름, 제목, 미리 알림을 바꾸는 링크(`process`, `summarize`, `transcript`, `speakers`, `title`, `reminders`)는 `token`을 함께 보내야 합니다(`actions::needs_token`). 처리와 요약은 CPU와 요약 사용량도 씁니다.

- sori는 처음 실행할 때 데이터 폴더에 `link-token` 파일을 만듭니다(macOS `~/Library/Application Support/com.nobel6018.sori/link-token`, 권한 600). 이 컴퓨터의 사용자 권한으로 도는 프로그램만 읽을 수 있고, 웹 페이지는 읽지 못합니다
- 토큰이 없거나 틀리면 요청을 버리고 창을 띄워 막았다고 알립니다
- 열기, 검색, 창 앞으로는 토큰 없이 받습니다. 화면을 보여 줄 뿐 데이터를 바꾸거나 내보내지 않습니다
- 가져오기 경로는 절대 경로의 실제 오디오 파일만 받습니다. Windows 네트워크 경로(`\\server\share`)는 여는 순간 로그인 정보가 그 서버로 가므로 거부합니다(`actions::audio_files`)

링크로 녹음을 지우거나 파일을 밖으로 보내는 동작은 만들지 않았습니다.

## 녹음 파일 바로 열기

- macOS: Finder에서 오디오 파일을 우클릭해 "다음으로 열기 > sori"를 고르거나, Dock의 sori 아이콘에 끌어다 놓습니다. sori는 보조 앱(`LSHandlerRank: Alternate`)으로만 등록해, mp3 같은 파일의 기본 앱을 바꾸지 않습니다(`src-tauri/tauri.macos.conf.json`)
- Windows: "연결 프로그램 > 다른 앱 선택"에서 sori.exe를 고르면 됩니다. Tauri의 Windows 설치 파일은 파일 연결을 넣으면 확장자의 기본 앱을 덮어쓰므로, 설치 파일에는 넣지 않았습니다
- 앱 창에 파일을 끌어다 놓아도 됩니다

녹음 화면의 "Finder에서 보기"(⇧⌘E)는 sori가 보관한 오디오 사본을 보여 줍니다.

## 빠른 찾기 (⌘K, ⌘F)

검색어가 없으면 모든 녹음을 최신순으로 보여 주고, 고른 녹음의 요약을 오른쪽에 미리 보여 줍니다. 검색어를 넣으면 제목, 요약, 전사에서 찾고, 찾은 문장 근처의 전사를 미리 보여 줍니다. 대소문자와 띄어쓰기는 무시합니다("금요일 까지"로 "금요일까지"를 찾음).

| 키 | 동작 |
|---|---|
| ↑ ↓ | 고르기 |
| ↩ | 열기. 문장을 골랐으면 그 시각으로 이동 |
| ⇧⌘C | 요약과 전사를 한 문서로 복사 |
| ⇧⌘S | 요약만 복사 |
| ⇧⌘T | 전사만 복사 |
| Esc | 닫기 |

복사하는 마크다운은 제목, 날짜, 길이, 참석자, 요약, 전사 순입니다. 요약의 제목 단계는 한 단계씩 내려 문서 제목 아래에 들어가게 합니다.
