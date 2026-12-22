//! Making and improving a tag with the help of a model and the user's answers
//! (PRD TAG-4, 5, 8, S5).

use potoa_core::{
    AppError, AppResult, ErrorCode,
    criteria::{self, TagDefinition, ValueDefinition},
    ids::{TagId, ValueId},
    ports::Feedback,
    redirect::{Destination, RedirectContext, redirect},
    search::{DateCondition, SearchQuery, TagValueRef},
    tag::ValueRole,
};
use potoa_store::{
    StoreResult, Transaction, search,
    tags::{self, TagRow},
    trial,
};

use crate::{
    Engine, Event,
    search::is_place_named,
    tags::{DraftOutcome, GuessAnswer, TagQuestion},
    trial::Judged,
};

/// "10장 안팎"
const QUESTIONS: usize = 10;
const MAX_REQUEST_CHARS: usize = 200;
/// More would not fit into the draft model's context.
const MAX_FEEDBACK: usize = 20;

impl Engine {
    /// Checks the rules of `core::redirect` first, unless the user insists, and only
    /// then asks the draft model.
    pub fn draft_tag(&self, request: String, insist: bool) -> AppResult<DraftOutcome> {
        let request = request.trim().to_owned();
        if request.is_empty() || request.chars().count() > MAX_REQUEST_CHARS {
            return Err(AppError::invalid("request", "empty or too long"));
        }
        if !insist && let Some(found) = self.find_redirect(&request)? {
            return Ok(found);
        }
        let context = self.context.clone();
        let definition = self.jobs.on_ai_lane(move || {
            context
                .models
                .draft(|session, limit| session.draft(&request, limit))
        })?;
        // The model may name something that a built-in tag finds already.
        if !insist && let Some(found) = self.find_redirect(&definition.name)? {
            return Ok(found);
        }
        Ok(DraftOutcome::Draft { definition })
    }

    fn find_redirect(&self, request: &str) -> AppResult<Option<DraftOutcome>> {
        let places = &self.context.ports.places;
        let is_place = |name: &str| places.as_ref().is_some_and(|places| places.is_place(name));
        Ok(self
            .context
            .store
            .read(|db| find_redirect(db, request, &is_place))?)
    }

    /// About ten, closest to the pass score first. Empty when the AI is sure everywhere.
    pub fn list_tag_questions(&self, tag: TagId) -> AppResult<Vec<TagQuestion>> {
        let judged = self
            .context
            .store
            .read(|db| Judged::current(db, &tags::get(db, tag)?))?;
        let judged = judged.ok_or_else(not_tried)?;
        let mut open: Vec<_> = judged
            .guesses
            .iter()
            .filter(|(_, guess)| !guess.sure)
            .filter(|(photo, _)| !judged.human.contains_key(photo) && !judged.held.contains(photo))
            .collect();
        // All of them are below the pass score, so the most probable are the closest.
        open.sort_by(|a, b| b.1.probability.total_cmp(&a.1.probability));
        open.truncate(QUESTIONS);
        Ok(open
            .into_iter()
            .map(|(photo, guess)| TagQuestion {
                photo: *photo,
                guess: guess.value,
            })
            .collect())
    }

    /// Counts as a decision of the user, like an answer in the review box.
    pub fn answer_tag_question(
        &self,
        tag: TagId,
        question: TagQuestion,
        answer: GuessAnswer,
    ) -> AppResult<()> {
        let tag = self.context.store.read(|db| tags::get(db, tag))?;
        let right = match answer {
            GuessAnswer::Unknown => return Ok(()),
            GuessAnswer::Right => true,
            GuessAnswer::Wrong => false,
        };
        let TagQuestion { photo, guess } = question;
        let store = &self.context.store;
        store.write(|db| trial::judge_guess(db, photo, &tag, guess, right))?;
        self.context.events.emit(Event::LibraryChanged);
        Ok(())
    }

    /// A proposal only. `update_tag` applies it. `None` when the model has nothing better:
    /// trying the same words again would only cost time.
    pub fn suggest_revision(&self, tag: TagId) -> AppResult<Option<TagDefinition>> {
        let (tag, feedback) = self.context.store.read(|db| {
            let tag = tags::get(db, tag)?;
            let feedback = feedback(db, &tag)?;
            Ok((tag, feedback))
        })?;
        if feedback.is_empty() {
            return Err(AppError::invalid("answers", "no answers to learn from"));
        }
        let current = definition(&tag);
        let definition = current.clone();
        let context = self.context.clone();
        let revised = self.jobs.on_ai_lane(move || {
            context
                .models
                .draft(|session, limit| session.revise(&definition, &feedback, limit))
        })?;
        Ok((!criteria::says_the_same(&current, &revised)).then_some(revised))
    }
}

/// Looks for the feature a request belongs to, with its search ready to open.
fn find_redirect(
    db: &Transaction<'_>,
    request: &str,
    is_place: &dyn Fn(&str) -> bool,
) -> StoreResult<Option<DraftOutcome>> {
    let people = search::people(db)?;
    let names: Vec<_> = people.iter().map(|person| person.name.clone()).collect();
    let context = RedirectContext {
        people: &names,
        is_place,
    };
    let Some(destination) = redirect(request, &context) else {
        return Ok(None);
    };
    let mut query = SearchQuery::default();
    let mut tag = None;
    match &destination {
        Destination::Person(name) => {
            query.people = people.iter().filter(|p| p.name == *name).map(|p| p.id).collect();
        }
        Destination::Place(name) => {
            let mut places = search::places(db)?;
            places.retain(|place| is_place_named(&place.name, name));
            query.places = places.iter().map(|place| place.id).collect();
        }
        Destination::Date(date) => {
            query.dates = date
                .iter()
                .map(|&date| DateCondition::Range { from: date, to: date })
                .collect();
        }
        Destination::BuiltinTag { tag: key, value } => {
            let tags = tags::list(db)?;
            let builtin = tags
                .into_iter()
                .find(|tag| tag.builtin_key.as_deref() == Some(key));
            if let Some(found) = builtin {
                let wanted = found.values.iter().find(|v| match value {
                    Some(value) => v.key == *value,
                    None => v.role == ValueRole::Yes,
                });
                query.values = wanted
                    .map(|value| TagValueRef {
                        tag: found.id,
                        value: value.id,
                    })
                    .into_iter()
                    .collect();
                tag = Some(found.id);
            }
        }
    }
    let query = (query != SearchQuery::default()).then_some(query);
    Ok(Some(DraftOutcome::Redirect {
        to: destination.kind(),
        photos: query.as_ref().map_or(Ok(0), |query| search::count(db, query))?,
        query,
        tag,
    }))
}

fn definition(tag: &TagRow) -> TagDefinition {
    TagDefinition {
        name: tag.name.clone(),
        kind: tag.kind,
        scope: tag.scope,
        question: tag.question.clone(),
        values: tag
            .values
            .iter()
            .map(|value| ValueDefinition {
                label: value.label.clone(),
                criterion: value.criterion.clone(),
            })
            .collect(),
    }
}

/// Trial photos the user decided about, those the model got wrong first.
fn feedback(db: &Transaction<'_>, tag: &TagRow) -> StoreResult<Vec<Feedback>> {
    let Some(judged) = Judged::current(db, tag)? else {
        return Ok(Vec::new());
    };
    let label = |id: ValueId| {
        tag.values
            .iter()
            .find(|value| value.id == id)
            .map(|value| value.label.clone())
    };
    let mut all = Vec::new();
    for (photo, guess) in &judged.guesses {
        let human = match judged.human.get(photo) {
            Some(value) => label(*value),
            None if judged.held.contains(photo) => label(guess.value).map(|wrong| format!("{wrong} 아님")),
            None => None,
        };
        if let Some((model_answer, human_answer)) = label(guess.value).zip(human) {
            all.push(Feedback {
                model_answer,
                human_answer,
            });
        }
    }
    all.sort_by_key(|photo| photo.model_answer == photo.human_answer);
    all.truncate(MAX_FEEDBACK);
    Ok(all)
}

fn not_tried() -> AppError {
    AppError::new(ErrorCode::TrialRequired, "the question was not tried")
}
