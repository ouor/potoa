//! The pass scores were measured with exactly these questions.

use potoa_core::{
    builtin::{QUESTION_SET, TAGS},
    tag::TagKind,
};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

#[test]
fn builtin_tags_ask_the_measured_questions_in_order() {
    let measured: Map<String, Value> =
        serde_json::from_str(include_str!("../../../tools/model-bench/builtin-questions.json")).unwrap();
    // As text, because the order counts too.
    assert_eq!(questions(), Value::from(measured).to_string());
}

/// If this fails, count [`QUESTION_SET`] up and put the new pair here. With the old name,
/// photos that have answers would never be asked the new questions.
#[test]
fn other_questions_have_another_name() {
    let hash: String = Sha256::digest(questions())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    assert_eq!(
        (QUESTION_SET, hash.as_str()),
        (
            "builtin:1",
            "efcd27a2094ae66c58a9b86804ebbedb572d94838d0cee2befb0f2fb3d17c644"
        )
    );
}

fn questions() -> String {
    let questions: Map<String, Value> = TAGS
        .iter()
        .map(|tag| {
            let kind = match tag.kind {
                TagKind::YesNo => "noul",
                TagKind::Choice => "choice",
            };
            let mut question = json!({ "type": kind, "instructions": tag.question });
            let criteria: Map<String, Value> = tag
                .values
                .iter()
                .filter_map(|v| Some((v.key.to_owned(), v.criterion?.into())))
                .collect();
            if !criteria.is_empty() {
                question["criteria"] = criteria.into();
            }
            (tag.key.to_owned(), question)
        })
        .collect();
    Value::from(questions).to_string()
}
