import { Fragment, memo, useCallback, useEffect, useMemo, useRef } from "react";
import { useVirtualizer } from "@tanstack/react-virtual";
import { formatTime, Note, Recording, speakerName } from "../api";
import { Block, findActive, findSpot, selectingText } from "../markdown";

/** 손으로 스크롤한 뒤 이 시간 동안은 따라가지 않는다. 앞 내용을 다시 읽는 중에 끌려가지 않게 한다 */
const MANUAL_PAUSE_MS = 8000;

interface Props {
  blocks: Block[];
  recording: Recording;
  currentTime: number;
  /** 재생 중이고 자동 스크롤이 켜져 있을 때만 true */
  follow: boolean;
  /** 검색 결과로 열었을 때 한 번 옮겨 갈 시각 */
  scrollTarget: { time: number; nonce: number } | null;
  /** 블록 안에 메모 표시를 단다 */
  notes: Note[];
  onSeek: (time: number) => void;
}

/**
 * 화면에 보이는 블록만 그린다. 1시간 회의면 블록이 수백 개라,
 * 재생 중 0.25초마다 전부 다시 그리면 스크롤이 끊긴다
 */
export function TranscriptList({ blocks, recording, currentTime, follow, scrollTarget, notes, onSeek }: Props) {
  // 블록마다 그 사이에 남긴 메모. 다음 블록이 시작하기 전까지를 그 블록 몫으로 친다
  const notesByBlock = useMemo(() => {
    const map = new Map<number, Note[]>();
    for (const n of notes) {
      let i = 0;
      while (i + 1 < blocks.length && blocks[i + 1].start <= n.time) i++;
      map.set(i, [...(map.get(i) ?? []), n]);
    }
    return map;
  }, [blocks, notes]);

  const scrollRef = useRef<HTMLDivElement>(null);
  const virtualizer = useVirtualizer({
    count: blocks.length,
    getScrollElement: () => scrollRef.current,
    // 실제 높이는 그린 뒤 measureElement로 잰다. 처음 스크롤바 길이만 이 값으로 어림한다
    estimateSize: () => 80,
    overscan: 6,
  });

  const spot = findSpot(blocks, currentTime);
  const manualUntil = useRef(0);

  // 휠, 트랙패드, 키보드로 직접 스크롤하면 잠시 따라가지 않는다. 코드로 하는 스크롤은 이 이벤트를 내지 않는다
  useEffect(() => {
    const el = scrollRef.current;
    if (!el) return;
    const pause = () => {
      manualUntil.current = Date.now() + MANUAL_PAUSE_MS;
    };
    el.addEventListener("wheel", pause, { passive: true });
    el.addEventListener("touchmove", pause, { passive: true });
    el.addEventListener("keydown", pause);
    return () => {
      el.removeEventListener("wheel", pause);
      el.removeEventListener("touchmove", pause);
      el.removeEventListener("keydown", pause);
    };
  }, []);

  // 문장을 눌러 옮겨 가면 손으로 스크롤해 멈춘 따라가기를 다시 켠다. memo가 깨지지 않게 같은 함수를 넘긴다
  const seekFromText = useCallback(
    (time: number) => {
      manualUntil.current = 0;
      onSeek(time);
    },
    [onSeek],
  );

  // 재생 중 말하는 발화가 화면 밖으로 나가면 따라간다. 화면 안이면 움직이지 않는다.
  // 블록 단위로 따라가면 발표처럼 한 사람이 오래 말한 녹음은 블록이 화면보다 길어 지금 문장을 놓친다
  useEffect(() => {
    if (!follow || spot.block < 0) return;
    let frame = 0;
    const align = (retry: boolean) => {
      const el = scrollRef.current;
      if (!el || Date.now() < manualUntil.current) return;
      const row = el.querySelector<HTMLElement>(`[data-index="${spot.block}"]`);
      const span = row?.querySelector<HTMLElement>(`[data-u="${spot.utterance}"]`);
      if (!row || !span) {
        // 화면 밖이라 아직 그리지 않은 블록이다. 먼저 블록으로 옮긴 뒤 그려지면 다시 맞춘다
        virtualizer.scrollToIndex(spot.block, { align: "start" });
        if (retry) frame = requestAnimationFrame(() => (frame = requestAnimationFrame(() => align(false))));
        return;
      }
      const view = el.getBoundingClientRect();
      const box = span.getBoundingClientRect();
      if (box.top >= view.top && box.bottom <= view.bottom - 24) return;
      // 블록 첫 발화면 화자 이름부터 보이게, 아니면 지금 문장을 위에서 1/4쯤에 둔다
      const top = spot.utterance === 0 ? row.getBoundingClientRect().top - view.top - 8 : box.top - view.top - view.height / 4;
      el.scrollTo({ top: el.scrollTop + top, behavior: "smooth" });
    };
    align(true);
    return () => cancelAnimationFrame(frame);
  }, [spot.block, spot.utterance, follow, virtualizer]);

  useEffect(() => {
    if (!scrollTarget) return;
    const index = findActive(blocks, scrollTarget.time);
    // 발화 사이 빈 구간이면 그 뒤 첫 블록으로 간다
    const target = index >= 0 ? index : blocks.findIndex((b) => b.start >= scrollTarget.time);
    if (target >= 0) virtualizer.scrollToIndex(target, { align: "center" });
  }, [scrollTarget, blocks, virtualizer]);

  if (blocks.length === 0) return <p className="muted">받아 적은 내용이 없습니다.</p>;

  return (
    // tabIndex: 키보드로도 PageDown, End 등으로 전사를 넘겨 볼 수 있게 포커스를 받는다
    <div ref={scrollRef} className="transcript-scroll" tabIndex={0} aria-label="전사">
      <div className="transcript" style={{ height: virtualizer.getTotalSize(), position: "relative" }}>
        {virtualizer.getVirtualItems().map((item) => (
          <div
            key={item.key}
            data-index={item.index}
            ref={virtualizer.measureElement}
            className="transcript-row"
            style={{ transform: `translateY(${item.start}px)` }}
          >
            <BlockView
              block={blocks[item.index]}
              name={speakerName(recording, blocks[item.index].speaker)}
              // 지금 블록만 발화 번호를 받아, 나머지 블록은 다시 그리지 않는다
              now={item.index === spot.block ? spot.utterance : -1}
              notes={notesByBlock.get(item.index)}
              onSeek={seekFromText}
            />
          </div>
        ))}
      </div>
    </div>
  );
}

const BlockView = memo(function BlockView({
  block,
  name,
  now,
  notes,
  onSeek,
}: {
  block: Block;
  name: string;
  /** 이 블록에서 지금 말하는 발화 번호. 다른 블록이면 -1 */
  now: number;
  notes?: Note[];
  onSeek: (time: number) => void;
}) {
  return (
    <article className="block">
      <div className="block-head">
        <span className={`speaker-name spk-${block.speaker % 8}`}>{name}</span>
        <button className="time" onClick={() => onSeek(block.start)}>
          {formatTime(block.start)}
        </button>
        {notes?.map((n, i) => (
          <button key={i} className="note-marker" onClick={() => onSeek(n.time)} title={`${formatTime(n.time)} 메모`}>
            {n.text || "북마크"}
          </button>
        ))}
      </div>
      <p className="block-text">
        {block.utterances.map((u, i) => (
          <Fragment key={i}>
            {i > 0 && " "}
            <span data-u={i} className={i === now ? "now" : undefined} onClick={() => selectingText() || onSeek(u.start)}>
              {u.text.trim()}
            </span>
          </Fragment>
        ))}
      </p>
    </article>
  );
});
