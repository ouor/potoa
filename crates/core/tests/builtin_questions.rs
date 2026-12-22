//! The pass scores were measured with exactly these questions.

use potoa_core::{builtin::TAGS, tag::TagKind};
use serde_json::{Map, Value, json};

#[test]
fn builtin_tags_ask_the_measured_questions_in_order() {
    let measured: Map<String, Value> =
        serde_json::from_str(include_str!("../../../tools/model-bench/builtin-questions.json")).unwrap();
    let ours: Map<String, Value> = TAGS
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
    // As text, because the order counts too.
    assert_eq!(Value::from(ours).to_string(), Value::from(measured).to_string());
}
