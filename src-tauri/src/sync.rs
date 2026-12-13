//! 데스크톱 동기화 연결: 설정, 주기 실행, 오디오 압축, 화면 알림.
//! 동기화 규칙은 crates/sori-sync에 있다. @see docs/sync.md

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::Mutex;
use std::time::Duration;

use chrono::{DateTime, Utc};
use eyre::{eyre, Result, WrapErr};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sori_sync::{AudioUpload, FolderRemote, Local, Remote};
use tauri::{AppHandle, Emitter, Manager};

use crate::store::{Recording, Status, Store};
use crate::AppState;

/// 아무 변화가 없어도 이 간격으로 다른 기기의 변경을 확인한다. 폴더 목록만 비교해 부담이 작다
const INTERVAL: Duration = Duration::from_secs(30);
/// 변경 요청이 몰려 오면(메모 여러 개 등) 잠깐 기다렸다 한 번에 맞춘다
const DEBOUNCE: Duration = Duration::from_secs(3);

/// 동기화 위치. iCloud Drive는 운영체제가 동기화하는 폴더를 쓴다(FolderRemote).
/// 동기화는 macOS에서만 쓰고 Windows는 이 기기에만 저장한다(2026-10-29 결정)
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Provider {
    Icloud,
    /// 이 기기에만 저장. 모르는 값(0.5.1의 "onedrive" 등)도 여기로 읽어, 설정 파일 전체가 기본값으로 돌아가지 않게 한다.
    /// serde(other)는 마지막 변형에만 붙일 수 있어 맨 뒤에 둔다
    #[default]
    #[serde(other)]
    Local,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncSettings {
    #[serde(default)]
    pub provider: Provider,
    /// 고른 클라우드 안의 sori 폴더. None이면 기본 위치(default_folder)
    #[serde(default)]
    pub folder: Option<PathBuf>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncStatus {
    pub provider: Provider,
    pub running: bool,
    pub last_sync: Option<DateTime<Utc>>,
    /// 마지막 동기화가 실패했거나 일부 녹음을 맞추지 못한 이유
    pub error: Option<String>,
    /// 지금 하는 일(오디오 올리는 중 등)
    pub message: Option<String>,
}

pub struct Syncer {
    /// true면 사용자가 누른 "지금 동기화"라 모으지 않고 바로 맞춘다
    trigger: Mutex<Option<mpsc::Sender<bool>>>,
    status: Mutex<SyncStatus>,
    /// 받고 있는 오디오. 화면을 나갔다 들어와도 진행 막대를 이어 그린다
    downloads: Mutex<HashMap<String, AudioProgress>>,
}

impl Syncer {
    pub fn new() -> Self {
        Self { trigger: Mutex::new(None), status: Mutex::new(SyncStatus::default()), downloads: Mutex::new(HashMap::new()) }
    }

    pub fn downloads(&self) -> Vec<AudioProgress> {
        self.downloads.lock().unwrap().values().cloned().collect()
    }

    pub fn is_downloading(&self, id: &str) -> bool {
        self.downloads.lock().unwrap().contains_key(id)
    }

    pub fn status(&self) -> SyncStatus {
        self.status.lock().unwrap().clone()
    }
}

/// 기본 sori 폴더(iCloud Drive 안). macOS가 아니면 None
pub fn default_folder(provider: Provider, home: &Path) -> Option<PathBuf> {
    match provider {
        Provider::Icloud if cfg!(target_os = "macos") => Some(home.join("Library/Mobile Documents/com~apple~CloudDocs/sori")),
        _ => None,
    }
}

/// 설정에 맞는 클라우드와 그 구분값. 로컬 전용이면 None
pub fn remote_for(settings: &SyncSettings, home: &Path) -> Result<Option<(Box<dyn Remote>, String)>> {
    let (name, hint) = match settings.provider {
        Provider::Local => return Ok(None),
        Provider::Icloud if cfg!(target_os = "macos") => ("iCloud Drive", "시스템 설정 > Apple 계정 > iCloud에서 iCloud Drive를 켜 주세요"),
        Provider::Icloud => return Err(eyre!("동기화는 macOS에서만 씁니다. Windows는 이 기기에만 저장합니다")),
    };
    let folder = settings
        .folder
        .clone()
        .or_else(|| default_folder(settings.provider, home))
        .ok_or_else(|| eyre!("{name} 폴더를 찾지 못했습니다. {hint}"))?;
    // sori 폴더는 만들어 주지만, 그 위의 클라우드 폴더가 없으면 클라우드 앱이 꺼져 있는 것이다
    let drive = folder.parent().ok_or_else(|| eyre!("{name} 폴더 경로가 잘못됐습니다"))?;
    if !drive.is_dir() {
        return Err(eyre!("{name} 폴더가 없습니다: {}. {hint}", drive.display()));
    }
    std::fs::create_dir_all(&folder).wrap_err_with(|| format!("폴더를 만들지 못했습니다: {}", folder.display()))?;
    let key = format!("{name}:{}", folder.display());
    Ok(Some((Box::new(FolderRemote::new(folder)), key)))
}

/// 동기화를 곧 한 번 하게 한다. 로컬 전용이면 아무것도 하지 않는다
pub fn request(app: &AppHandle) {
    send(app, false);
}

/// 사용자가 누른 동기화. 변경을 모으는 대기 없이 바로 맞춘다
pub fn request_now(app: &AppHandle) {
    send(app, true);
}

fn send(app: &AppHandle, now: bool) {
    if let Some(tx) = app.state::<AppState>().syncer.trigger.lock().unwrap().as_ref() {
        let _ = tx.send(now);
    }
}

/// 앱이 켜져 있는 동안 동기화를 돌리는 스레드
pub fn start(app: AppHandle) {
    let (tx, rx) = mpsc::channel::<bool>();
    *app.state::<AppState>().syncer.trigger.lock().unwrap() = Some(tx);
    std::thread::spawn(move || {
        // 켜자마자 한 번 맞춘다
        let mut first = true;
        loop {
            if !first {
                match rx.recv_timeout(INTERVAL) {
                    Ok(now) => {
                        // 메모를 여러 개 남기는 등 변경이 몰리면 잠깐 모았다 한 번에 맞춘다. 그 사이 "지금"이 오면 바로 간다
                        if !now {
                            let deadline = std::time::Instant::now() + DEBOUNCE;
                            while let Some(left) = deadline.checked_duration_since(std::time::Instant::now()) {
                                match rx.recv_timeout(left) {
                                    Ok(true) | Err(mpsc::RecvTimeoutError::Timeout) => break,
                                    Ok(false) => continue,
                                    Err(mpsc::RecvTimeoutError::Disconnected) => return,
                                }
                            }
                        }
                        while rx.try_recv().is_ok() {}
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(mpsc::RecvTimeoutError::Disconnected) => return,
                }
            }
            first = false;
            run_once(&app);
        }
    });
}

fn set_status(app: &AppHandle, change: impl FnOnce(&mut SyncStatus)) {
    let state = app.state::<AppState>();
    let status = {
        let mut s = state.syncer.status.lock().unwrap();
        change(&mut s);
        s.clone()
    };
    let _ = app.emit("sync-status", status);
}

fn run_once(app: &AppHandle) {
    let state = app.state::<AppState>();
    let settings = state.store.get_settings(&state.home);
    let provider = settings.sync.provider;
    let remote = match remote_for(&settings.sync, &state.home) {
        Ok(Some(r)) => r,
        Ok(None) => {
            set_status(app, |s| *s = SyncStatus { provider, ..Default::default() });
            return;
        }
        Err(e) => {
            set_status(app, |s| {
                s.provider = provider;
                s.running = false;
                s.error = Some(format!("{e:#}"));
            });
            return;
        }
    };
    set_status(app, |s| {
        s.provider = provider;
        s.running = true;
        s.message = None;
    });
    let local = DesktopLocal::new(app);
    let progress_app = app.clone();
    let progress = move |done: u64, total: u64| {
        // 큰 오디오를 올릴 때만 의미가 있다. 1MB 단위로만 알린다
        if done % (1 << 20) < (1 << 16) || done == total {
            let message = if total > 0 {
                format!("오디오 올리는 중 {} / {}MB", done >> 20, (total >> 20).max(1))
            } else {
                format!("오디오 올리는 중 {}MB", done >> 20)
            };
            set_status(&progress_app, |s| s.message = Some(message));
        }
    };
    let (remote, key) = remote;
    let result = sori_sync::sync(&local, remote.as_ref(), &key, &state.store.data_file("sync-state.json"), &progress);
    match result {
        Ok(report) => {
            let changed = report.downloaded + report.deleted_local > 0;
            set_status(app, |s| {
                s.running = false;
                s.message = None;
                s.last_sync = Some(Utc::now());
                s.error = (!report.errors.is_empty()).then(|| report.errors.join("\n"));
            });
            if changed {
                let _ = app.emit("recordings-synced", ());
            }
            process_new_arrivals(app);
        }
        Err(e) => set_status(app, |s| {
            s.running = false;
            s.message = None;
            s.error = Some(format!("{e:#}"));
        }),
    }
}

/// 다른 기기(휴대폰 등)에서 온, 아직 받아 적지 않은 녹음을 자동 처리 설정에 따라 처리한다.
/// 오디오는 처리할 때 받는다(process_recording)
fn process_new_arrivals(app: &AppHandle) {
    let state = app.state::<AppState>();
    let settings = state.store.get_settings(&state.home);
    if !settings.auto_process || crate::models::check(&settings.models).is_err() {
        return;
    }
    let Ok(list) = state.store.list() else { return };
    for r in list {
        let from_elsewhere = r.status == Status::New && r.error.is_none() && !state.store.audio_path(&r).is_ok_and(|p| p.is_file());
        if !from_elsewhere || state.cancels.lock().unwrap().contains_key(&r.id) {
            continue;
        }
        let app = app.clone();
        let request = crate::ProcessRequest {
            id: r.id.clone(),
            num_speakers: None,
            languages: settings.default_languages.clone(),
            diarize: None,
        };
        tauri::async_runtime::spawn(async move {
            let _ = crate::run_processing(app, request).await;
        });
    }
}

/// 오디오 받기 진행. 화면에 "audio-download" 이벤트로 보낸다(iPhone 앱과 같은 형식, src/audioDownload.ts)
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioProgress {
    pub id: String,
    /// icloud: iCloud가 이 Mac으로 내려받는 중, copy: 녹음 폴더로 옮기는 중, done, failed
    pub phase: &'static str,
    pub done: u64,
    pub total: u64,
    pub error: Option<String>,
}

fn report_audio(app: &AppHandle, progress: AudioProgress) {
    let state = app.state::<AppState>();
    let mut downloads = state.syncer.downloads.lock().unwrap();
    if matches!(progress.phase, "done" | "failed") {
        downloads.remove(&progress.id);
    } else {
        downloads.insert(progress.id.clone(), progress.clone());
    }
    drop(downloads);
    let _ = app.emit("audio-download", progress);
}

/// 클라우드에서 이 녹음의 오디오를 받는다. 받은 경로를 돌려준다. @see docs/sync.md
pub fn fetch_audio(app: &AppHandle, id: &str) -> Result<PathBuf> {
    uuid::Uuid::parse_str(id).map_err(|_| eyre!("잘못된 녹음 id입니다: {id}"))?;
    report_audio(app, AudioProgress { id: id.to_string(), phase: "icloud", done: 0, total: 0, error: None });
    let result = fetch_audio_inner(app, id);
    let failed = result.as_ref().err().map(|e| format!("{e:#}"));
    let phase = if failed.is_some() { "failed" } else { "done" };
    report_audio(app, AudioProgress { id: id.to_string(), phase, done: 0, total: 0, error: failed });
    if result.is_ok() {
        let _ = app.emit("recording-changed", crate::RecordingChanged { id: id.to_string() });
    }
    result
}

fn fetch_audio_inner(app: &AppHandle, id: &str) -> Result<PathBuf> {
    let state = app.state::<AppState>();
    let settings = state.store.get_settings(&state.home);
    let (remote, _) = remote_for(&settings.sync, &state.home)?.ok_or_else(|| eyre!("오디오 파일이 없습니다. 동기화가 꺼져 있어 받아 올 수도 없습니다"))?;
    let name = sori_sync::remote_audio_name(remote.as_ref(), id)?.ok_or_else(|| eyre!("클라우드에 이 녹음의 오디오가 아직 없습니다"))?;
    if let Some(root) = settings.sync.folder.clone().or_else(|| default_folder(settings.sync.provider, &state.home)) {
        materialize_with_progress(app, id, &root.join("recordings").join(id).join(&name))?;
    }
    let local = DesktopLocal::new(app);
    let event_app = app.clone();
    let event_id = id.to_string();
    let progress = move |done: u64, total: u64| {
        report_audio(&event_app, AudioProgress { id: event_id.clone(), phase: "copy", done, total, error: None });
    };
    sori_sync::download_audio(&local, remote.as_ref(), id, &progress)
}

/// macOS는 받지 않은 iCloud 파일(dataless)을 처음 읽을 때 파일 전체를 받을 때까지 멈춘다. 복사 진행은 그 뒤에야 오므로,
/// 첫 바이트를 읽어 받기를 시작하고 그동안 디스크에 할당된 블록 수로 받은 양을 0.5초마다 알린다.
/// 블록이 끝까지 0이면 화면은 받은 양 없이 움직이는 막대를 그린다. Windows는 블록 수를 읽지 않는다
fn materialize_with_progress(app: &AppHandle, id: &str, source: &Path) -> Result<()> {
    let total = std::fs::metadata(source).map(|m| m.len()).unwrap_or(0);
    let downloaded = || -> u64 {
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            std::fs::metadata(source).map(|m| (m.blocks() * 512).min(total)).unwrap_or(0)
        }
        #[cfg(not(unix))]
        {
            0
        }
    };
    let report = |done: u64| report_audio(app, AudioProgress { id: id.to_string(), phase: "icloud", done, total, error: None });
    report(downloaded());
    let finished = AtomicBool::new(false);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            while !finished.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(500));
                if !finished.load(Ordering::Relaxed) {
                    report(downloaded());
                }
            }
        });
        let result = (|| -> Result<()> {
            use std::io::Read;
            let mut file = std::fs::File::open(source).wrap_err_with(|| format!("iCloud 오디오를 열지 못했습니다: {}", source.display()))?;
            let mut byte = [0u8; 1];
            file.read(&mut byte).wrap_err("iCloud에서 오디오를 받지 못했습니다")?;
            Ok(())
        })();
        finished.store(true, Ordering::Relaxed);
        result
    })
}

/// 이 기기의 고정 id. 처음 부르면 만든다
pub fn device_id(store: &Store) -> String {
    let path = store.data_file("device-id");
    if let Ok(id) = std::fs::read_to_string(&path) {
        if !id.trim().is_empty() {
            return id.trim().to_string();
        }
    }
    let id = uuid::Uuid::new_v4().to_string();
    let _ = std::fs::write(&path, &id);
    id
}

/// 데스크톱 저장소(Store)를 동기화 엔진에 잇는다. app이 없으면(테스트) 화면 알림과 처리 중 확인을 건너뛴다
struct DesktopLocal<'a> {
    store: &'a Store,
    app: Option<&'a AppHandle>,
    device: String,
}

impl<'a> DesktopLocal<'a> {
    fn new(app: &'a AppHandle) -> Self {
        let store = &app.state::<AppState>().inner().store;
        Self { store, app: Some(app), device: device_id(store) }
    }

    fn store(&self) -> &Store {
        self.store
    }
}

impl Local for DesktopLocal<'_> {
    fn device_id(&self) -> String {
        self.device.clone()
    }

    fn recording_ids(&self) -> Result<Vec<String>> {
        self.store().ids()
    }

    fn recording_dir(&self, id: &str) -> PathBuf {
        self.store().recording_dir(id).unwrap_or_default()
    }

    fn is_busy(&self, id: &str) -> bool {
        if self.app.is_some_and(|app| app.state::<AppState>().cancels.lock().unwrap().contains_key(id)) {
            return true;
        }
        self.store.get(id).map_or(true, |r| matches!(r.status, Status::Recording | Status::Processing))
    }

    fn read_meta(&self, id: &str) -> Result<Value> {
        self.store().read_raw(id)
    }

    fn update_meta(&self, id: &str, change: &mut dyn FnMut(&mut Value)) -> Result<Value> {
        let value = self.store().update_raw(id, change)?;
        if let Some(app) = self.app {
            let _ = app.emit("recording-changed", crate::RecordingChanged { id: id.to_string() });
        }
        Ok(value)
    }

    fn create_recording(&self, id: &str, meta: Value) -> Result<()> {
        self.store().create_raw(id, meta)
    }

    fn delete_recording(&self, id: &str) -> Result<()> {
        self.store().delete(id)
    }

    fn prepare_audio(&self, id: &str, source: &Path) -> Result<AudioUpload> {
        let ext = source.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        if COMPRESSED.contains(&ext.as_str()) {
            return Ok(AudioUpload { path: source.to_path_buf(), ext, temporary: false });
        }
        if let Some(app) = self.app {
            set_status(app, |s| s.message = Some("오디오 압축하는 중".into()));
        }
        let tmp = std::env::temp_dir().join(format!("sori-upload-{id}-{}", uuid::Uuid::new_v4().simple()));
        compress(source, &tmp)
    }

    fn transcript_arrived(&self, id: &str) -> Result<()> {
        self.store().update(id, |r: &mut Recording| {
            if matches!(r.status, Status::New | Status::Failed) {
                r.status = Status::Done;
                r.error = None;
            }
        })?;
        Ok(())
    }
}

/// 다시 압축하지 않고 그대로 올리는 형식
const COMPRESSED: &[&str] = &["m4a", "mp4", "aac", "mp3", "ogg", "oga", "opus", "flac", "webm", "mka", "mkv"];

/// macOS: 운영체제의 afconvert로 AAC(m4a, 모노 48kbps). 1시간에 약 22MB
#[cfg(target_os = "macos")]
fn compress(source: &Path, tmp: &Path) -> Result<AudioUpload> {
    let dest = tmp.with_extension("m4a");
    let output = std::process::Command::new("/usr/bin/afconvert")
        .args(["-f", "m4af", "-d", "aac", "-b", "48000", "-c", "1"])
        .arg(source)
        .arg(&dest)
        .output()
        .wrap_err("afconvert를 실행하지 못했습니다")?;
    if !output.status.success() {
        let _ = std::fs::remove_file(&dest);
        return Err(eyre!("오디오를 압축하지 못했습니다: {}", String::from_utf8_lossy(&output.stderr).trim()));
    }
    Ok(AudioUpload { path: dest, ext: "m4a".into(), temporary: true })
}

#[cfg(not(target_os = "macos"))]
fn compress(_: &Path, _: &Path) -> Result<AudioUpload> {
    Err(eyre!("동기화는 macOS에서만 씁니다"))
}

// 동기화는 macOS에서만 쓴다(오디오 압축이 afconvert)
#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    fn sine_wav(path: &Path, seconds: u32) {
        let spec = hound::WavSpec { channels: 2, sample_rate: 48_000, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
        let mut w = hound::WavWriter::create(path, spec).unwrap();
        for i in 0..48_000 * seconds {
            let v = ((i as f32 / 48_000.0 * 440.0 * std::f32::consts::TAU).sin() * 8000.0) as i16;
            w.write_sample(v).unwrap();
            w.write_sample(v).unwrap();
        }
        w.finalize().unwrap();
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("sori-sync-test-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(name)
    }

    #[test]
    fn 데스크톱_녹음이_다른_데스크톱에_그대로_읽히고_제목과_메모가_오간다() {
        let cloud = FolderRemote::new(scratch("cloud"));
        let a = Store::new(scratch("a")).unwrap();
        let b = Store::new(scratch("b")).unwrap();
        let wav = scratch("src.wav");
        sine_wav(&wav, 1);
        let rec = a.import(&wav).unwrap();
        a.update(&rec.id, |r| r.notes.push(crate::store::Note { time: 0.5, text: "중요".into(), id: None, device: None })).unwrap();
        let local_a = DesktopLocal { store: &a, app: None, device: "A".into() };
        let local_b = DesktopLocal { store: &b, app: None, device: "B".into() };
        let run = |l: &DesktopLocal, s: &Store| {
            let report = sori_sync::sync(l, &cloud, "test", &s.data_file("sync-state.json"), &|_, _| {}).unwrap();
            assert!(report.errors.is_empty(), "{:?}", report.errors);
        };

        run(&local_a, &a);
        run(&local_b, &b);

        let got = b.get(&rec.id).unwrap();
        assert_eq!(got.title, rec.title);
        assert_eq!(got.number, rec.number);
        assert_eq!(got.status, Status::New);
        assert_eq!(got.notes.len(), 1);
        assert_eq!(got.notes[0].device.as_deref(), Some("A"));
        assert!(!b.audio_path(&got).unwrap().is_file());

        b.update(&rec.id, |r| r.title = "B에서 고친 제목".into()).unwrap();
        run(&local_b, &b);
        run(&local_a, &a);
        assert_eq!(a.get(&rec.id).unwrap().title, "B에서 고친 제목");
    }

    #[test]
    fn 없어진_동기화_방식은_이_기기에만으로_읽는다() {
        let settings: SyncSettings = serde_json::from_str(r#"{"provider":"onedrive","folder":null}"#).unwrap();
        assert_eq!(settings.provider, Provider::Local);
    }

    #[test]
    fn afconvert로_압축한_m4a를_전사_엔진이_읽는다() {
        let wav = scratch("b.wav");
        sine_wav(&wav, 3);

        let upload = compress(&wav, &wav.with_extension("up")).unwrap();

        assert_eq!(upload.ext, "m4a");
        let samples = crate::engine::audio::load_mono_16k(&upload.path).unwrap();
        assert!((samples.len() as i64 - 48_000).abs() < 3200, "{}", samples.len());
    }

    /// iPhone은 구간 WAV를 16kHz 모노 AAC 32kbps m4a로 합친다(mobile/plugin/ios/Sources/RecordingFiles.swift).
    /// 같은 AudioToolbox 인코더와 설정으로 만든 파일을 전사 엔진이 읽는지 본다. @see docs/recording-safety.md
    #[test]
    fn iphone_녹음_형식_16khz_aac를_전사_엔진이_읽는다() {
        let wav = scratch("c.wav");
        sine_wav(&wav, 3);
        let m4a = wav.with_extension("m4a");
        let status = std::process::Command::new("/usr/bin/afconvert")
            .args(["-f", "m4af", "-d", "aac@16000", "-c", "1", "-b", "32000"])
            .arg(&wav)
            .arg(&m4a)
            .status()
            .unwrap();
        assert!(status.success());

        let samples = crate::engine::audio::load_mono_16k(&m4a).unwrap();
        assert!((samples.len() as i64 - 48_000).abs() < 3200, "{}", samples.len());
    }
}
