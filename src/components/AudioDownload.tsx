import { useState } from "react";
import { formatBytes } from "../api";
import { downloadRatio, startAudioDownload, useAudioDownloads } from "../audioDownload";

/**
 * iCloud에만 있는 오디오를 받는다. iCloud 단계는 몇 분 걸리기도 해서 막대로 진행을 보여 준다.
 * 받기는 백엔드에서 이어지므로 화면을 나갔다 와도 같은 막대가 다시 보인다. 데스크톱과 iPhone이 같이 쓴다. @see docs/sync.md
 */
export function AudioDownload({ id, device, onDone }: { id: string; /** "이 Mac", "iPhone" */ device: string; onDone: () => void }) {
  const downloads = useAudioDownloads();
  const progress = downloads.get(id);
  const [starting, setStarting] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const start = async () => {
    setError(null);
    setStarting(true);
    try {
      await startAudioDownload(id);
      onDone();
    } catch (e) {
      setError(String(e));
    } finally {
      setStarting(false);
    }
  };

  const failure = error ?? (progress?.phase === "failed" ? progress.error : null);
  // 누른 직후 첫 진행 이벤트가 오기 전에는 null(크기도 모름), 받고 있지 않으면 undefined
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

  const ratio = running ? downloadRatio(running) : null;
  const total = running?.total ?? 0;
  const amount =
    running && ratio != null ? `${formatBytes(running.done)} / ${formatBytes(total)} (${Math.round(ratio * 100)}%)` : total > 0 ? formatBytes(total) : "";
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
        <span>{running?.phase === "copy" ? `${device}에 저장하는 중` : "iCloud에서 받는 중"}</span>
        <span className="muted">{amount}</span>
      </div>
      <div className={`download-track ${ratio == null ? "indeterminate" : ""}`}>
        <div className="download-fill" style={ratio != null ? { width: `${ratio * 100}%` } : undefined} />
      </div>
    </div>
  );
}
