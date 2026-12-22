//! Tag drafts and better questions from a small language model: `POST /v1/chat/completions`.
//!
//! The prompts are Korean because the requests are (SPIKE.md). The model never sees a photo.

use std::{ffi::OsString, fmt::Write as _, path::Path, time::Duration};

use potoa_core::{
    AppError, AppResult, ErrorCode,
    criteria::{MAX_NAME_CHARS, TagDefinition, ValueDefinition},
    ports::{Device, DraftSession, Feedback},
    tag::{TagKind, TagScope},
};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};

use crate::server::{Running, Server};

/// Long criteria would not fit next to a photo.
const MAX_CRITERION_CHARS: usize = 120;

const DRAFT: &str = include_str!("draft-prompt.txt");
const REVISE: &str = include_str!("revise-prompt.txt");

pub struct Draft(Server);

impl Draft {
    pub fn start(running: &Running, program: &Path, model: &Path, device: Device) -> AppResult<Self> {
        let mut arguments: Vec<OsString> = vec!["-m".into(), model.into()];
        arguments.extend(["-c", "4096", "--jinja"].map(OsString::from));
        Ok(Self(Server::start(running, program, &arguments, device)?))
    }

    fn complete<T: DeserializeOwned>(
        &self,
        system: &str,
        user: &str,
        schema: Value,
        timeout: Duration,
    ) -> AppResult<T> {
        let body = json!({
            "messages": [{"role": "system", "content": system}, {"role": "user", "content": user}],
            "temperature": 0,
            "max_tokens": 600,
            "chat_template_kwargs": {"enable_thinking": false},
            "response_format": {"type": "json_schema", "json_schema": {"name": "answer", "schema": schema}},
        });
        let completion: Completion = self.0.post("/v1/chat/completions", &body, timeout)?;
        completion
            .choices
            .first()
            .and_then(|choice| serde_json::from_str(&choice.message.content).ok())
            .ok_or_else(|| AppError::new(ErrorCode::ModelFailed, "the draft is not the promised JSON"))
    }
}

#[derive(Deserialize)]
struct Completion {
    choices: Vec<Choice>,
}

#[derive(Deserialize)]
struct Choice {
    message: Message,
}

#[derive(Deserialize)]
struct Message {
    content: String,
}

#[derive(Deserialize)]
struct DraftReply {
    name: String,
    r#type: ReplyKind,
    values: Vec<String>,
    criterion: String,
}

#[derive(Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum ReplyKind {
    YesNo,
    Choice,
}

impl DraftSession for Draft {
    fn draft(&mut self, request: &str, timeout: Duration) -> AppResult<TagDefinition> {
        let schema = json!({
            "type": "object",
            "additionalProperties": false,
            "required": ["route", "name", "type", "values", "criterion"],
            "properties": {
                // Not used: rules decide this first. Asked because the prompt was measured with it.
                "route": {"enum": ["tag", "place", "date", "person"]},
                "name": {"type": "string", "minLength": 1, "maxLength": MAX_NAME_CHARS},
                "type": {"enum": ["yes_no", "choice"]},
                "values": {
                    "type": "array",
                    "maxItems": 8,
                    "items": {"type": "string", "minLength": 1, "maxLength": MAX_NAME_CHARS},
                },
                "criterion": {"type": "string", "minLength": 1, "maxLength": MAX_CRITERION_CHARS},
            },
        });
        let reply: DraftReply =
            self.complete(DRAFT.trim_end(), &format!("요청 \"{request}\""), schema, timeout)?;
        Ok(definition(reply))
    }

    fn revise(
        &mut self,
        definition: &TagDefinition,
        feedback: &[Feedback],
        timeout: Duration,
    ) -> AppResult<TagDefinition> {
        // One field for every text that may change, so nothing can be added or lost. "No"
        // only says that "yes" does not fit, and the model spoiled it.
        let criteria = match definition.kind {
            TagKind::YesNo => 1,
            TagKind::Choice => definition.values.len(),
        };
        let text = json!({"type": "string", "minLength": 1, "maxLength": MAX_CRITERION_CHARS});
        let fields: Vec<_> = (0..criteria).map(|i| format!("criterion{i}")).collect();
        let mut schema = json!({
            "type": "object",
            "additionalProperties": false,
            "required": ["question"],
            "properties": {"question": text},
        });
        for field in &fields {
            schema["required"]
                .as_array_mut()
                .into_iter()
                .for_each(|required| required.push(field.as_str().into()));
            schema["properties"][field] = text.clone();
        }
        let user = revision_request(definition, feedback);
        let reply: serde_json::Map<String, Value> =
            self.complete(REVISE.trim_end(), &user, schema, timeout)?;
        let read = |field: &str| reply.get(field).and_then(Value::as_str).map(str::to_owned);
        let mut revised = definition.clone();
        revised.question = read("question").unwrap_or(revised.question);
        for (value, field) in revised.values.iter_mut().zip(&fields) {
            value.criterion = read(field).unwrap_or_else(|| value.criterion.clone());
        }
        Ok(revised)
    }
}

fn definition(reply: DraftReply) -> TagDefinition {
    let choice = reply.r#type == ReplyKind::Choice && reply.values.len() >= 2;
    let name = reply.name.trim().to_owned();
    let value = |label: &str, criterion: &str| ValueDefinition {
        label: label.to_owned(),
        criterion: criterion.to_owned(),
    };
    let (kind, question, values) = if choice {
        let values = reply
            .values
            .iter()
            .map(|label| value(label.trim(), label.trim()))
            .collect();
        (TagKind::Choice, reply.criterion, values)
    } else {
        let values = vec![
            value("예", &reply.criterion),
            value("아니오", "위에 해당하지 않음"),
        ];
        // "컵 사진" must not become "컵 사진 사진인가?".
        let subject = name.strip_suffix("사진").unwrap_or(&name).trim_end();
        (TagKind::YesNo, format!("{subject} 사진인가?"), values)
    };
    TagDefinition {
        name,
        kind,
        scope: TagScope::OrdinaryPhotos,
        question,
        values,
    }
}

fn revision_request(definition: &TagDefinition, feedback: &[Feedback]) -> String {
    let mut text = format!("태그: {}\nquestion: {}\n", definition.name, definition.question);
    for (index, value) in definition.values.iter().enumerate() {
        // Writing to a String cannot fail.
        let _ = writeln!(text, "criterion{index} ({}): {}", value.label, value.criterion);
    }
    text.push_str("\n사람이 확인한 사진:\n");
    for photo in feedback {
        let verdict = if photo.model_answer == photo.human_answer {
            "맞음"
        } else {
            "틀림"
        };
        let _ = writeln!(
            text,
            "- {verdict}. 모델: {}, 사람: {}",
            photo.model_answer, photo.human_answer
        );
    }
    text
}
