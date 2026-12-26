//! Questions about a photo: `POST /v1/systemone`.

use std::{collections::BTreeMap, ffi::OsString, path::Path, time::Duration};

use base64::{Engine, prelude::BASE64_STANDARD};
use potoa_core::{
    AppError, AppResult, ErrorCode, builtin,
    ports::{DecisionSession, Device, Question, RawAnswer},
    tag::TagKind,
};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::{
    model::{AT_ONCE, BATCH},
    server::{Running, Server},
};

/// The shaders are built during the first request, which can take 20 seconds and more.
const WARM_UP_LIMIT: Duration = Duration::from_secs(600);
/// 1024 x 768, plain grey.
const WARM_UP_PHOTO: &[u8] = include_bytes!("warm-up.jpg");

pub struct Decision {
    server: Server,
    at_once: usize,
}

impl Decision {
    pub fn start(
        running: &Running,
        program: &Path,
        model: &Path,
        projector: &Path,
        device: Device,
    ) -> AppResult<Self> {
        let mut arguments: Vec<OsString> =
            vec!["-m".into(), model.into(), "--mmproj".into(), projector.into()];
        arguments.extend(["-c", BATCH, "-b", BATCH, "-ub", BATCH].map(OsString::from));
        let session = Self {
            server: Server::start(running, program, &arguments, device)?,
            at_once: match device {
                Device::Gpu => AT_ONCE,
                Device::GpuLowMemory | Device::Cpu => 1,
            },
        };
        let questions: Vec<_> = builtin::TAGS.iter().map(Question::from).collect();
        session.ask(WARM_UP_PHOTO, &questions, WARM_UP_LIMIT)?;
        Ok(session)
    }
}

impl DecisionSession for Decision {
    fn at_once(&self) -> usize {
        self.at_once
    }

    fn ask(
        &self,
        jpeg: &[u8],
        questions: &[Question],
        timeout: Duration,
    ) -> AppResult<BTreeMap<String, RawAnswer>> {
        let reply: Reply = self
            .server
            .post("/v1/systemone", &body(jpeg, questions), timeout)?;
        questions
            .iter()
            .map(|question| {
                let answer = reply.answers.get(&question.key).and_then(|a| a.check(question));
                let answer = answer.ok_or_else(|| {
                    AppError::new(ErrorCode::ModelFailed, "an answer is missing or incomplete")
                })?;
                Ok((question.key.clone(), answer))
            })
            .collect()
    }
}

/// The order of questions and options is part of what the model reads.
fn body(jpeg: &[u8], questions: &[Question]) -> Value {
    let questions: Map<_, _> = questions
        .iter()
        .map(|question| (question.key.clone(), question_json(question)))
        .collect();
    json!({
        "state": null,
        "images": [format!("data:image/jpeg;base64,{}", BASE64_STANDARD.encode(jpeg))],
        "questions": questions,
    })
}

fn question_json(question: &Question) -> Value {
    let kind = match question.kind {
        TagKind::YesNo => "noul",
        TagKind::Choice => "choice",
    };
    let mut json = json!({"type": kind, "instructions": question.instructions});
    if !question.options.is_empty() {
        let criteria: Map<_, _> = question
            .options
            .iter()
            .map(|(key, criterion)| (key.clone(), Value::from(criterion.as_str())))
            .collect();
        json["criteria"] = criteria.into();
    }
    json
}

#[derive(Deserialize)]
struct Reply {
    answers: BTreeMap<String, Answer>,
}

#[derive(Deserialize)]
struct Answer {
    noul: Option<f64>,
    probabilities: Option<BTreeMap<String, f64>>,
}

impl Answer {
    fn check(&self, question: &Question) -> Option<RawAnswer> {
        match question.kind {
            TagKind::YesNo => self.noul.map(RawAnswer::Yes),
            TagKind::Choice => self
                .probabilities
                .clone()
                .filter(|found| question.options.iter().all(|(key, _)| found.contains_key(key)))
                .map(RawAnswer::Choice),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_built_in_request_is_the_measured_one() {
        let measured: Value =
            serde_json::from_str(include_str!("../../../tools/model-bench/builtin-questions.json")).unwrap();
        let questions: Vec<_> = builtin::TAGS.iter().map(Question::from).collect();
        // As text, because the order counts.
        assert_eq!(
            body(b"", &questions)["questions"].to_string(),
            measured.to_string()
        );
    }
}
