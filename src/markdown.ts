import { formatTime, startedAt, RecordingDetail, Recording, speakerName, Utterance } from "./api";

export interface Block {
  speaker: number;
  start: number;
  end: number;
  utterances: Utterance[];
}

/** 지금 재생 위치가 들어 있는 블록. 블록은 시간순이라 이진 탐색한다 */
export function findActive(blocks: Block[], time: number): number {
  let lo = 0;
  let hi = blocks.length - 1;
  while (lo <= hi) {
    const mid = (lo + hi) >> 1;
    if (time < blocks[mid].start) hi = mid - 1;
    else if (time >= blocks[mid].end) lo = mid + 1;
    else return mid;
  }
  return -1;
}

/** 글자를 드래그해 고른 직후의 클릭이면 true. 문장을 눌러 재생하는 곳에서 선택을 재생으로 보지 않으려고 쓴다 */
export function selectingText(): boolean {
  const selection = window.getSelection();
  return !!selection && !selection.isCollapsed;
}

/** 재생 위치: 블록 번호와 그 안의 발화 번호. 없으면 -1 */
export interface Spot {
  block: number;
  utterance: number;
}

/**
 * 지금 말하는 발화. 발화 사이 쉬는 동안에도 방금 시작한 발화를 그대로 가리켜 형광펜이 깜박이지 않게 한다.
 * 데스크톱과 iPhone 전사가 같이 쓴다. 블록과 발화는 시간순이라 이진 탐색한다
 */
export function findSpot(blocks: Block[], time: number): Spot {
  const lastStarted = <T extends { start: number }>(items: T[]) => {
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
  const block = lastStarted(blocks);
  if (block < 0) return { block: -1, utterance: -1 };
  return { block, utterance: lastStarted(blocks[block].utterances) };
}

/** 같은 화자가 이어서 말한 발화를 한 덩어리로 묶는다 */
export function toBlocks(utterances: Utterance[]): Block[] {
  const blocks: Block[] = [];
  for (const u of utterances) {
    const last = blocks[blocks.length - 1];
    if (last && last.speaker === u.speaker) {
      last.utterances.push(u);
      last.end = u.end;
    } else {
      blocks.push({ speaker: u.speaker, start: u.start, end: u.end, utterances: [u] });
    }
  }
  return blocks;
}

export function transcriptMarkdown(recording: Recording, utterances: Utterance[]): string {
  return toBlocks(utterances)
    .map((b) => `**[${formatTime(b.start)}] ${speakerName(recording, b.speaker)}** ${b.utterances.map((u) => u.text.trim()).join(" ")}`)
    .join("\n\n");
}

/**
 * 제목, 정보, 요약, 전사를 한 문서로 만든다. 슬랙이나 노션에 바로 붙여 넣는 용도다.
 * 요약의 제목 단계는 한 단계씩 내려 문서 제목(#) 아래에 들어가게 한다.
 * raycast/src/markdown.ts에 같은 형식이 있으니 바꾸면 함께 바꾼다
 */
export function recordingMarkdown(detail: RecordingDetail): string {
  const { recording, transcript, summary } = detail;
  const lines = [`# ${recording.title}`, ""];
  const date = startedAt(recording).toLocaleString("ko-KR", { dateStyle: "medium", timeStyle: "short" });
  if (recording.number) lines.push(`- 번호: #${recording.number}`);
  lines.push(`- 날짜: ${date}`);
  if (recording.duration != null) lines.push(`- 길이: ${formatTime(recording.duration)}`);
  if (transcript) {
    const speakers = [...new Set(transcript.utterances.map((u) => u.speaker))].sort((a, b) => a - b);
    const names = speakers.map((s) => speakerName(recording, s) + (transcript.origins?.[String(s)] === "remote" ? " (원격)" : ""));
    if (names.length > 0) lines.push(`- 참석: ${names.join(", ")}`);
  }
  if (summary) {
    lines.push("", "## 요약", "", summary.markdown.trim().replace(/^(#{1,5}) /gm, "#$1 "));
  }
  if (recording.notes?.length) {
    lines.push("", "## 메모", "", ...recording.notes.map((n) => `- [${formatTime(n.time)}] ${n.text || "(북마크)"}`));
  }
  if (transcript && transcript.utterances.length > 0) {
    lines.push("", "## 전사", "", transcriptMarkdown(recording, transcript.utterances));
  }
  return lines.join("\n") + "\n";
}
