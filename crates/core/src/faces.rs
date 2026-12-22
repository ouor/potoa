//! Grouping faces under the decisions people already made (PRD 4.4).

use crate::ids::{ClusterId, FaceId, PhotoId};

/// Unit-length SFace vector.
#[derive(Debug, Clone, PartialEq)]
pub struct Embedding(pub Box<[f32; 128]>);

/// Cosine similarities. First values from SPIKE.md; children are not measured yet.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GroupingScores {
    pub join: f32,
    pub ask_from: f32,
}

impl Default for GroupingScores {
    fn default() -> Self {
        Self {
            join: 0.40,
            ask_from: 0.25,
        }
    }
}

#[derive(Debug, Clone)]
pub struct FaceRecord {
    pub face: FaceId,
    pub photo: PhotoId,
    pub embedding: Embedding,
    /// Set for faces of named clusters and faces a person moved. These never move again.
    pub fixed: Option<ClusterId>,
}

/// Answers are kept between faces, not clusters, so they survive regrouping.
#[derive(Debug, Clone, Default)]
pub struct Constraints {
    pub same: Vec<(FaceId, FaceId)>,
    pub different: Vec<(FaceId, FaceId)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Grouping {
    /// New groups of faces that had no fixed cluster.
    pub groups: Vec<Vec<FaceId>>,
}

/// Average linkage at `scores.join`. The result does not depend on the input order.
/// New faces never join a fixed cluster by themselves (PPL-8).
pub fn group(_faces: &[FaceRecord], _constraints: &Constraints, _scores: GroupingScores) -> Grouping {
    todo!("implemented in core track D")
}
