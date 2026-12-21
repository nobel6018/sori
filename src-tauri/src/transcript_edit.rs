//! 받아 적기가 틀린 낱말(사람, 제품, 회사 이름 등)을 고친다. MCP의 fix_transcript가 sori://transcript 링크로 부른다.
//! 문장마다 처음 받아 적은 글을 `Utterance.original`에 남겨 되돌릴 수 있게 한다
//! @see docs/processing.md

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::engine::transcribe::Utterance;
use crate::engine::Transcript;

/// 고칠 문장 안에서 `find`를 모두 `replace`로 바꾼다
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Edit {
    /// 고칠 문장 번호(0부터). 비우면 모든 문장
    #[serde(default)]
    pub indices: Vec<usize>,
    pub find: String,
    pub replace: String,
}

/// 고치기를 차례로 적용하고, 고치기마다 바뀐 문장 수를 돌려준다.
/// 없는 문장 번호나 빈 `find`가 하나라도 있으면 아무것도 고치지 않는다
pub fn apply(transcript: &mut Transcript, edits: &[Edit]) -> Result<Vec<usize>, String> {
    for e in edits {
        if e.find.is_empty() {
            return Err("찾을 글이 비어 있습니다".into());
        }
        check_range(transcript, &e.indices)?;
    }
    Ok(edits
        .iter()
        .map(|e| {
            let mut changed = 0;
            for i in targets(transcript, &e.indices) {
                let u = &mut transcript.utterances[i];
                let next = u.text.replace(&e.find, &e.replace);
                if next != u.text {
                    set_text(u, next);
                    changed += 1;
                }
            }
            changed
        })
        .collect())
}

/// 고친 문장을 처음 받아 적은 글로 되돌린다. 비우면 고친 문장 모두. 되돌린 문장 수를 돌려준다
pub fn restore(transcript: &mut Transcript, indices: &[usize]) -> Result<usize, String> {
    check_range(transcript, indices)?;
    let mut restored = 0;
    for i in targets(transcript, indices) {
        let u = &mut transcript.utterances[i];
        if let Some(original) = u.original.take() {
            u.text = original;
            restored += 1;
        }
    }
    Ok(restored)
}

fn check_range(transcript: &Transcript, indices: &[usize]) -> Result<(), String> {
    let n = transcript.utterances.len();
    match indices.iter().find(|i| **i >= n) {
        Some(i) => Err(format!("{i}번 문장이 없습니다(문장 {n}개). 전사를 다시 읽어 주세요")),
        None => Ok(()),
    }
}

/// 같은 번호를 두 번 줘도 한 번만 고친다. replace가 find를 품으면 두 번 바뀌기 때문이다
fn targets(transcript: &Transcript, indices: &[usize]) -> BTreeSet<usize> {
    if indices.is_empty() {
        (0..transcript.utterances.len()).collect()
    } else {
        indices.iter().copied().collect()
    }
}

/// 처음 고칠 때만 원래 글을 남긴다. 고친 글이 원래 글과 같아지면 고친 적 없는 문장으로 돌린다
fn set_text(u: &mut Utterance, text: String) {
    let previous = std::mem::replace(&mut u.text, text);
    let original = u.original.get_or_insert(previous);
    if *original == u.text {
        u.original = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn transcript(texts: &[&str]) -> Transcript {
        Transcript {
            duration: 10.0,
            turns: Vec::new(),
            utterances: texts
                .iter()
                .enumerate()
                .map(|(i, t)| Utterance {
                    start: i as f32,
                    end: i as f32 + 1.0,
                    speaker: 0,
                    text: t.to_string(),
                    lang: "ko".into(),
                    original: None,
                })
                .collect(),
            origins: Default::default(),
            speaker_embeddings: Default::default(),
        }
    }

    fn edit(indices: &[usize], find: &str, replace: &str) -> Edit {
        Edit { indices: indices.to_vec(), find: find.into(), replace: replace.into() }
    }

    fn texts(t: &Transcript) -> Vec<(&str, Option<&str>)> {
        t.utterances.iter().map(|u| (u.text.as_str(), u.original.as_deref())).collect()
    }

    #[test]
    fn 고른_문장의_낱말을_모두_바꾸고_원래_글을_남긴다() {
        let mut t = transcript(&["널스페이스 널스페이스", "널스페이스 회의"]);

        let counts = apply(&mut t, &[edit(&[0], "널스페이스", "Null Space")]).unwrap();

        assert_eq!(counts, vec![1]);
        assert_eq!(
            texts(&t),
            vec![("Null Space Null Space", Some("널스페이스 널스페이스")), ("널스페이스 회의", None)]
        );
    }

    #[test]
    fn 문장을_고르지_않으면_전사_전체를_고친다() {
        let mut t = transcript(&["소리 앱", "회의", "소리로 녹음"]);

        let counts = apply(&mut t, &[edit(&[], "소리", "sori")]).unwrap();

        assert_eq!(counts, vec![2]);
        assert_eq!(texts(&t), vec![("sori 앱", Some("소리 앱")), ("회의", None), ("sori로 녹음", Some("소리로 녹음"))]);
    }

    #[test]
    fn 두_번_고쳐도_처음_받아_적은_글을_남긴다() {
        let mut t = transcript(&["영운 님"]);

        apply(&mut t, &[edit(&[0], "영운", "영훈")]).unwrap();
        apply(&mut t, &[edit(&[0], "님", "씨")]).unwrap();

        assert_eq!(texts(&t), vec![("영훈 씨", Some("영운 님"))]);
    }

    #[test]
    fn 원래_글로_고쳐_놓으면_고친_표시를_지운다() {
        let mut t = transcript(&["영운 님"]);

        apply(&mut t, &[edit(&[0], "영운", "영훈")]).unwrap();
        apply(&mut t, &[edit(&[0], "영훈", "영운")]).unwrap();

        assert_eq!(texts(&t), vec![("영운 님", None)]);
    }

    #[test]
    fn 되돌리면_원래_글로_돌아간다() {
        let mut t = transcript(&["영운 님", "소리 앱", "회의"]);
        apply(&mut t, &[edit(&[], "영운", "영훈"), edit(&[], "소리", "sori")]).unwrap();

        assert_eq!(restore(&mut t, &[1, 2]).unwrap(), 1);
        assert_eq!(texts(&t), vec![("영훈 님", Some("영운 님")), ("소리 앱", None), ("회의", None)]);

        assert_eq!(restore(&mut t, &[]).unwrap(), 1);
        assert_eq!(texts(&t), vec![("영운 님", None), ("소리 앱", None), ("회의", None)]);
    }

    #[test]
    fn 없는_문장_번호가_있으면_아무것도_고치지_않는다() {
        let mut t = transcript(&["소리 앱"]);

        assert!(apply(&mut t, &[edit(&[], "소리", "sori"), edit(&[1], "앱", "app")]).is_err());
        assert!(restore(&mut t, &[1]).is_err());
        assert_eq!(texts(&t), vec![("소리 앱", None)]);
    }

    #[test]
    fn 찾을_글이_없으면_바뀐_문장_수가_0이다() {
        let mut t = transcript(&["소리 앱"]);

        let counts = apply(&mut t, &[edit(&[0], "없는 낱말", "x")]).unwrap();

        assert_eq!(counts, vec![0]);
        assert_eq!(texts(&t), vec![("소리 앱", None)]);
    }

    #[test]
    fn 빈_찾을_글은_받지_않는다() {
        let mut t = transcript(&["소리 앱"]);

        assert!(apply(&mut t, &[edit(&[0], "", "x")]).is_err());
    }

    #[test]
    fn 같은_문장_번호를_두_번_줘도_한_번만_고친다() {
        let mut t = transcript(&["a"]);

        let counts = apply(&mut t, &[edit(&[0, 0], "a", "aa")]).unwrap();

        assert_eq!(counts, vec![1]);
        assert_eq!(texts(&t), vec![("aa", Some("a"))]);
    }

    #[test]
    fn 고치지_않은_전사는_original_칸_없이_저장한다() {
        let t = transcript(&["a"]);

        let json = serde_json::to_value(&t.utterances[0]).unwrap();

        assert!(json.get("original").is_none());
    }
}
