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

/// Pass scores for one strictness step.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PassScores {
    YesNo { yes: f64, no: f64 },
    Choice { at_least: f64 },
}

impl PassScores {
    /// First measured values (SPIKE.md). Change them here and nowhere else.
    pub const fn of(kind: TagKind, strictness: Strictness) -> Self {
        match (kind, strictness) {
            (TagKind::YesNo, Strictness::Strict) => Self::YesNo { yes: 0.90, no: 0.10 },
            (TagKind::YesNo, Strictness::Normal) => Self::YesNo { yes: 0.80, no: 0.20 },
            (TagKind::YesNo, Strictness::Loose) => Self::YesNo { yes: 0.70, no: 0.30 },
            (TagKind::Choice, Strictness::Strict) => Self::Choice { at_least: 0.80 },
            (TagKind::Choice, Strictness::Normal) => Self::Choice { at_least: 0.70 },
            (TagKind::Choice, Strictness::Loose) => Self::Choice { at_least: 0.60 },
        }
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
/// (`Unsure`); `runner_up` is the second guess, needed by "애매한 사진도 보기".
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
    pub scores: PassScores,
}

/// The only place where a tag state is decided. A human answer always wins.
pub fn resolve(_input: &StateInput<'_>) -> Resolved {
    todo!("implemented in core track A")
}
