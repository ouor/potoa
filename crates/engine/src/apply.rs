//! Which photos a tag is asked about (PRD TAG-6, TAG-11).

use std::collections::HashSet;

use potoa_core::{
    AppError, AppResult, ErrorCode,
    ids::{JobId, TagId},
};
use potoa_store::{
    analysis::{self as rows, Range},
    search,
    tags::{self, TagRow},
    trial, undo,
};

use crate::{
    Engine,
    jobs::{
        JobKind,
        plan::{Plan, QuestionSet, Questions, Scope},
    },
    tags::{ApplyEstimate, ApplyTarget},
};

impl Engine {
    /// Also for built-in wording: what asking it alone, once edited, would take.
    pub fn estimate_apply(&self, tag: TagId, target: ApplyTarget) -> AppResult<ApplyEstimate> {
        let tag = self.context.store.read(|db| tags::get(db, tag))?;
        let plan = self.plan_apply(&tag, &target)?;
        self.estimate(&plan)
    }

    /// For tags that are asked separately. Also turns a draft into a real tag.
    pub fn apply_tag(&self, tag: TagId, target: ApplyTarget) -> AppResult<JobId> {
        let tag = self.separate_tag(tag)?;
        let store = &self.context.store;
        if !store.read(|db| trial::is_finished(db, tag.revision))? {
            return Err(AppError::new(
                ErrorCode::TrialRequired,
                "this question was not tried",
            ));
        }
        let fixed = match &target {
            ApplyTarget::Everything => None,
            ApplyTarget::Search { .. } => Some(self.plan_apply(&tag, &target)?.photo_ids()),
        };
        store.write(|db| {
            rows::confirm(db, tag.id)?;
            if fixed.is_none() {
                rows::apply_to_everything(db, tag.revision)?;
            }
            undo::forget(db)
        })?;
        let scope = Scope {
            questions: Questions::Tag {
                tag: tag.id,
                revision: tag.revision,
            },
            fixed: fixed.is_some(),
            search: match target {
                ApplyTarget::Everything => None,
                ApplyTarget::Search { query } => Some(query),
            },
        };
        self.start_job(JobKind::Tags, &scope, fixed.as_deref())
    }

    /// Keeps the tag for the trial photos, to be applied later.
    pub fn confirm_tag(&self, tag: TagId) -> AppResult<()> {
        let tag = self.separate_tag(tag)?;
        Ok(self.context.store.write(|db| {
            rows::confirm(db, tag.id)?;
            undo::forget(db)
        })?)
    }

    /// The built-in questions are asked about every photo anyway, so they cannot be applied.
    pub(crate) fn separate_tag(&self, tag: TagId) -> AppResult<TagRow> {
        let tags = self.context.store.read(rows::separate_tags)?;
        tags.into_iter()
            .find(|found| found.id == tag)
            .ok_or_else(|| AppError::invalid("tag", "not a tag that is asked alone"))
    }

    /// Without the photos that have an answer already.
    fn plan_apply(&self, tag: &TagRow, target: &ApplyTarget) -> AppResult<Plan> {
        let set = QuestionSet::separate(tag, &self.context.ports.models.decision_identity());
        Ok(self.context.store.read(|db| {
            let mut plan = Plan::new(db, vec![set], Range::Everything)?;
            if let ApplyTarget::Search { query } = target {
                let hits = search::find(db, query)?;
                let shown = hits.iter().filter(|hit| hit.is_shown(query));
                let shown: HashSet<_> = shown.map(|hit| hit.photo).collect();
                plan.queue.retain(|todo| shown.contains(&todo.photo.photo));
            }
            Ok(plan)
        })?)
    }

    pub(crate) fn estimate(&self, plan: &Plan) -> AppResult<ApplyEstimate> {
        let identity = self.context.ports.models.decision_identity();
        let speeds = self
            .context
            .store
            .read(|db| plan.expected_speeds(db, &identity))?;
        Ok(ApplyEstimate {
            photos: plan.queue.len() as u32,
            seconds: plan.seconds(&speeds),
        })
    }
}
