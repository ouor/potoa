//! Tags, their questions, and the state of one tag on one photo (PRD chapter 5).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::ids::ValueId;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum TagKind {
    YesNo,
    Choice,
}

/// Which photos a tag is asked about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum TagScope {
    Everything,
    /// Skips screenshots and documents.
    OrdinaryPhotos,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum ValueRole {
    Normal,
    Yes,
    No,
    /// "해당 없음", "없음"
    None,
    /// "모르겠음"
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum Strictness {
    Strict,
    Normal,
    Loose,
}

/// The probability the best value needs to become an automatic answer.
///
/// The two values of a yes/no tag sum to 1, so "yes from 0.80, no up to 0.20" (PRD 4.3)
/// and "the better one from 0.80" are the same rule.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct PassScore(pub f64);

impl PassScore {
    /// Change them here and nowhere else.
    ///
    /// Measured on 2026-12-22 with d1-2B Q4_K_M and mmproj Q8_0 (929bede), llama.cpp b13590
    /// and photos of 1024 pixels. The normal values: 100 photos and the nine questions in
    /// one request (`builtin:1`). The others: 300 COCO photos and six questions in one
    /// request, "loose" for choices only. Tags that are asked alone were not measured.
    /// Another model, photo size or shape of request needs new values.
    pub const fn of(kind: TagKind, strictness: Strictness) -> Self {
        Self(match (kind, strictness) {
            (TagKind::YesNo, Strictness::Strict) => 0.90,
            (TagKind::YesNo, Strictness::Normal) => 0.80,
            (TagKind::YesNo, Strictness::Loose) => 0.70,
            (TagKind::Choice, Strictness::Strict) => 0.80,
            (TagKind::Choice, Strictness::Normal) => 0.70,
            (TagKind::Choice, Strictness::Loose) => 0.60,
        })
    }
}

/// Raw model output for one tag on one photo. Stored as is; states are derived from it.
/// A yes/no tag has its `Yes` and `No` values here, summing to 1.
#[derive(Debug, Clone, PartialEq)]
pub struct Probabilities(pub BTreeMap<ValueId, f64>);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum TagState {
    NotAnalyzed,
    Auto,
    Unsure,
    Human,
    NotApplicable,
    Failed,
}

/// The derived state. `value` is the answer (`Auto`, `Human`) or the best guess
/// (`Unsure`); `runner_up` is the second guess of `Unsure`, for "애매한 사진도 보기".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Resolved {
    pub state: TagState,
    pub value: Option<ValueId>,
    pub runner_up: Option<ValueId>,
}

pub enum AiOutcome<'a> {
    /// Never asked, or outside the range the tag was applied to.
    Missing,
    Failed,
    Answered(&'a Probabilities),
}

pub struct StateInput<'a> {
    pub human: Option<ValueId>,
    /// `false` when the photo's kind rules the tag out, even if there is an answer. An
    /// unsure kind counts as an ordinary photo.
    pub applies: bool,
    pub ai: AiOutcome<'a>,
    pub pass: PassScore,
}

/// The only place where a tag state is decided. A human answer always wins.
pub fn resolve(input: &StateInput<'_>) -> Resolved {
    let without_value = |state| Resolved {
        state,
        value: None,
        runner_up: None,
    };
    if input.human.is_some() {
        return Resolved {
            value: input.human,
            ..without_value(TagState::Human)
        };
    }
    if !input.applies {
        return without_value(TagState::NotApplicable);
    }
    let probabilities = match input.ai {
        AiOutcome::Missing => return without_value(TagState::NotAnalyzed),
        AiOutcome::Failed => return without_value(TagState::Failed),
        AiOutcome::Answered(Probabilities(values)) => values,
    };
    let mut ranked: Vec<_> = probabilities.iter().collect();
    // Stable, so equal values keep the order of their ids.
    ranked.sort_by(|a, b| b.1.total_cmp(a.1));
    match ranked[..] {
        [] => without_value(TagState::Failed),
        [(&value, &probability), ..] if probability >= input.pass.0 => Resolved {
            value: Some(value),
            ..without_value(TagState::Auto)
        },
        [(&value, _), ref rest @ ..] => Resolved {
            state: TagState::Unsure,
            value: Some(value),
            runner_up: rest.first().map(|(value, _)| **value),
        },
    }
}
