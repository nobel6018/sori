# iPhone 앱

iPhone에서 녹음하고 메모를 남기고, Mac의 sori가 만든 전사와 요약을 읽는 앱입니다. 받아 적기와 요약은 하지 않습니다(모델이 크고 휴대폰에서 느림).
Mac과는 iCloud Drive의 `sori` 폴더로 주고받습니다(docs/sync.md).

## 설치 (AltStore)

App Store에 올리지 않고 AltStore로 본인 iPhone에만 설치합니다. 무료 Apple ID로 됩니다.

1. Mac에 [AltServer](https://altstore.io)를 설치하고, iPhone을 케이블로 연결해 AltStore를 설치합니다
2. iPhone 설정 > 일반 > VPN 및 기기 관리에서 본인 Apple ID 개발자를 신뢰합니다. iOS 16 이상은 설정 > 개인정보 보호 및 보안 > 개발자 모드도 켭니다
3. 케이블을 연결한 채로 Finder 사이드바에서 iPhone을 고르고, 일반 탭의 "Wi-Fi에 연결되어 있을 때 이 iPhone 보기"를 켭니다. 이후 설치, 업데이트, 재서명은 같은 Wi-Fi에서 케이블 없이 됩니다
4. AltStore > Sources > `+`에 아래 주소를 넣어 sori 소스를 추가합니다

   ```
   https://github.com/nobel6018/sori/releases/latest/download/apps.json
   ```
5. Sources > sori에서 sori를 설치합니다
6. sori를 열고 설정 > iCloud Drive를 눌러 `iCloud Drive/sori` 폴더를 고릅니다. Mac의 sori 설정에서 동기화를 iCloud Drive로 켜 두어야 이 폴더가 있습니다

iOS 18 이상이 필요합니다. 녹음 중 화면(Live Activity)을 그리는 위젯 확장이 앱 안에 함께 들어 있어, 무료 Apple ID의 App ID(7일에 10개)를 2개 씁니다. 같은 bundle ID로 하는 업데이트는 App ID를 새로 쓰지 않습니다.

### 업데이트

앱을 켜면 GitHub API(`releases/latest`)로 최신 버전을 확인하고, `sori-ios.ipa`가 붙은 더 새 버전이 있으면 목록 위에 알립니다(`src/updateCheck.ts`, `mobile/src/App.tsx`). Release 다운로드 주소는 CORS 헤더가 없어 웹뷰에서 읽지 못하므로 CORS를 허용하는 API를 씁니다. 설정 화면 맨 아래에 설치된 버전이 보입니다.

iPhone 앱 버전은 데스크톱과 같이 올립니다(`mobile/package.json`, `mobile/src-tauri/tauri.conf.json`, `Cargo.toml`, `Cargo.lock`, `gen/apple`의 Info.plist 2개). 앱 안 알림은 Release 태그와 앱 버전을 비교하므로, 모바일만 그대로 두면 앱은 새 버전이 있다고 알리는데 AltStore는 같은 버전이라 업데이트를 띄우지 않습니다. release.yml ios 작업이 빌드된 앱 버전과 태그가 다르면 실패합니다.

새 버전 태그를 올리면 release.yml이 `sori-ios.ipa`와 함께 AltStore 소스 `apps.json`을 Release에 붙입니다(`.github/scripts/altstore-source.sh`). 위 소스 주소는 늘 최신 Release로 이어지므로, AltStore를 열면 My Apps에 sori의 Update 버튼이 뜹니다. 버튼을 누르면 Mac의 AltServer가 Wi-Fi로 서명해 설치합니다. iOS가 사이드로딩 앱의 무인 설치를 막으므로 이 버튼 한 번은 남습니다.

AltStore는 소스에 적힌 권한이 받은 ipa와 다르면 설치를 거부합니다. 그래서 소스의 버전과 권한(`…UsageDescription` 키)은 손으로 적지 않고, 스크립트가 빌드된 앱과 앱 확장의 Info.plist에서 읽습니다. 서명 없이 빌드해 바이너리에 entitlements가 없으므로 entitlements는 빈 배열입니다. 앱에 entitlements를 넣게 되면 스크립트도 함께 고쳐야 합니다.

소스를 쓰지 않을 때는 [Releases](https://github.com/nobel6018/sori/releases/latest)에서 `sori-ios.ipa`를 iPhone으로 받아 AltStore > My Apps > 왼쪽 위 `+`로 설치합니다.

무료 Apple ID 서명은 7일 뒤 만료됩니다. Mac에서 AltServer가 켜져 있고 iPhone과 같은 Wi-Fi에 있으면 AltStore가 자동으로 다시 서명합니다.
만료돼도 iCloud에 올라간 녹음은 남지만, 올리기 전에 지운 앱 안의 녹음은 사라집니다. 앱은 녹음을 멈추면 바로 올립니다.

## 동작

| 기능 | 방법 |
|---|---|
| 녹음 | 구간 WAV로 녹음하고 멈춘 뒤 16kHz AAC m4a로 합친다(1시간 약 15MB). 화면을 끄거나 다른 앱으로 가도 이어진다(백그라운드 오디오). 전화가 오면 그 구간을 닫고, 끝나면 새 구간으로 이어 녹음한다. 앱이 죽어도 녹음한 데까지 남는다(docs/recording-safety.md) |
| 메모, 북마크 | 녹음 중에는 녹음한 시각에, 녹음 뒤에는 재생 위치에 남긴다. 기기별 메모 파일로 Mac과 합친다 |
| 전사, 요약 | Mac이 만든 transcript.json, summaries.json을 읽기만 한다 |
| 오디오 | 다른 기기에서 온 녹음은 "오디오 받기"를 눌러야 받는다. 받는 동안 상세 화면에 진행 막대, 목록에 "받는 중 N%"가 보인다. iOS는 iCloud 파일을 다 받을 때까지 NSFileCoordinator가 기다리기만 해서, 그동안 파일에 할당된 블록 수를 0.5초마다 읽어 받은 양을 어림한다. iOS가 다른 곳에 받아 두었다가 한 번에 바꾸면 블록이 0으로 남으므로, 그때는 전체 크기와 함께 받은 양 없이 움직이는 막대를 그린다. 진행 상태는 백엔드(`Syncer.downloads`)에 두어 화면을 나갔다 와도 이어지고, 같은 녹음은 두 번 받지 않는다. 데스크톱과 같은 막대를 쓴다(docs/sync.md "오디오 받기 진행") |
| 자동 스크롤 | 재생 중 지금 말하는 발화(문장)만 칠하고, 그 발화가 화면 밖으로 나가면 보이는 영역 위에서 1/4쯤에 오도록 내려간다. 블록의 첫 발화면 화자 이름이 보이게 블록 머리부터 맞춘다. 블록 단위로 칠하고 따라가면 발표처럼 한 사람이 오래 말한 녹음은 블록 하나가 화면보다 길어 화면 전체가 칠해지고 지금 문장을 놓친다. 발화 사이 쉬는 동안에는 방금 시작한 발화를 그대로 칠한다. 전사 위 "자동 스크롤 켬/끔"으로 끄고, 설정은 기기에 남는다(localStorage `sori.follow`, 데스크톱과 같은 이름). 재생 중 손으로 스크롤하면 따라가기를 멈추고 아래에 "지금 위치로" 버튼을 띄운다. 터치 화면에서 따라가기가 몇 초마다 손가락과 싸우지 않게 하려는 것이다. 문장을 누르면 그 문장부터 재생하고 멈춘 따라가기도 다시 켠다(0.16.2, 데스크톱은 한 번 클릭. 글자를 드래그해 고른 뒤의 클릭은 재생하지 않는다, `src/markdown.ts` `selectingText`). 데스크톱도 같은 형광펜과 문장 단위 따라가기를 쓰고(`src/components/TranscriptList.tsx`), 데스크톱은 휠이나 키보드로 직접 스크롤하면 8초 동안 따라가지 않는다. 지금 발화 찾기는 `src/markdown.ts` `findSpot`을 같이 쓴다. 코드는 mobile/src/Detail.tsx `usePlaybackFollow` |
| 동기화 | 앱을 열 때, 녹음을 멈출 때, 메모를 고칠 때, 앱이 앞에 있는 동안 20초마다. 목록 위 "↻ 동기화"나 목록을 아래로 당기면 기다리지 않고 바로 맞춘다 |
| 가장자리 스와이프로 뒤로 | 상세, 설정 화면에서 왼쪽 가장자리(24px 안)부터 오른쪽으로 밀면 화면이 손가락을 따라오고, 아래에 깔린 목록이 보던 위치 그대로 왼쪽에서 조금 늦게(폭의 30% 시차) 따라 나온다. 폭의 35%를 넘기거나 빠르게 튕기면 목록으로 가고, 덜 밀면 제자리로 돌아온다. 세로로 먼저 움직이면 평소 스크롤. 녹음 화면이 떠 있을 때는 끈다. 웹뷰의 네이티브 제스처(`allowsBackForwardNavigationGestures`)는 화면 전환을 history로 하지 않아 쓰지 않았다 |
| 목록 위치 기억 | 목록은 다른 화면을 열어도 내리지 않고 아래 층(`.list-layer.under`, fixed + scrollTop)에 둔다. 문서 스크롤은 늘 맨 위 화면 몫이라 상태 표시줄을 누르면 그 화면이 맨 위로 가고, 목록으로 돌아오면 보던 위치로 돌아간다. 아래에 깔린 동안 당겨서 새로고침은 끈다 |

## 동작 버튼, 단축어로 바로 녹음

앱을 열지 않고 녹음을 시작하고 멈춥니다. 단축어를 따로 만들 필요는 없습니다.

1. 설정 > 동작 버튼 > 단축어 > sori > "녹음 시작/멈춤"을 고릅니다
2. 동작 버튼을 누르면 녹음이 시작되고 잠금 화면과 Dynamic Island에 경과 시간이 뜹니다
3. 동작 버튼을 다시 누르거나 Live Activity의 빨간 멈춤 버튼을 누르면 멈추고 iCloud Drive로 올립니다

| 동작 | 쓰는 곳 |
|---|---|
| 녹음 시작/멈춤 (`ToggleRecordingIntent`) | 동작 버튼, Siri("sori 녹음") |
| 녹음 시작 (`StartRecordingIntent`) | 단축어 자동화, Siri("sori 녹음 시작") |
| 녹음 멈추기 (`StopRecordingIntent`) | Live Activity 멈춤 버튼, Siri("sori 녹음 멈춰") |

설정 > 앱 > sori에서 실시간 현황(Live Activity)이 꺼져 있으면 시작하지 않고 그렇다고 알립니다. 앱 밖에서 녹음하는 `AudioRecordingIntent`는 녹음하는 동안 Live Activity를 띄워야 하고, 못 띄우면 시스템이 녹음을 끊기 때문입니다.
앱 안의 녹음 버튼으로 시작해도 같은 Live Activity가 뜹니다. 설정의 "앱에서 녹음할 때 잠금 화면에 표시"를 끄면 화면 버튼 녹음에는 띄우지 않습니다(`Preferences.in_app_live_activity`, `begin_recording`). 이때 녹음은 백그라운드 오디오로 이어지고, 멈추려면 앱을 엽니다.

iOS 27.2부터는 `AudioRecordingIntent`가 Live Activity 없이 오디오 세션을 켠 채 끝나면 AppIntents가 앱을 강제 종료합니다(`AudioRecordingIntent was performed with an active audio session but without a Live Activity`). 0.9.0은 실시간 현황이 꺼진 상태에서 백그라운드 시작이 실패하자 앱을 앞으로 띄워 Live Activity 없이 녹음했고, 동작 버튼을 누를 때마다 종료됐습니다. 0.9.1부터는 실시간 현황이 꺼져 있으면 시작 전에 알리고, 앞으로 띄우는 길에서도 Live Activity를 먼저 띄우지 못하면 녹음하지 않습니다(`RecordingControl.start`).

잠금 화면의 Live Activity는 한 줄로 작게 그립니다(`SoriWidgets.swift`). 멈춤 버튼은 보이는 원을 30pt로 줄이고 누르는 영역은 44pt를 지킵니다.

### 구조

```
동작 버튼 ─> ToggleRecordingIntent ─> RecordingControl ─(C 함수)─> intents.rs ─> begin_recording / end_recording (lib.rs)
                                                                                    ├─> SoriNativePlugin (AVAudioRecorder)
                                                                                    ├─> Live Activity 훅 (RecordingControl.swift)
                                                                                    └─> recorder-changed 이벤트 ─> 화면(App.tsx)
```

- 인텐트는 Tauri 플러그인이 아니라 Xcode 앱 타깃(`gen/apple/Sources/sori-mobile/`)에 둡니다. 플러그인 Swift는 swift-rs가 `libapp.a`로 컴파일해서, Xcode가 단축어 앱이 읽는 메타데이터(`Metadata.appintents`)를 뽑지 못합니다
- 녹음 상태는 화면 버튼과 똑같이 Rust의 `AppState.recording` 하나로 다룹니다. Swift는 `sori_intent_*` C 함수를 메인 스레드 밖에서 부릅니다. Rust가 메인 스레드의 Swift 녹음기를 기다리기 때문입니다
- Swift 플러그인을 부르는 Tauri 명령은 모두 `async fn` + `spawn_blocking`입니다. 동기 명령은 메인 스레드에서 돌아 Swift 답을 기다리는데, Swift는 `onMain`으로 메인 스레드를 기다려 서로 멈춥니다(0.6.0 녹음 화면, 0.9.6 당겨서 새로고침의 진동). `mobile/src-tauri/src/lib.rs`의 테스트 `네이티브를_부르는_명령은_모두_async다`가 이를 막습니다
- Rust가 Swift의 Live Activity 함수를 부를 때는 링크가 아니라 함수 포인터를 씁니다(`sori_set_activity_hooks`, `main.mm`에서 등록). 크레이트가 cdylib도 만들어서 Swift 심볼을 직접 링크하면 미해결 심볼로 빌드가 깨집니다
- Live Activity는 녹음(오디오 세션)보다 먼저 띄웁니다. 앱 밖에서 시작하면 iOS가 Live Activity가 떠 있을 때만 백그라운드에서 오디오 세션을 켜 줍니다. 순서가 반대였던 0.7.0은 "Session activation failed"로 실패했습니다
- 단축어, 동작 버튼은 인텐트의 `perform()` 안에서 Live Activity를 직접 띄웁니다(`RecordingControl.start`). 0.7.1은 Rust를 거쳐 다른 스레드에서 띄우다 실패했습니다. 화면 버튼으로 시작할 때만 Rust 훅(`begin_recording`)이 띄웁니다
- 시작 인텐트는 `AudioRecordingIntent`와 `LiveActivityIntent`를 함께 선언합니다. `LiveActivityIntent`가 있어야 단축어 실행기가 Live Activity 시작 허가(activity request assertion)를 붙여 줍니다. 없던 0.7.2는 `visibility` 오류로 실패했습니다(기기 로그: `Requester is not targeted by an activity request assertion`)
- 백그라운드에서 시작하면 오디오 세션을 `.mixWithOthers`로 켭니다(`SoriNativePlugin.startRecording`). 백그라운드 앱은 다른 앱의 소리를 멈출 수 없어, 섞지 않는 세션은 "Session activation failed"(-12985)로 실패했습니다. 그래서 음악이 나오는 중에 동작 버튼으로 녹음하면 음악이 멈추지 않고 함께 녹음됩니다
- 섞을지는 앱 상태(`applicationState`)가 아니라 단축어에서 왔는지(`begin_recording`의 `from_intent`)로 정합니다. 정지에서 막 깨어난 앱은 `applicationState`가 active로 나와 섞지 않는 세션으로 실패했습니다(0.7.4, `!int` 560557684)
- 백그라운드에서 시작하면 audiomxd가 가끔 녹음 대신 재생 권한 검사(`IsAllowedToStartPlaying`: "does not have assertions to start mixable playback")로 `record()`를 거절합니다. 성공할 때는 녹음 검사(`IsAllowedToStartRecording`)를 임시 허가로 통과합니다. 임시 허가는 매번 들어오고 앱 상태, 시각으로도 갈리지 않아 원인을 모릅니다(0.7.6 테스트에서 9번 중 6번). Apple 포럼에도 백그라운드 녹음 시작이 막힌다는 보고가 있습니다. 같은 세션으로, 세션을 껐다 켜서 다시 해도 소용없었습니다
- 그래서 시작 인텐트는 백그라운드에서 먼저 시도하고, 실패하면 `continueInForeground`(iOS 26)로 앱을 앞으로 띄워 다시 시작합니다(`RecordingControl.start`, `supportedModes`). 앱이 앞에 있으면 늘 됩니다. 화면이 잠겨 있으면 잠금 해제를 요구합니다. 0.7.7 테스트에서는 10번 중 5번이 이 길로 갔습니다
- 이 길로 시작해도 Live Activity가 뜹니다. 백그라운드 시도 때 띄운 것은 실패하면서 내리고, 앞에서 다시 띄웁니다. 앞에서 다시 시작하기 전에 앱이 활성이 될 때까지 기다립니다(`waitUntilActive`, 최대 3초)
- 백그라운드 시작 실패율은 테스트마다 1/6, 6/9, 5/10, 7/10으로 흔들렸습니다. 앱 코드로는 줄이지 못했습니다
- 시작이 실패하면 오디오 세션을 끕니다. 켜진 채 남으면 다음 시작에서 카테고리를 바꾸는 것을 iOS가 다른 앱 소리를 끊으려는 시도로 보고 `!int`로 거절해, 실패 한 번이 뒤의 시도를 줄줄이 실패시켰습니다(0.7.5)
- 동작 버튼으로 녹음을 멈추면 Dynamic Island에 완료 표시(동그라미 체크)가 몇 초 뜹니다. 그동안 다시 누르면 iOS가 새로 실행하지 않고 끝난 실행기를 다시 써서 아무 일도 일어나지 않습니다(SpringBoard: `found running executor`). 앱에서 바꿀 수 없습니다
- 띄우지 못하면 iOS가 준 오류 이름(`visibility`, `unsupportedTarget` 등)을 알림 문구에 그대로 넣습니다
- 앱이 꺼져 있으면 iOS가 앱을 백그라운드로 띄웁니다. Rust는 Tauri setup이 끝날 때까지 최대 10초 기다린 뒤 녹음을 시작합니다
- `StopRecordingIntent`는 앱과 위젯 확장이 함께 컴파일합니다(`gen/apple/Shared/`). 버튼은 위젯이 그리지만 실행은 앱 프로세스에서 하므로, 위젯 쪽에서는 `WIDGET_EXTENSION` 조건으로 Rust 호출을 뺍니다

## iCloud Drive 접근

무료 Apple ID로 서명한 앱은 iCloud 권한(CloudKit, 앱 전용 iCloud 폴더)을 쓸 수 없습니다. 그래서 파일 선택 창으로 폴더를 한 번 고르고,
그 접근 권한(security-scoped bookmark)을 저장해 다음 실행에도 씁니다.

고른 폴더는 sori 루트로 맞춥니다(`sync.rs` `sori_root`). sori 안의 recordings를 고르는 실수가 잦아, 고른 폴더를 그대로 쓰던 0.7.8까지는 `sori/recordings/recordings`가 생겼습니다.

| 고른 폴더 | 쓰는 폴더 |
|---|---|
| `sori`, `sori/recordings`, `sori/recordings/<id>` | `sori` (위로 올라가며 sori를 찾음) |
| iCloud Drive | 안의 `sori` |
| 이름을 바꾼 루트(안에 `recordings`가 있음) | 고른 폴더 |
| 그 밖(Documents 등) | 거절하고 저장하지 않음 |

이미 생긴 `sori/recordings/recordings/<id>`, `sori/recordings/deleted/<id>.json`은 동기화할 때 제자리로 옮깁니다(`merge_nested`). 같은 이름이 이미 있으면 덮어쓰지 않고 남겨 둡니다. 받지 않은 iCloud 파일은 읽기 전에 NSFileCoordinator로 받아 옵니다.

## 코드 위치

| 위치 | 역할 |
|---|---|
| `mobile/src/` | 화면(React). 목록 `List.tsx`, 녹음 `Recorder.tsx`, 상세 `Detail.tsx`, 설정 `Settings.tsx`. 전사 묶기와 시간 표시는 데스크톱 코드(`src/markdown.ts`, `src/api.ts`)를 같이 쓴다 |
| `mobile/src-tauri/src/lib.rs` | 화면이 부르는 명령: 목록, 상세, 제목, 메모, 녹음 시작과 멈춤, 동기화 |
| `mobile/src-tauri/src/store.rs` `Store` | 기기 저장소(데스크톱과 같은 폴더 구조, meta.json은 JSON 값 그대로) |
| `mobile/src-tauri/src/sync.rs` `MobileLocal`, `remote` | 동기화 엔진(crates/sori-sync) 연결, 폴더 권한 열기 |
| `mobile/plugin/ios/Sources/SoriNativePlugin.swift` | 녹음 호출, 폴더 고르기와 권한 저장, iCloud 파일 받기 |
| `mobile/plugin/ios/Sources/SegmentedRecorder.swift`, `RecordingFiles.swift` | 구간 녹음, 인터럽션 뒤 이어 녹음, 구간 합치기와 복구(docs/recording-safety.md) |
| `mobile/src/useEdgeSwipeBack.ts`, `App.tsx` `SwipeBack`, `open` | 가장자리 스와이프로 뒤로, 목록 층과 스크롤 위치 옮기기. 미는 동안만 transform을 건다(평소에 걸면 안쪽 fixed 요소의 기준이 바뀐다) |
| `mobile/src/PullToRefresh.tsx`, 플러그인 `haptic` | 당겨서 새로고침. 웹뷰는 문서 전체가 스크롤되고 바운스를 꺼 두어 터치를 직접 다룬다. 고무줄 저항, 살 8개 스피너, 기준선(64px)을 넘을 때 가벼운 진동(웹뷰 `navigator.vibrate`는 iOS에서 안 돼 네이티브 `UIImpactFeedbackGenerator`). 놓으면 동기화가 끝날 때까지(최소 0.7초) 스피너가 머문다 |
| `mobile/src-tauri/src/intents.rs` | 단축어 인텐트가 부르는 C 함수, Live Activity 훅 보관 |
| `mobile/src-tauri/gen/apple/Sources/sori-mobile/RecordingIntents.swift` | 녹음 시작, 시작/멈춤 인텐트와 단축어 목록(`SoriShortcuts`) |
| `mobile/src-tauri/gen/apple/Sources/sori-mobile/RecordingControl.swift` | Rust 호출, Live Activity 띄우고 내리기 |
| `mobile/src-tauri/gen/apple/Shared/` | 앱과 위젯이 함께 쓰는 Live Activity 데이터, 멈춤 인텐트 |
| `mobile/src-tauri/gen/apple/Widgets/SoriWidgets.swift` | Live Activity 화면(잠금 화면, Dynamic Island) |
| `mobile/src/List.tsx` `TagBar`, `Detail.tsx`, `plugin/ios/Sources/Location.swift` | 태그 칩 줄, 태그 편집, 녹음한 곳(docs/organize.md) |
| `mobile/src-tauri/Info.ios.plist` | 마이크 권한 설명, 백그라운드 오디오, Live Activity 사용 |
| `design/logo-ios.svg`, `design/logo-ios-1024.png` | 앱 아이콘. iOS가 모서리를 깎으므로 데스크톱 로고의 여백, 둥근 모서리, 그림자를 뺐다. `pnpm tauri icon ../design/logo-ios-1024.png`로 만들고 알파 채널을 없앤다(투명한 곳은 검게 보인다) |
| `mobile/src-tauri/gen/apple/project.yml` | Xcode 프로젝트. 서명 없이 빌드하도록 `CODE_SIGNING_ALLOWED: NO`. 위젯 확장 타깃 `sori-widgets`와 버전 맞추기 스크립트 |
| `.github/workflows/release.yml` `ios` | 태그를 올리면 `sori-ios.ipa`와 AltStore 소스 `apps.json`을 만들어 Release에 붙인다 |
| `.github/scripts/altstore-source.sh` | 빌드된 앱의 Info.plist에서 버전과 권한을 읽어 `apps.json`을 만든다 |

## 빌드

```sh
cd mobile
pnpm tauri ios build --target aarch64 --ci   # 빌드는 되고 내보내기(서명)에서 멈춘다
# DerivedData의 release-iphoneos/sori.app을 Payload/에 넣고 zip하면 .ipa
```

- Xcode가 기본 개발 도구로 잡혀 있지 않으면(`xcode-select -p`가 CommandLineTools) `DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer`를 줍니다
- 디버그 빌드는 화면을 개발 서버(localhost:1421)에서 읽어, 서버 없이 띄우면 검은 화면이 된다. 화면 확인은 릴리스 빌드로 한다
- `project.yml`을 고친 뒤 `xcodegen generate`를 돌리면 `sori-mobile_iOS/Info.plist`가 project.yml 값으로 덮여 마이크 권한, 버전이 빠집니다. 빌드 때 Tauri가 `Info.ios.plist`를 다시 합치지만, 저장소의 파일은 `git checkout`으로 되돌려 둡니다
- `mobile/plugin/ios/Package.swift`의 swift-tools-version은 5.9 이상이어야 `.iOS(.v17)`을 쓸 수 있다
