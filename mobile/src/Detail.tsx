import { Fragment, memo, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import Markdown from "react-markdown";
import remarkGfm from "remark-gfm";
import { formatBytes, formatTime, startedAt } from "../../src/api";
import { Block, toBlocks } from "../../src/markdown";
import { TagEditor } from "../../src/components/TagEditor";
import { mapUrl } from "../../src/tags";
import { api, Recording, RecordingDetail } from "./api";
import { downloadRatio, useAudioDownloads } from "./useAudioDownloads";

type Tab = "transcript" | "summary" | "notes";

function speakerName(meta: Recording, speaker: number): string {
  return meta.speakerNames?.[String(speaker)] ?? `화자 ${speaker + 1}`;
}

export function Detail({ id, allTags, onBack }: { id: string; allTags: [string, number][]; onBack: () => void }) {
  const [detail, setDetail] = useState<RecordingDetail | null>(null);
  const [tab, setTab] = useState<Tab>("transcript");
  const [error, setError] = useState<string | null>(null);
  const audio = useRef<HTMLAudioElement | null>(null);
  // 전사 화면이 재생 위치를 따라가려면 오디오 요소가 붙은 때를 알아야 해서 상태로도 둔다
  const [audioEl, setAudioEl] = useState<HTMLAudioElement | null>(null);
  const attachAudio = useCallback((el: HTMLAudioElement | null) => {
    audio.current = el;
    setAudioEl(el);
  }, []);

  const load = useCallback(() => {
    api.getRecording(id).then(setDetail).catch((e) => setError(String(e)));
  }, [id]);

  useEffect(() => {
    load();
    const sub = api.onRecordingChanged((changed) => changed === id && load());
    const synced = api.onRecordingsSynced(load);
    return () => {
      sub.then((f) => f());
      synced.then((f) => f());
    };
  }, [id, load]);

  const seek = (t: number) => {
    if (!audio.current) return;
    audio.current.currentTime = t;
    audio.current.play().catch(() => {});
  };

  if (!detail) {
    return (
      <div className="screen">
        <header className="bar">
          <button className="text-button" onClick={onBack}>
            ‹ 목록
          </button>
        </header>
        {error && <p className="error pad">{error}</p>}
      </div>
    );
  }

  const meta = detail.meta;
  const remove = async () => {
    try {
      const ok = await api.confirm(`"${meta.title}" 녹음을 지울까요?`, "동기화하면 다른 기기에서도 지워집니다.", "지우기", true);
      if (!ok) return;
      await api.deleteRecording(id);
      onBack();
    } catch (e) {
      setError(String(e));
    }
  };

  return (
    <div className="screen">
      <header className="bar">
        <button className="text-button" onClick={onBack}>
          ‹ 목록
        </button>
        <button className="text-button danger" onClick={remove}>
          삭제
        </button>
      </header>

      <main className="content detail">
        <Title meta={meta} onError={setError} />
        <p className="meta-line muted small">
          <span>#{meta.number}</span>
          <span>{startedAt(meta).toLocaleString("ko-KR", { dateStyle: "medium", timeStyle: "short" })}</span>
          {meta.duration != null && <span>{formatTime(meta.duration)}</span>}
        </p>
        <TagEditor
          tags={meta.tags ?? []}
          allTags={allTags}
          aiTagged={!!meta.autoTaggedAt && !meta.tagsEditedAt}
          onChange={(tags) =>
            api
              .setTags(id, tags)
              .then(load)
              .catch((e) => setError(String(e)))
          }
        />
        {meta.event && <p className="muted small event-line">일정: {meta.event.title}</p>}
        {meta.location && (
          <button className="place-link" onClick={() => api.openUrl(mapUrl(meta.location!)).catch((e) => setError(String(e)))}>
            녹음한 곳: {meta.location.place || `${meta.location.lat.toFixed(4)}, ${meta.location.lon.toFixed(4)}`} ›
          </button>
        )}
        {error && <p className="error">{error}</p>}

        {detail.audioAvailable ? (
          <audio ref={attachAudio} className="player" controls preload="metadata" src={convertFileSrc(detail.audioPath)} />
        ) : meta.status === "finishing" ? (
          <p className="muted small">
            녹음 파일을 저장하는 중입니다.
            {meta.finishError && ` 저장하지 못했지만 녹음은 이 iPhone에 남아 있고, 앱을 다시 열면 다시 저장합니다. (${meta.finishError})`}
          </p>
        ) : (
          <AudioDownload id={id} onDone={load} />
        )}

        <nav className="tabs" role="tablist">
          {(
            [
              ["transcript", "전사"],
              ["summary", "요약"],
              ["notes", `메모${meta.notes?.length ? ` ${meta.notes.length}` : ""}`],
            ] as [Tab, string][]
          ).map(([key, label]) => (
            <button key={key} role="tab" aria-selected={tab === key} className={tab === key ? "on" : ""} onClick={() => setTab(key)}>
              {label}
            </button>
          ))}
        </nav>

        {tab === "transcript" && <TranscriptView detail={detail} audio={audioEl} onSeek={seek} onReload={load} />}
        {tab === "summary" && <SummaryView detail={detail} />}
        {tab === "notes" && (
          <NotesView detail={detail} onSeek={seek} currentTime={() => audio.current?.currentTime ?? 0} onError={setError} />
        )}
      </main>
    </div>
  );
}

function Title({ meta, onError }: { meta: Recording; onError: (e: string) => void }) {
  const [editing, setEditing] = useState(false);
  const [value, setValue] = useState(meta.title);
  if (!editing) {
    return (
      <h2 className="detail-title" onClick={() => setEditing(true)}>
        {meta.title}
      </h2>
    );
  }
  const save = async () => {
    setEditing(false);
    if (value.trim() && value.trim() !== meta.title) {
      await api.renameRecording(meta.id, value).catch((e) => onError(String(e)));
    }
  };
  return (
    <form
      onSubmit={(e) => {
        e.preventDefault();
        save();
      }}
    >
      <input className="title-input" autoFocus value={value} onChange={(e) => setValue(e.target.value)} onBlur={save} enterKeyHint="done" />
    </form>
  );
}

/**
 * iCloud에만 있는 오디오를 받는다. iCloud 단계는 몇 분 걸리기도 해서 막대로 진행을 보여 준다.
 * 받기는 백엔드에서 이어지므로 화면을 나갔다 와도 같은 막대가 다시 보인다. @see docs/mobile.md
 */
function AudioDownload({ id, onDone }: { id: string; onDone: () => void }) {
  const downloads = useAudioDownloads();
  const progress = downloads.get(id);
  const [starting, setStarting] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const start = async () => {
    setError(null);
    setStarting(true);
    try {
      await api.downloadAudio(id);
      onDone();
    } catch (e) {
      setError(String(e));
    } finally {
      setStarting(false);
    }
  };

  const failure = error ?? (progress?.phase === "failed" ? progress.error : null);
  const running = progress && progress.phase !== "failed" ? progress : starting && !error ? null : undefined;
  if (running === undefined) {
    return (
      <div className="audio-download">
        <span className="muted">오디오가 iCloud에만 있습니다</span>
        <button onClick={start}>{failure ? "다시 받기" : "오디오 받기"}</button>
        {failure && <span className="error">{failure}</span>}
      </div>
    );
  }

  // 누른 직후 첫 진행 이벤트가 오기 전에는 받은 양도 크기도 모른다
  const ratio = running ? downloadRatio(running) : null;
  const total = running?.total ?? 0;
  const amount =
    ratio != null ? `${formatBytes(running!.done)} / ${formatBytes(total)} (${Math.round(ratio * 100)}%)` : total > 0 ? formatBytes(total) : "";
  return (
    <div
      className="audio-download downloading"
      role="progressbar"
      aria-label="오디오 받기"
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={ratio != null ? Math.round(ratio * 100) : undefined}
    >
      <div className="download-label">
        <span>{running?.phase === "copy" ? "iPhone에 저장하는 중" : "iCloud에서 받는 중"}</span>
        <span className="muted">{amount}</span>
      </div>
      <div className={`download-track ${ratio == null ? "indeterminate" : ""}`}>
        <div className="download-fill" style={ratio != null ? { width: `${ratio * 100}%` } : undefined} />
      </div>
    </div>
  );
}

const FOLLOW_KEY = "sori.follow";

/** 재생 위치: 블록 번호와 그 안의 발화 번호. 없으면 -1 */
interface Spot {
  block: number;
  utterance: number;
}
const NOWHERE: Spot = { block: -1, utterance: -1 };

/**
 * 지금 말하는 발화. 발화 사이 쉬는 동안에도 방금 시작한 발화를 그대로 가리켜 밑줄이 깜박이지 않게 한다.
 * 블록과 발화는 시간순이라 이진 탐색한다
 */
function locate(blocks: Block[], time: number): Spot {
  const last = <T extends { start: number }>(items: T[]) => {
    let lo = 0;
    let hi = items.length - 1;
    let found = -1;
    while (lo <= hi) {
      const mid = (lo + hi) >> 1;
      if (items[mid].start <= time) {
        found = mid;
        lo = mid + 1;
      } else hi = mid - 1;
    }
    return found;
  };
  const block = last(blocks);
  if (block < 0) return NOWHERE;
  return { block, utterance: last(blocks[block].utterances) };
}

/**
 * 재생 중 말하는 발화를 칠하고, 그 발화가 화면 밖으로 나가면 따라 내려간다(데스크톱 자동 스크롤과 같은 설정 이름).
 * 블록 단위로 따라가면 발표처럼 한 사람이 오래 말한 녹음은 블록 하나가 화면보다 길어 지금 문장을 놓친다.
 * 손으로 스크롤하면 그동안은 따라가지 않고 "지금 위치로" 버튼을 띄운다. 터치 화면에서는 따라가기가
 * 몇 초마다 손가락과 싸우기 때문이다. @see docs/mobile.md
 */
function usePlaybackFollow(audio: HTMLAudioElement | null, blocks: Block[]) {
  const [spot, setSpot] = useState<Spot>(NOWHERE);
  const [playing, setPlaying] = useState(false);
  const [follow, setFollow] = useState(() => {
    try {
      return localStorage.getItem(FOLLOW_KEY) !== "off";
    } catch {
      return true;
    }
  });
  const [detached, setDetached] = useState(false);
  const refs = useRef<(HTMLElement | null)[]>([]);

  useEffect(() => {
    if (!audio) return;
    // timeupdate는 초에 4번쯤 오지만 발화가 바뀔 때만 다시 그린다
    const update = () => {
      const next = locate(blocks, audio.currentTime);
      setSpot((prev) => (prev.block === next.block && prev.utterance === next.utterance ? prev : next));
    };
    const play = () => setPlaying(true);
    const stop = () => setPlaying(false);
    update();
    setPlaying(!audio.paused);
    audio.addEventListener("timeupdate", update);
    audio.addEventListener("seeked", update);
    audio.addEventListener("play", play);
    audio.addEventListener("pause", stop);
    audio.addEventListener("ended", stop);
    return () => {
      audio.removeEventListener("timeupdate", update);
      audio.removeEventListener("seeked", update);
      audio.removeEventListener("play", play);
      audio.removeEventListener("pause", stop);
      audio.removeEventListener("ended", stop);
    };
  }, [audio, blocks]);

  const following = follow && playing && !detached;

  // 코드로 하는 스크롤은 touchmove를 내지 않으므로 손가락으로 민 것만 잡힌다
  useEffect(() => {
    if (!follow || !playing) return;
    const leave = () => setDetached(true);
    window.addEventListener("touchmove", leave, { passive: true });
    return () => window.removeEventListener("touchmove", leave);
  }, [follow, playing]);

  const scrollToSpot = useCallback(
    (always: boolean) => {
      const block = refs.current[spot.block];
      if (!block) return;
      // 블록 첫 발화면 화자 이름까지 보이게 블록 머리부터 맞춘다
      const target = spot.utterance > 0 ? block.querySelector<HTMLElement>(`[data-u="${spot.utterance}"]`) ?? block : block;
      // 위에 붙어 있는 막대와 탭 아래부터, "지금 위치로" 버튼이 뜨는 아래 띠 위까지가 보이는 곳이다
      const tabs = document.querySelector<HTMLElement>(".tabs");
      const top = tabs?.getBoundingClientRect().bottom ?? 0;
      const bottom = window.innerHeight - 80;
      const box = target.getBoundingClientRect();
      if (always || box.top < top || box.bottom > bottom) {
        // 지금 문장을 보이는 곳 위에서 1/4쯤에 둔다. 앞 문장이 조금 남아 흐름이 이어지고, 뒤 문장이 아래에 보여 스크롤이 덜 잦다.
        // 맨 위에서 내려가면 탭이 스크롤 도중에 위로 붙으므로, 지금 위치가 아니라 붙었을 때 위치로 잰다
        const stuck = tabs ? parseFloat(getComputedStyle(tabs).top) + tabs.offsetHeight : 0;
        const lead = target === block ? 8 : Math.round((bottom - stuck) / 4);
        window.scrollBy({ top: box.top - stuck - lead, behavior: "smooth" });
      }
    },
    [spot],
  );

  useEffect(() => {
    if (following && spot.block >= 0) scrollToSpot(false);
  }, [following, spot, scrollToSpot]);

  const toggleFollow = () => {
    const next = !follow;
    setFollow(next);
    setDetached(false);
    try {
      localStorage.setItem(FOLLOW_KEY, next ? "on" : "off");
    } catch {
      // 저장하지 못해도 이번 화면에서는 켜고 끈 대로 동작한다
    }
  };

  const resume = () => {
    setDetached(false);
    scrollToSpot(true);
  };

  return { spot, refs, follow, toggleFollow, showResume: follow && playing && detached && spot.block >= 0, resume };
}

function TranscriptView({
  detail,
  audio,
  onSeek,
  onReload,
}: {
  detail: RecordingDetail;
  audio: HTMLAudioElement | null;
  onSeek: (t: number) => void;
  onReload: () => void;
}) {
  const blocks = useMemo(() => toBlocks(detail.transcript?.utterances ?? []), [detail.transcript]);
  const { spot, refs, follow, toggleFollow, showResume, resume } = usePlaybackFollow(audio, blocks);
  const [running, setRunning] = useState(false);
  const [error, setError] = useState<string | null>(null);
  if (!detail.transcript) {
    const preview = async () => {
      setRunning(true);
      setError(null);
      try {
        await api.previewTranscribe(detail.meta.id);
        onReload();
      } catch (e) {
        setError(String(e));
      } finally {
        setRunning(false);
      }
    };
    return (
      <div className="empty-text">
        <p>아직 전사가 없습니다. Mac의 sori가 이 녹음을 받아 적으면 여기에 나타납니다.</p>
        {detail.audioAvailable && (
          <button className="secondary-button" onClick={preview} disabled={running}>
            {running ? "iPhone에서 전사 중. 1시간 녹음이면 몇 분 걸립니다" : "iPhone에서 바로 전사(화자 없이)"}
          </button>
        )}
        {error && <p className="error">{error}</p>}
      </div>
    );
  }
  if (blocks.length === 0) return <p className="empty-text">받아 적을 말소리가 없었습니다.</p>;
  return (
    <div className="transcript">
      {detail.transcriptPreview && (
        <p className="preview-note muted small">iPhone에서 만든 미리 전사입니다. 화자는 나누지 않았습니다. Mac의 sori가 받아 적으면 화자를 나눈 전사로 바뀝니다.</p>
      )}
      {audio && (
        <button className={`follow-toggle ${follow ? "on" : ""}`} aria-pressed={follow} onClick={toggleFollow}>
          자동 스크롤 {follow ? "켬" : "끔"}
        </button>
      )}
      {blocks.map((b, i) => (
        <BlockView
          key={`${b.start}-${b.speaker}`}
          block={b}
          name={speakerName(detail.meta, b.speaker)}
          now={i === spot.block ? spot.utterance : -1}
          onSeek={onSeek}
          blockRef={(el) => {
            refs.current[i] = el;
          }}
        />
      ))}
      {showResume && (
        <button className="follow-resume" onClick={resume}>
          지금 위치로
        </button>
      )}
    </div>
  );
}

/** 재생 중 발화가 바뀔 때 그 발화가 든 블록만 다시 그린다. 1시간 회의면 블록이 수백 개다 */
const BlockView = memo(
  function BlockView({
    block,
    name,
    now,
    onSeek,
    blockRef,
  }: {
    block: Block;
    name: string;
    /** 이 블록에서 지금 말하는 발화 번호. 다른 블록이면 -1 */
    now: number;
    onSeek: (t: number) => void;
    blockRef: (el: HTMLElement | null) => void;
  }) {
    return (
      <section ref={blockRef} className="block">
        <button className="block-head" onClick={() => onSeek(block.start)}>
          <span className="speaker" style={{ color: `var(--spk-${block.speaker % 8})` }}>
            {name}
          </span>
          <span className="muted">{formatTime(block.start)}</span>
        </button>
        <p>
          {block.utterances.map((u, i) => (
            <Fragment key={i}>
              {i > 0 && " "}
              <span data-u={i} className={i === now ? "now" : undefined}>
                {u.text.trim()}
              </span>
            </Fragment>
          ))}
        </p>
      </section>
    );
  },
  // blockRef, onSeek은 그릴 때마다 새로 만들어지지만 하는 일은 같으므로 비교하지 않는다
  (a, b) => a.block === b.block && a.name === b.name && a.now === b.now,
);

function SummaryView({ detail }: { detail: RecordingDetail }) {
  const [index, setIndex] = useState(detail.summaries.length - 1);
  if (detail.summaries.length === 0) {
    return <p className="empty-text">아직 요약이 없습니다. Mac의 sori에서 요약하면 여기에 나타납니다.</p>;
  }
  const summary = detail.summaries[Math.min(index, detail.summaries.length - 1)];
  return (
    <div className="summary">
      {detail.summaries.length > 1 && (
        <select value={index} onChange={(e) => setIndex(Number(e.target.value))} aria-label="요약 고르기">
          {detail.summaries.map((s, i) => (
            <option key={s.id ?? i} value={i}>
              {s.template ?? "요약"} ({new Date(s.createdAt).toLocaleDateString("ko-KR")})
            </option>
          ))}
        </select>
      )}
      <div className="markdown">
        {/* 요약은 LLM이 쓴 글이라 이미지 주소로 바깥에 요청을 보내지 않게 막는다 */}
        <Markdown remarkPlugins={[remarkGfm]} disallowedElements={["img"]}>
          {summary.markdown}
        </Markdown>
      </div>
    </div>
  );
}

function NotesView({
  detail,
  onSeek,
  currentTime,
  onError,
}: {
  detail: RecordingDetail;
  onSeek: (t: number) => void;
  currentTime: () => number;
  onError: (e: string) => void;
}) {
  const [text, setText] = useState("");
  const notes = detail.meta.notes ?? [];
  const add = async () => {
    if (!text.trim()) return;
    try {
      await api.addNote(detail.meta.id, currentTime(), text);
      setText("");
    } catch (e) {
      onError(String(e));
    }
  };
  return (
    <div className="notes">
      <form
        className="note-form"
        onSubmit={(e) => {
          e.preventDefault();
          add();
        }}
      >
        <input value={text} onChange={(e) => setText(e.target.value)} placeholder="재생 위치에 메모" enterKeyHint="done" />
        <button type="submit" disabled={!text.trim()}>
          추가
        </button>
      </form>
      {notes.length === 0 && <p className="empty-text">메모가 없습니다.</p>}
      <ul className="note-list">
        {notes.map((n) => (
          <li key={n.id ?? `${n.time}-${n.text}`}>
            <button className="note-time" onClick={() => onSeek(n.time)}>
              {formatTime(n.time)}
            </button>
            <span className="note-text">{n.text || "북마크"}</span>
            {n.id && (
              <button
                className="text-button danger small"
                aria-label="메모 지우기"
                onClick={() => api.deleteNote(detail.meta.id, n.id!).catch((e) => onError(String(e)))}
              >
                지우기
              </button>
            )}
          </li>
        ))}
      </ul>
    </div>
  );
}
