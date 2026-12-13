import { useEffect, useState } from "react";
import { api, AudioProgress } from "./api";

/**
 * 받고 있는 오디오(녹음 id별 진행). 받기는 백엔드에서 이어지므로 화면을 나갔다 와도 처음 열 때 지금 상태를 읽는다.
 * 끝나거나 실패한 받기는 목록에서 빠진다. 실패는 failed로 한 번 남겨 상세 화면이 이유를 보여 준다
 */
export function useAudioDownloads(): Map<string, AudioProgress> {
  const [downloads, setDownloads] = useState<Map<string, AudioProgress>>(new Map());

  useEffect(() => {
    let alive = true;
    const sub = api.onAudioDownload((p) =>
      setDownloads((prev) => {
        const next = new Map(prev);
        if (p.phase === "done") next.delete(p.id);
        else next.set(p.id, p);
        return next;
      }),
    );
    api
      .audioDownloads()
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
