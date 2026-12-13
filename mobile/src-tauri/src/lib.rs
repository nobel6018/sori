//! sori iPhone 앱. 녹음과 메모를 하고, 데스크톱이 만든 전사와 요약을 iCloud Drive로 받아 읽는다.
//! 받아 적기와 요약은 하지 않는다(모델이 크고 휴대폰에서 느림).
//! @see docs/mobile.md

mod intents;
mod store;
mod sync;

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Mutex;

use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_sori_native::{FinalizeOutcome, RecorderState, SoriNativeExt};

use store::Store;

type CmdResult<T> = Result<T, String>;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

pub(crate) struct AppState {
    store: Store,
    /// 지금 녹음 중인 녹음 id
    recording: Mutex<Option<String>>,
    /// 지금 구간 파일을 합치고 있는 녹음 id
    finishing: Mutex<HashSet<String>>,
    syncer: sync::Syncer,
}

/// 이 기기의 설정. 동기화 설정(sync.json)과 따로 둔다
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Preferences {
    /// 녹음을 시작할 때 위치를 남긴다(docs/organize.md)
    #[serde(default = "yes")]
    record_location: bool,
    /// 녹음이 끝나면 iPhone에서 바로 미리 전사한다(iOS 26 이상)
    #[serde(default = "yes")]
    preview_transcribe: bool,
    /// 화면의 녹음 버튼으로 시작할 때도 잠금 화면에 Live Activity를 띄운다. 단축어, 동작 버튼은 iOS가 요구하므로 늘 띄운다
    #[serde(default = "yes")]
    in_app_live_activity: bool,
}

fn yes() -> bool {
    true
}

impl Default for Preferences {
    fn default() -> Self {
        Self { record_location: true, preview_transcribe: true, in_app_live_activity: true }
    }
}

fn load_preferences(store: &Store) -> Preferences {
    std::fs::read(store.data_file("preferences.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

#[tauri::command]
fn get_preferences(state: State<AppState>) -> Preferences {
    load_preferences(&state.store)
}

#[tauri::command]
fn set_preferences(state: State<AppState>, preferences: Preferences) -> CmdResult<()> {
    std::fs::write(state.store.data_file("preferences.json"), serde_json::to_vec_pretty(&preferences).map_err(err)?).map_err(err)
}

/// 녹음을 시작한 곳을 따로 받아 남긴다. 최대 약 18초 걸리므로 녹음을 막지 않게 작업 스레드에서 한다
fn record_location(app: &AppHandle, id: &str) {
    let (app, id) = (app.clone(), id.to_string());
    std::thread::spawn(move || {
        let fix = match app.sori_native().current_location() {
            Ok(fix) if fix.found => fix,
            _ => return,
        };
        let now = Utc::now().to_rfc3339();
        let location = json!({ "lat": fix.lat, "lon": fix.lon, "accuracy": fix.accuracy, "place": fix.place, "capturedAt": now });
        let state = app.state::<AppState>();
        if state
            .store
            .update(&id, &mut |m| {
                m["location"] = location.clone();
                m["updatedAt"] = json!(now);
            })
            .is_ok()
        {
            changed(&app, &id);
        }
    });
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RecordingDetail {
    meta: Value,
    transcript: Option<Value>,
    summaries: Vec<Value>,
    audio_path: PathBuf,
    audio_available: bool,
    /// Mac 전사가 아직 없어 iPhone 미리 전사를 보여 준다
    transcript_preview: bool,
}

/// 목록 한 줄. meta에 전사와 오디오가 이 기기에 있는지를 더한다
fn summary_of(store: &Store, mut meta: Value) -> Value {
    let id = meta["id"].as_str().unwrap_or_default().to_string();
    let has_transcript = store.dir(&id).map(|d| d.join("transcript.json").is_file()).unwrap_or(false);
    let has_preview = store.dir(&id).map(|d| d.join("preview-transcript.json").is_file()).unwrap_or(false);
    let audio = store.audio_path(&meta).map(|p| p.is_file()).unwrap_or(false);
    meta["hasTranscript"] = json!(has_transcript);
    meta["hasPreview"] = json!(has_preview);
    meta["audioAvailable"] = json!(audio);
    meta
}

fn changed(app: &AppHandle, id: &str) {
    let _ = app.emit("recording-changed", json!({ "id": id }));
    sync::request(app);
}

#[tauri::command]
fn list_recordings(state: State<AppState>) -> CmdResult<Vec<Value>> {
    Ok(state.store.list().map_err(err)?.into_iter().map(|m| summary_of(&state.store, m)).collect())
}

#[tauri::command]
fn get_recording(state: State<AppState>, id: String) -> CmdResult<RecordingDetail> {
    let meta = state.store.read(&id).map_err(err)?;
    let audio_path = state.store.audio_path(&meta).map_err(err)?;
    // Mac 전사가 오면 그것, 없으면 iPhone 미리 전사
    let (transcript, transcript_preview) = match state.store.transcript(&id).map_err(err)? {
        Some(t) => (Some(t), false),
        None => {
            let preview = state.store.preview_transcript(&id).map_err(err)?;
            let has = preview.is_some();
            (preview, has)
        }
    };
    Ok(RecordingDetail {
        transcript,
        transcript_preview,
        summaries: state.store.summaries(&id).map_err(err)?,
        audio_available: audio_path.is_file(),
        audio_path,
        meta,
    })
}

#[tauri::command]
fn rename_recording(app: AppHandle, state: State<AppState>, id: String, title: String) -> CmdResult<Value> {
    let title = title.trim().to_string();
    if title.is_empty() {
        return Err("제목이 비어 있습니다".into());
    }
    let meta = state
        .store
        .update(&id, &mut |m| {
            m["title"] = json!(title);
            // 사람이 고친 제목은 Mac의 AI 정리가 바꾸지 않는다(docs/organize.md)
            m["titleEditedAt"] = json!(Utc::now().to_rfc3339());
            // 다른 기기와 동시에 고쳤을 때 늦게 고친 쪽을 고르는 기준(docs/sync.md)
            m["updatedAt"] = json!(Utc::now().to_rfc3339());
        })
        .map_err(err)?;
    changed(&app, &id);
    Ok(meta)
}

/// 사람이 태그를 고친다. 고친 시각을 남겨 Mac의 AI 자동 분류가 덮어쓰지 않게 한다(docs/organize.md)
#[tauri::command]
fn set_tags(app: AppHandle, state: State<AppState>, id: String, tags: Vec<String>) -> CmdResult<Value> {
    let tags = sori_sync::tags::normalize_tags(&tags);
    let now = Utc::now().to_rfc3339();
    let meta = state
        .store
        .update(&id, &mut |m| {
            m["tags"] = json!(tags);
            m["tagsEditedAt"] = json!(now);
            m["updatedAt"] = json!(now);
        })
        .map_err(err)?;
    changed(&app, &id);
    Ok(meta)
}

/// iPhone에서 바로 미리 전사한다(iOS 26 SpeechAnalyzer, 화자 없음). Mac 전사가 이미 있으면 하지 않는다.
/// 만들었으면 true. 이 기기에서 못 하면(iOS 26 미만 등) 오류
#[tauri::command]
async fn preview_transcribe(app: AppHandle, id: String) -> CmdResult<bool> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let meta = state.store.read(&id).map_err(err)?;
        if state.store.transcript(&id).map_err(err)?.is_some() {
            return Ok(false);
        }
        let audio = state.store.audio_path(&meta).map_err(err)?;
        if !audio.is_file() {
            return Err("오디오가 이 iPhone에 없습니다".to_string());
        }
        let preview = app.sori_native().transcribe_preview(&audio.to_string_lossy()).map_err(err)?;
        if !preview.available {
            return Err(preview.reason.unwrap_or_else(|| "이 iPhone에서는 미리 전사를 할 수 없습니다".into()));
        }
        // Mac 전사와 같은 모양(transcript.json)으로 두어 화면이 같은 코드로 그린다. 화자는 하나
        let utterances: Vec<Value> = preview
            .utterances
            .iter()
            .map(|u| json!({ "start": u.start, "end": u.end, "speaker": 0, "text": u.text, "lang": "" }))
            .collect();
        let transcript = json!({ "duration": preview.duration, "turns": [], "utterances": utterances, "origins": {}, "preview": true });
        state.store.save_preview_transcript(&id, &transcript).map_err(err)?;
        let _ = app.emit("recording-changed", json!({ "id": id }));
        Ok(true)
    })
    .await
    .map_err(err)?
}

/// 당겨서 새로고침의 진동. 실패해도 화면은 그대로 둔다.
/// 동기 명령으로 두면 메인 스레드가 Swift 답을 기다리고, Swift는 메인 스레드에서 진동하려고 기다려 앱이 멈춘다(0.9.6)
#[tauri::command]
async fn haptic(app: AppHandle) {
    let _ = tauri::async_runtime::spawn_blocking(move || app.sori_native().haptic()).await;
}

/// iOS 알림창으로 묻는다. 웹뷰의 window.confirm은 iOS에서 창 없이 늘 false라 쓰지 않는다
#[tauri::command]
async fn confirm_dialog(app: AppHandle, title: String, message: Option<String>, ok: String, destructive: bool) -> CmdResult<bool> {
    tauri::async_runtime::spawn_blocking(move || {
        app.sori_native().confirm(&title, message.as_deref(), &ok, destructive).map_err(err)
    })
    .await
    .map_err(err)?
}

/// 지도 같은 바깥 링크를 연다. 화면(WebView) 안에서 열면 앱 화면이 그 페이지로 바뀐다
#[tauri::command]
async fn open_url(app: AppHandle, url: String) -> CmdResult<()> {
    if !url.starts_with("https://") {
        return Err("https 링크만 엽니다".into());
    }
    tauri::async_runtime::spawn_blocking(move || app.sori_native().open_url(&url).map_err(err))
        .await
        .map_err(err)?
}

#[tauri::command]
fn delete_recording(app: AppHandle, state: State<AppState>, id: String) -> CmdResult<()> {
    if state.recording.lock().unwrap().as_deref() == Some(id.as_str()) {
        return Err("녹음 중인 항목은 지울 수 없습니다".into());
    }
    if state.finishing.lock().unwrap().contains(&id) {
        return Err("녹음 파일을 저장하는 중입니다. 끝난 뒤 지워 주세요".into());
    }
    state.store.delete(&id).map_err(err)?;
    sync::request(&app);
    Ok(())
}

/// 메모나 북마크(글이 빈 메모)를 더한다. time이 없으면 지금 녹음한 시간.
/// 네이티브(Swift)를 부르는 명령은 모두 async + spawn_blocking이다. 동기 명령은 메인 스레드에서 돌아,
/// 메인 스레드에서 답하는 Swift 쪽과 서로 기다리며 앱이 멈췄다(0.6.0 녹음 화면이 0:00에서 멈춤)
#[tauri::command]
async fn add_note(app: AppHandle, id: String, time: Option<f64>, text: String) -> CmdResult<Value> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let time = match time {
            Some(t) => t.max(0.0),
            None => app.sori_native().recorder_state().map(|s| s.time).unwrap_or(0.0),
        };
        let device = sync::device_id(&state.store);
        let note = json!({ "time": time, "text": text.trim(), "id": uuid::Uuid::new_v4().to_string(), "device": device });
        let meta = state
            .store
            .update(&id, &mut |m| {
                if !m["notes"].is_array() {
                    m["notes"] = json!([]);
                }
                let notes = m["notes"].as_array_mut().unwrap();
                let at = notes.partition_point(|n| n["time"].as_f64().unwrap_or(0.0) <= time);
                notes.insert(at, note.clone());
            })
            .map_err(err)?;
        changed(&app, &id);
        Ok(meta)
    })
    .await
    .map_err(err)?
}

#[tauri::command]
fn delete_note(app: AppHandle, state: State<AppState>, id: String, note_id: String) -> CmdResult<Value> {
    let meta = state
        .store
        .update(&id, &mut |m| {
            if let Some(notes) = m["notes"].as_array_mut() {
                notes.retain(|n| n["id"].as_str() != Some(note_id.as_str()));
            }
        })
        .map_err(err)?;
    changed(&app, &id);
    Ok(meta)
}

/// 녹음을 시작한다. 화면의 녹음 버튼과 단축어, 동작 버튼(intents.rs)이 함께 쓴다.
/// from_intent: 단축어, 동작 버튼에서 왔다. 앱이 백그라운드에 있으니 오디오 세션을 섞어서 켠다
/// 메인 스레드에서 부르면 안 된다(add_note 설명 참고)
pub(crate) fn begin_recording(app: &AppHandle, from_intent: bool) -> CmdResult<Value> {
    let state = app.state::<AppState>();
    // 화면 버튼과 동작 버튼이 겹쳐 눌려도 하나만 시작하도록, 확인과 자리 잡기를 한 번에 한다
    let (meta, id) = {
        let mut current = state.recording.lock().unwrap();
        if current.is_some() {
            return Err("이미 녹음 중입니다".to_string());
        }
        let title = format!("녹음 {}", chrono::Local::now().format("%Y-%m-%d %H:%M"));
        let meta = state.store.create_recording(&title).map_err(err)?;
        let id = meta["id"].as_str().unwrap_or_default().to_string();
        *current = Some(id.clone());
        (meta, id)
    };
    // Live Activity를 녹음보다 먼저 띄운다. 앱 밖(동작 버튼)에서 시작할 때 iOS는 Live Activity가 떠 있어야
    // 백그라운드에서 오디오 세션을 켜 준다. 단축어는 인텐트 안에서 이미 띄웠고, 여기서는 화면 버튼일 때 띄운다.
    // 화면 버튼이면 Live Activity 없이도 녹음되므로 못 띄워도 이어 간다
    // 화면 버튼이면 설정에서 끌 수 있다(앱 안에서 시작한 녹음은 Live Activity 없이도 백그라운드에서 이어진다)
    let prefs = load_preferences(&state.store);
    let activity = if from_intent || prefs.in_app_live_activity {
        intents::activity_started()
    } else {
        Ok(())
    };
    let started = state
        .store
        .audio_path(&meta)
        .map_err(err)
        .and_then(|path| app.sori_native().start_recording(&path.to_string_lossy(), from_intent).map_err(err));
    if let Err(e) = started {
        intents::activity_stopped();
        *state.recording.lock().unwrap() = None;
        let _ = state.store.delete(&id);
        return Err(match activity {
            Ok(()) => e,
            Err(why) => format!("{e} (Live Activity를 띄우지 못했습니다: {why})"),
        });
    }
    let _ = app.emit("recorder-changed", json!({ "id": id }));
    if prefs.record_location {
        record_location(app, &id);
    }
    Ok(meta)
}

/// 녹음을 멈추고 바로 동기화한다. 화면의 멈춤 버튼, Live Activity 멈춤 버튼, 동작 버튼이 함께 쓴다
pub(crate) fn end_recording(app: &AppHandle) -> CmdResult<Value> {
    let state = app.state::<AppState>();
    let id = state.recording.lock().unwrap().clone().ok_or("녹음 중이 아닙니다")?;
    let stopped = app.sori_native().stop_recording().map_err(err)?;
    let device = sync::device_id(&state.store);
    let gap_notes: Vec<Value> = stopped
        .gaps
        .iter()
        .map(|g| json!({ "time": g.time, "text": gap_note_text(&g.reason, g.seconds), "id": uuid::Uuid::new_v4().to_string(), "device": device }))
        .collect();
    // 녹음 중 표시를 내리기 전에 "합치는 중"으로 바꿔, 그 사이 동기화가 아직 없는 audio.m4a를 찾지 않게 한다
    let meta = state
        .store
        .update(&id, &mut |m| {
            m["status"] = json!("finishing");
            m["duration"] = json!(stopped.duration);
            // 오디오는 끊긴 곳을 이어 붙여 시간이 건너뛴 걸 알 수 없다. 그 자리에 메모를 남긴다(docs/recording-safety.md)
            if !gap_notes.is_empty() {
                if !m["notes"].is_array() {
                    m["notes"] = json!([]);
                }
                let notes = m["notes"].as_array_mut().unwrap();
                for note in &gap_notes {
                    let time = note["time"].as_f64().unwrap_or(0.0);
                    let at = notes.partition_point(|n| n["time"].as_f64().unwrap_or(0.0) <= time);
                    notes.insert(at, note.clone());
                }
            }
        })
        .map_err(err)?;
    *state.recording.lock().unwrap() = None;
    intents::activity_stopped();
    let _ = app.emit("recorder-changed", json!({ "id": id }));
    let _ = app.emit("recording-changed", json!({ "id": id }));
    // 합치기는 수십 초 걸릴 수 있어 멈춤(동작 버튼 인텐트)을 붙잡지 않는다
    finish_in_background(app, id);
    Ok(meta)
}

/// 녹음이 멈췄던 곳에 남기는 메모. "통화로 녹음이 2분 10초 멈췄습니다"
fn gap_note_text(reason: &str, seconds: f64) -> String {
    let total = seconds.round() as u64;
    let (m, s) = (total / 60, total % 60);
    let length = match (m, s) {
        (0, s) => format!("{s}초"),
        (m, 0) => format!("{m}분"),
        (m, s) => format!("{m}분 {s}초"),
    };
    format!("{reason}{} 녹음이 {length} 멈췄습니다", euro(reason))
}

/// 조사 "로"와 "으로". 받침이 없거나 ㄹ이면 "로"
fn euro(word: &str) -> &'static str {
    match word.chars().last().map(|c| c as u32) {
        Some(c @ 0xAC00..=0xD7A3) => match (c - 0xAC00) % 28 {
            0 | 8 => "로",
            _ => "으로",
        },
        _ => "로",
    }
}

#[cfg(test)]
mod gap_note_tests {
    use super::*;

    #[test]
    fn 빠진_구간_메모는_이유와_길이를_적는다() {
        assert_eq!(gap_note_text("통화", 130.4), "통화로 녹음이 2분 10초 멈췄습니다");
        assert_eq!(gap_note_text("통화", 45.0), "통화로 녹음이 45초 멈췄습니다");
        assert_eq!(gap_note_text("다른 앱 소리", 120.0), "다른 앱 소리로 녹음이 2분 멈췄습니다");
    }

    #[test]
    fn 받침에_따라_로와_으로를_고른다() {
        assert_eq!(euro("오디오 서비스 재시작"), "으로");
        assert_eq!(euro("녹음 오류"), "로");
        assert_eq!(euro("서울"), "로");
    }
}

/// 녹음 구간 파일을 audio.m4a로 합치고 올린다. @see docs/recording-safety.md
pub(crate) fn finish_in_background(app: &AppHandle, id: String) {
    let app = app.clone();
    std::thread::spawn(move || {
        let state = app.state::<AppState>();
        // 시작할 때 복구와 멈춤이 겹쳐도 한 번만 합친다
        if !state.finishing.lock().unwrap().insert(id.clone()) {
            return;
        }
        let result = finish_recording(&app, &id);
        state.finishing.lock().unwrap().remove(&id);
        if let Err(e) = result {
            // 구간 파일은 남아 있다. 다음에 앱을 켤 때 다시 합친다
            eprintln!("sori: 녹음 {id}를 합치지 못했습니다: {e}");
            let _ = state.store.update(&id, &mut |m| m["finishError"] = json!(e));
            let _ = app.emit("recording-changed", json!({ "id": id }));
        }
    });
}

fn finish_recording(app: &AppHandle, id: &str) -> CmdResult<()> {
    let state = app.state::<AppState>();
    let meta = state.store.read(id).map_err(err)?;
    let path = state.store.audio_path(&meta).map_err(err)?;
    let finalized = app.sori_native().finalize_recording(&path.to_string_lossy()).map_err(err)?;
    let recorded = meta["duration"].as_f64().unwrap_or(0.0);
    state
        .store
        .update(id, &mut |m| {
            let obj = m.as_object_mut().expect("meta는 객체");
            obj.remove("finishError");
            match finalized.outcome {
                FinalizeOutcome::Done => {
                    obj.insert("status".into(), json!("new"));
                    obj.insert("duration".into(), json!(if finalized.duration > 0.0 { finalized.duration } else { recorded }));
                }
                FinalizeOutcome::Empty => {
                    obj.insert("status".into(), json!("failed"));
                    obj.insert("error".into(), json!("녹음된 소리가 없습니다"));
                }
                FinalizeOutcome::Broken => {
                    obj.insert("status".into(), json!("failed"));
                    obj.insert("error".into(), json!("녹음이 중간에 끊겨 오디오 파일을 읽을 수 없습니다"));
                }
            }
        })
        .map_err(err)?;
    // 녹음은 이 기기에만 있는 동안 잃을 수 있어(앱 서명 만료 등) 바로 올린다
    changed(app, id);
    Ok(())
}

pub(crate) fn is_recording(app: &AppHandle) -> bool {
    app.state::<AppState>().recording.lock().unwrap().is_some()
}

#[tauri::command]
async fn start_recording(app: AppHandle) -> CmdResult<Value> {
    tauri::async_runtime::spawn_blocking(move || begin_recording(&app, false)).await.map_err(err)?
}

#[tauri::command]
async fn stop_recording(app: AppHandle) -> CmdResult<Value> {
    tauri::async_runtime::spawn_blocking(move || end_recording(&app)).await.map_err(err)?
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Recorder {
    id: Option<String>,
    #[serde(flatten)]
    state: RecorderState,
}

#[tauri::command]
async fn recorder_state(app: AppHandle) -> CmdResult<Recorder> {
    tauri::async_runtime::spawn_blocking(move || {
        let id = app.state::<AppState>().recording.lock().unwrap().clone();
        let native = if id.is_some() { app.sori_native().recorder_state().unwrap_or_default() } else { RecorderState::default() };
        Recorder { id, state: native }
    })
    .await
    .map_err(err)
}

#[tauri::command]
fn sync_status(state: State<AppState>) -> sync::SyncStatus {
    state.syncer.status()
}

#[tauri::command]
fn sync_now(app: AppHandle) {
    sync::request_now(&app);
}

/// iCloud Drive에서 동기화 폴더를 고른다. 취소하면 false
#[tauri::command]
async fn choose_icloud_folder(app: AppHandle) -> CmdResult<bool> {
    tauri::async_runtime::spawn_blocking(move || {
        let Some(folder) = app.sori_native().pick_folder().map_err(err)? else { return Ok(false) };
        // sori 폴더가 아니면 저장하지 않는다. 고른 권한은 이미 저장됐으니 지운다
        if let Err(e) = sync::sori_root(std::path::Path::new(&folder.path)) {
            let _ = app.sori_native().forget_folder();
            return Err(e.to_string());
        }
        let state = app.state::<AppState>();
        sync::save_settings(&state.store, &sync::SyncSettings { provider: sync::Provider::Icloud }).map_err(err)?;
        sync::request(&app);
        Ok(true)
    })
    .await
    .map_err(err)?
}

/// 동기화를 끄고 이 기기에만 저장한다. 이미 받은 녹음은 남는다
#[tauri::command]
async fn use_local_only(app: AppHandle) -> CmdResult<()> {
    tauri::async_runtime::spawn_blocking(move || {
        app.sori_native().forget_folder().map_err(err)?;
        sync::save_settings(&app.state::<AppState>().store, &sync::SyncSettings { provider: sync::Provider::Local }).map_err(err)?;
        sync::set_status(&app, |s| *s = sync::SyncStatus::default());
        Ok(())
    })
    .await
    .map_err(err)?
}

#[tauri::command]
async fn download_audio(app: AppHandle, id: String) -> CmdResult<()> {
    tauri::async_runtime::spawn_blocking(move || sync::fetch_audio(&app, &id).map_err(|e| format!("{e:#}")))
        .await
        .map_err(err)?
}

/// 지금 받고 있는 오디오들. 상세 화면과 목록이 처음 열릴 때 읽는다
#[tauri::command]
fn audio_downloads(state: State<'_, AppState>) -> Vec<sync::AudioProgress> {
    state.syncer.downloads()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_sori_native::init())
        .setup(|app| {
            let store = Store::new(app.path().app_data_dir()?)?;
            // 녹음 도중 앱이 꺼졌거나 합치기를 마치지 못했으면 구간 파일이 남아 있다. 합치는 중으로 두고 아래에서 다시 합친다
            let mut unfinished = Vec::new();
            for meta in store.list()? {
                if matches!(meta["status"].as_str(), Some("recording") | Some("finishing")) {
                    if let Some(id) = meta["id"].as_str() {
                        store.update(id, &mut |m| m["status"] = json!("finishing"))?;
                        unfinished.push(id.to_string());
                    }
                }
            }
            // 녹음 도중 앱이 꺼졌으면 Live Activity만 남아 있다
            intents::activity_stopped();
            app.manage(AppState {
                store,
                recording: Mutex::new(None),
                finishing: Mutex::new(HashSet::new()),
                syncer: sync::Syncer::new(),
            });
            for id in unfinished {
                finish_in_background(app.handle(), id);
            }
            sync::start(app.handle().clone());
            // 단축어가 앱을 띄웠으면 이 시점부터 녹음을 시작할 수 있다
            intents::set_app(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_recordings,
            get_recording,
            rename_recording,
            set_tags,
            open_url,
            haptic,
            confirm_dialog,
            get_preferences,
            set_preferences,
            preview_transcribe,
            delete_recording,
            add_note,
            delete_note,
            start_recording,
            stop_recording,
            recorder_state,
            sync_status,
            sync_now,
            choose_icloud_folder,
            use_local_only,
            download_audio,
            audio_downloads,
        ])
        .run(tauri::generate_context!())
        .expect("error while running sori");
}

#[cfg(test)]
mod tests {
    /// 동기 명령은 메인 스레드에서 돈다. 거기서 Swift를 부르면 Swift가 메인 스레드를 기다려 앱이 멈춘다(0.6.0, 0.9.6).
    /// 명령 본문에 sori_native()가 있으면 async여야 한다
    #[test]
    fn 네이티브를_부르는_명령은_모두_async다() {
        let src = include_str!("lib.rs");
        // 이 테스트 자신은 빼고 본다
        let src = &src[..src.find("#[cfg(test)]").unwrap()];
        let mut offenders = Vec::new();
        let mut rest = src;
        while let Some(at) = rest.find("#[tauri::command]") {
            rest = &rest[at + "#[tauri::command]".len()..];
            let sig_end = rest.find('{').unwrap_or(rest.len());
            let sig = rest[..sig_end].trim();
            let body_end = rest.find("\n}\n").unwrap_or(rest.len());
            if !sig.starts_with("async fn") && rest[..body_end].contains("sori_native()") {
                offenders.push(sig.lines().next().unwrap_or("").to_string());
            }
        }
        assert!(offenders.is_empty(), "동기 명령에서 Swift를 부릅니다: {offenders:?}");
    }
}
