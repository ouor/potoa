//! Definitions people write: names, values and questions (PRD TAG-2, 7, 8, 9, PPL-2).

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::{
    AppError, AppResult,
    tag::{TagKind, TagScope, ValueRole},
};

pub const MAX_NAME_CHARS: usize = 20;
/// IPTC keywords hold 64 bytes.
pub const MAX_NAME_BYTES: usize = 64;
pub const FORBIDDEN_IN_NAMES: [char; 2] = [',', ';'];
pub const MAX_CRITERION_CHARS: usize = 200;
/// The question and all criteria together. Keeps them and a photo inside the model's batch
/// (ARCHITECTURE.md 5): 1,350 characters and a square photo were 1,905 of 2,048 tokens.
pub const MAX_QUESTION_CHARS: usize = 1200;
/// Values of a choice, without "해당 없음" and "모르겠음".
pub const MIN_VALUES: usize = 2;
pub const MAX_VALUES: usize = 8;
const NOT_APPLICABLE: &str = "해당 없음";

/// An editable tag definition, drafted by a model or typed by a person.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct TagDefinition {
    pub name: String,
    pub kind: TagKind,
    pub scope: TagScope,
    pub question: String,
    /// A yes/no tag has none, or two criteria: what counts as yes and as no.
    pub values: Vec<ValueDefinition>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ValueDefinition {
    pub label: String,
    pub criterion: String,
}

/// Checks names against each other and `taken`, and adds "해당 없음" when it is missing.
/// The result is trimmed and complete, ready to be stored.
///
/// The field of an error is `name`, `question`, `values` or `values.<index>`, and its
/// detail one of the constants in [`problem`].
pub fn validate(definition: TagDefinition, taken: &[String]) -> AppResult<TagDefinition> {
    let name = checked_name("name", &definition.name)?;
    let mut used: Vec<String> = taken.iter().map(|word| word.to_lowercase()).collect();
    claim("name", &name, &mut used)?;
    let question = checked_text("question", &definition.question)?;
    let values = match definition.kind {
        TagKind::YesNo => yes_no_values(definition.values)?,
        TagKind::Choice => choice_values(definition.values, used)?,
    };
    let criteria = values.iter().map(|value| value.criterion.as_str());
    let texts = criteria.chain([question.as_str()]);
    if texts.map(|text| text.chars().count()).sum::<usize>() > MAX_QUESTION_CHARS {
        return Err(AppError::invalid("values", problem::TOO_LONG_TOGETHER));
    }
    Ok(TagDefinition {
        name,
        question,
        values,
        ..definition
    })
}

/// A name for a tag, value or person: trimmed and short enough for IPTC keywords.
pub fn checked_name(field: impl Into<String>, name: &str) -> AppResult<String> {
    let name = name.trim();
    let problem = if name.is_empty() {
        problem::EMPTY
    } else if name.contains(FORBIDDEN_IN_NAMES) || name.contains(char::is_control) {
        problem::FORBIDDEN_CHARACTER
    } else if name.chars().count() > MAX_NAME_CHARS {
        problem::TOO_LONG
    } else if name.len() > MAX_NAME_BYTES {
        problem::TOO_MANY_BYTES
    } else {
        return Ok(name.to_owned());
    };
    Err(AppError::invalid(field, problem))
}

/// What a value label means. Labels that say "none of these" get their own role.
pub fn role_of(label: &str) -> ValueRole {
    match label {
        NOT_APPLICABLE | "없음" => ValueRole::None,
        "모르겠음" => ValueRole::Unknown,
        _ => ValueRole::Normal,
    }
}

/// Reasons why a definition is refused, in the `detail` of the error. The UI words them.
pub mod problem {
    pub const EMPTY: &str = "empty";
    pub const TAKEN: &str = "taken";
    pub const TOO_LONG: &str = "tooLong";
    /// Each criterion is short enough, but not all of them together.
    pub const TOO_LONG_TOGETHER: &str = "tooLongTogether";
    pub const TOO_MANY_BYTES: &str = "tooManyBytes";
    pub const FORBIDDEN_CHARACTER: &str = "forbiddenCharacter";
    pub const VALUE_COUNT: &str = "valueCount";
    /// People answered with a value that the new definition drops.
    pub const IN_USE: &str = "inUse";
    /// The name and values of a built-in tag and the kind of every tag cannot change.
    pub const FIXED: &str = "fixed";
}

fn yes_no_values(values: Vec<ValueDefinition>) -> AppResult<Vec<ValueDefinition>> {
    if values.iter().all(|value| value.criterion.trim().is_empty()) {
        return Ok(Vec::new());
    }
    if values.len() != 2 {
        return Err(AppError::invalid("values", problem::VALUE_COUNT));
    }
    let labeled = values.into_iter().zip(["예", "아니오"]).enumerate();
    labeled
        .map(|(index, (value, label))| {
            Ok(ValueDefinition {
                label: label.to_owned(),
                criterion: checked_text(format!("values.{index}"), &value.criterion)?,
            })
        })
        .collect()
}

fn choice_values(values: Vec<ValueDefinition>, mut used: Vec<String>) -> AppResult<Vec<ValueDefinition>> {
    let mut checked = Vec::with_capacity(values.len() + 1);
    for (index, value) in values.into_iter().enumerate() {
        let field = format!("values.{index}");
        let label = checked_name(field.clone(), &value.label)?;
        if role_of(&label) == ValueRole::Normal {
            claim(field.clone(), &label, &mut used)?;
        } else if checked.iter().any(|v: &ValueDefinition| v.label == label) {
            return Err(AppError::invalid(field, problem::TAKEN));
        }
        let criterion = if value.criterion.trim().is_empty() {
            label.clone()
        } else {
            checked_text(field, &value.criterion)?
        };
        checked.push(ValueDefinition { label, criterion });
    }
    let own = |v: &&ValueDefinition| role_of(&v.label) == ValueRole::Normal;
    let count = checked.iter().filter(own).count();
    if !(MIN_VALUES..=MAX_VALUES).contains(&count) {
        return Err(AppError::invalid("values", problem::VALUE_COUNT));
    }
    if count == checked.len() {
        checked.push(ValueDefinition {
            label: NOT_APPLICABLE.to_owned(),
            criterion: NOT_APPLICABLE.to_owned(),
        });
    }
    Ok(checked)
}

/// A question or criterion.
pub fn checked_text(field: impl Into<String>, text: &str) -> AppResult<String> {
    let text = text.trim();
    if text.is_empty() {
        Err(AppError::invalid(field, problem::EMPTY))
    } else if text.chars().count() > MAX_CRITERION_CHARS {
        Err(AppError::invalid(field, problem::TOO_LONG))
    } else {
        Ok(text.to_owned())
    }
}

/// Upper and lower case count as the same word.
fn claim(field: impl Into<String>, word: &str, used: &mut Vec<String>) -> AppResult<()> {
    let key = word.to_lowercase();
    if used.contains(&key) {
        return Err(AppError::invalid(field, problem::TAKEN));
    }
    used.push(key);
    Ok(())
}

/// Whether two wordings ask the same thing: only spaces, punctuation, the order of the
/// words or words without a meaning of their own differ. The draft model often gives
/// back what it got in this way.
pub fn says_the_same(a: &TagDefinition, b: &TagDefinition) -> bool {
    let same_values = a.values.len() == b.values.len()
        && a.values.iter().zip(&b.values).all(|(a, b)| {
            a.label == b.label && core_words(&a.criterion, &a.label) == core_words(&b.criterion, &b.label)
        });
    same_values && core_words(&a.question, "") == core_words(&b.question, "")
}

/// "예: 사진에 컵이 뚜렷하게 보임" and "컵이 분명히 보임" both give 컵이, 분명히, 보임.
fn core_words(text: &str, label: &str) -> BTreeSet<String> {
    const EMPTY: [&str; 6] = ["이", "사진", "사진에", "사진은", "사진이", "사진에서"];
    const CLEARLY: [&str; 5] = ["뚜렷하게", "뚜렷이", "분명하게", "명확하게", "명확히"];
    let text = text.trim();
    let after_label = text
        .strip_prefix(label)
        .and_then(|rest| rest.trim_start().strip_prefix(':'));
    let words = after_label
        .unwrap_or(text)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty() && !EMPTY.contains(word));
    words
        .map(|word| {
            if CLEARLY.contains(&word) {
                "분명히"
            } else {
                word
            }
        })
        .map(str::to_lowercase)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_criteria_together_have_a_limit() {
        let value = |label: &str, chars: usize| ValueDefinition {
            label: label.into(),
            criterion: "가".repeat(chars),
        };
        let check = |last: usize| {
            let definition = TagDefinition {
                name: "계절".into(),
                kind: TagKind::Choice,
                scope: TagScope::Everything,
                question: "가".repeat(200),
                values: [
                    ("봄", 200),
                    ("여름", 200),
                    ("가을", 200),
                    ("겨울", 200),
                    ("없음", last),
                ]
                .map(|(label, chars)| value(label, chars))
                .into(),
            };
            validate(definition, &[])
        };
        assert!(check(200).is_ok());
        let mut long = check(200).unwrap();
        long.values.insert(4, value("장마", 1));
        let error = validate(long, &[]).unwrap_err();
        assert_eq!(
            (error.field.as_deref(), error.detail.as_str()),
            (Some("values"), "tooLongTogether")
        );
    }

    #[test]
    fn the_same_words_in_another_dress_are_no_revision() {
        let tag = |question: &str, yes: &str| TagDefinition {
            name: "컵".into(),
            kind: TagKind::YesNo,
            scope: TagScope::OrdinaryPhotos,
            question: question.into(),
            values: vec![ValueDefinition {
                label: "예".into(),
                criterion: yes.into(),
            }],
        };
        let old = tag("컵 사진인가?", "사진에 컵이 분명히 보임");
        // All of these came from the draft model.
        for (question, yes) in [
            ("컵 사진인가?", "예: 사진에 컵이 분명히 보임"),
            ("이 사진은 컵 사진인가?", "컵이 사진에 분명히 보임"),
            ("컵 사진인가", "컵이 뚜렷하게 보임."),
        ] {
            assert!(says_the_same(&old, &tag(question, yes)), "{question} {yes}");
        }
        for (question, yes) in [
            ("사진에 컵이 조금이라도 보이는가?", "사진에 컵이 분명히 보임"),
            (
                "컵 사진인가?",
                "사진에 컵이 분명히 보임. 작거나 일부만 보여도 해당함",
            ),
            ("컵 사진인가?", "사진에 컵이 보이지 않음"),
        ] {
            assert!(!says_the_same(&old, &tag(question, yes)), "{question} {yes}");
        }
    }

    fn definition(name: &str, kind: TagKind, labels: &[&str]) -> TagDefinition {
        TagDefinition {
            name: name.to_owned(),
            kind,
            scope: TagScope::OrdinaryPhotos,
            question: "무엇인가?".to_owned(),
            values: labels
                .iter()
                .map(|label| ValueDefinition {
                    label: (*label).to_owned(),
                    criterion: String::new(),
                })
                .collect(),
        }
    }

    fn labels(definition: &TagDefinition) -> Vec<&str> {
        definition.values.iter().map(|v| v.label.as_str()).collect()
    }

    #[test]
    fn a_choice_always_has_a_way_out() {
        let added = validate(definition("날씨", TagKind::Choice, &["맑음", " 흐림 "]), &[]).unwrap();
        assert_eq!(labels(&added), ["맑음", "흐림", "해당 없음"]);
        assert_eq!(added.values[1].criterion, "흐림");
        let kept = validate(
            definition("날씨", TagKind::Choice, &["맑음", "비", "모르겠음"]),
            &[],
        )
        .unwrap();
        assert_eq!(labels(&kept), ["맑음", "비", "모르겠음"]);
        // The added value does not count towards the limit of eight.
        let eight = ["1", "2", "3", "4", "5", "6", "7", "8"];
        assert_eq!(
            validate(definition("수", TagKind::Choice, &eight), &[])
                .unwrap()
                .values
                .len(),
            9
        );
    }

    #[test]
    fn errors_name_the_field_and_the_reason() {
        let taken = ["바다".to_owned()];
        let long = "가".repeat(21);
        let many_bytes = "🚲".repeat(17);
        for (name, labels, field, reason) in [
            ("", &["a", "b"][..], "name", problem::EMPTY),
            ("바다", &["a", "b"], "name", problem::TAKEN),
            (&long, &["a", "b"], "name", problem::TOO_LONG),
            (&many_bytes, &["a", "b"], "name", problem::TOO_MANY_BYTES),
            ("비,눈", &["a", "b"], "name", problem::FORBIDDEN_CHARACTER),
            ("날씨", &["비", "바다"], "values.1", problem::TAKEN),
            ("날씨", &["비", "날씨"], "values.1", problem::TAKEN),
            ("날씨", &["A", "a"], "values.1", problem::TAKEN),
            ("날씨", &["비", "해당 없음"], "values", problem::VALUE_COUNT),
        ] {
            let error = validate(definition(name, TagKind::Choice, labels), &taken).unwrap_err();
            assert_eq!(
                (error.field.as_deref(), error.detail.as_str()),
                (Some(field), reason)
            );
        }
    }
}
