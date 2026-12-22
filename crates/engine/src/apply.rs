//! Which photos a tag is asked about (PRD TAG-6, TAG-11).

use std::collections::HashSet;

use potoa_core::{AppError, AppResult, ErrorCode, ids::TagId};
use potoa_store::{
    StoreResult, Transaction,
    analysis::{self as rows, Range},
    search,
    tags::{self, TagRow},
    trial, undo,
};

use crate::{
    Engine,
    jobs::{
        JobKind, NewJob,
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

    /// For tags that are asked separately. Also turns drafts into real tags. All of them or,
    /// after an error, none.
    pub fn apply_tags(&self, tags: Vec<TagId>, target: ApplyTarget) -> AppResult<()> {
        let tags = self.separate_tags(tags)?;
        let tried = |db: &Transaction<'_>| {
            let revisions = tags.iter().map(|tag| trial::is_finished(db, tag.revision));
            revisions.collect::<StoreResult<Vec<_>>>()
        };
        if self.context.store.read(tried)?.contains(&false) {
            return Err(AppError::new(
                ErrorCode::TrialRequired,
                "this question was not tried",
            ));
        }
        let search = match &target {
            ApplyTarget::Everything => None,
            ApplyTarget::Search { query } => Some(query),
        };
        let mut jobs = Vec::new();
        for tag in &tags {
            let scope = Scope {
                questions: Questions::Tag {
                    tag: tag.id,
                    revision: tag.revision,
                },
                fixed: search.is_some(),
                search: search.cloned(),
            };
            let plan = search.map(|_| self.plan_apply(tag, &target)).transpose()?;
            jobs.push(NewJob::new(&scope, plan.map(|plan| plan.photo_ids()))?);
        }
        self.jobs.start_with(JobKind::Tags, jobs, |db| {
            for tag in &tags {
                rows::confirm(db, tag.id)?;
                if search.is_none() {
                    rows::apply_to_everything(db, tag.revision)?;
                }
            }
            undo::forget(db)
        })?;
        Ok(())
    }

    /// Keeps the tags for the trial photos, to be applied later. All or none, as above.
    pub fn confirm_tags(&self, tags: Vec<TagId>) -> AppResult<()> {
        let tags = self.separate_tags(tags)?;
        Ok(self.context.store.write(|db| {
            for tag in &tags {
                rows::confirm(db, tag.id)?;
            }
            undo::forget(db)
        })?)
    }

    /// The built-in questions are asked about every photo anyway, so they cannot be applied.
    fn separate_tags(&self, mut wanted: Vec<TagId>) -> AppResult<Vec<TagRow>> {
        wanted.sort_unstable();
        wanted.dedup();
        let mut tags = self.context.store.read(rows::separate_tags)?;
        tags.retain(|tag| wanted.contains(&tag.id));
        if tags.len() < wanted.len() {
            return Err(AppError::invalid("tags", "not a tag that is asked alone"));
        }
        Ok(tags)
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
            seconds: plan.seconds(&speeds, 0.0),
        })
    }
}
