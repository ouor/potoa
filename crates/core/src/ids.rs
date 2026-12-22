//! Row ids. `u32` so that JavaScript numbers hold them exactly.

macro_rules! ids {
    ($($(#[$doc:meta])* $name:ident),* $(,)?) => {$(
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize, specta::Type)]
        #[serde(transparent)]
        pub struct $name(pub u32);
    )*};
}

ids! {
    FolderId,
    /// One image content. Several files can hold the same photo.
    PhotoId,
    /// One path on disk.
    FileId,
    TagId,
    ValueId,
    /// One immutable version of a tag's question.
    RevisionId,
    FaceId,
    /// A group of similar faces, named or not.
    ClusterId,
    PersonId,
    PlaceId,
    JobId,
    SaveRunId,
    SavePreviewId,
    CopyRunId,
    CopyPreviewId,
    /// Never used again, so that an old "취소" cannot mean a newer step.
    ChangeId,
}
