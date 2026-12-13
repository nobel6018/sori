// 오디오 받기 진행. 데스크톱(src-tauri/src/sync.rs)과 iPhone(mobile/src-tauri/src/sync.rs) 백엔드가 같은 명령과 이벤트를 쓴다
import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export interface AudioProgress {
  id: string;
  /** icloud: iCloud가 이 기기로 내려받는 중, copy: 녹음 폴더로 옮기는 중 */
  phase: "icloud" | "copy" | "done" | "failed";
  done: number;
  total: number;
  error: string | null;
}

export const startAudioDownload = (id: string) => invoke<void>("download_audio", { id });

/**
 * 받고 있는 오디오(녹음 id별 진행). 받기는 백엔드에서 이어지므로 화면을 나갔다 와도 처음 열 때 지금 상태를 읽는다.
 * 끝난 받기는 빠지고, 실패는 failed로 남아 화면이 이유를 보여 준다
 */
export function useAudioDownloads(): Map<string, AudioProgress> {
  const [downloads, setDownloads] = useState<Map<string, AudioProgress>>(new Map());

  useEffect(() => {
    let alive = true;
    const sub = listen<AudioProgress>("audio-download", ({ payload: p }) =>
      setDownloads((prev) => {
        const next = new Map(prev);
        if (p.phase === "done") next.delete(p.id);
        else next.set(p.id, p);
        return next;
      }),
    );
    invoke<AudioProgress[]>("audio_downloads")
      .then((list) => {
        // 이벤트가 먼저 왔으면 그 값이 더 새롭다
        if (alive) setDownloads((prev) => new Map([...list.map((p) => [p.id, p] as const), ...prev]));
      })
      .catch(() => {});
    return () => {
      alive = false;
      sub.then((f) => f());
    };
  }, []);

  return downloads;
}

/** 진행 막대에 채울 비율(0~1). 받은 양을 모르면 null이라 움직이는 막대를 그린다 */
export function downloadRatio(p: AudioProgress): number | null {
  // iCloud 단계는 디스크에 할당된 블록으로 어림한다. 0이거나 처음부터 다 찬 값이면 믿을 수 없다
  if (p.total <= 0 || p.done <= 0 || (p.phase === "icloud" && p.done >= p.total)) return null;
  return Math.min(p.done / p.total, 1);
}
