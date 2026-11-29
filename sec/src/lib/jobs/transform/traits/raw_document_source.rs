//! # Raw Document Source
//!
//! Provides [`RawDocumentSource`], the port through which a transform plan step takes the
//! references to stored raw documents, and [`Taken`], what one take hands out.

use async_trait::async_trait;

use crate::jobs::transform::{RawDocumentRef, RawDocumentSourceError};

/// The references of one take, and the receipt that acknowledges them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Taken<R> {
    /// Every reference that the source hands out for its path.
    pub references: Vec<RawDocumentRef>,
    /// What the source needs to acknowledge the references, for example the IDs of queue
    /// messages.
    pub receipt: R,
}

/// A source of references to stored raw documents.
///
/// A plan step takes the references, writes its plan, then acknowledges them. From then on, the
/// plan holds the work. A source that keeps no state, such as a listing of the store, has nothing
/// to acknowledge.
#[async_trait]
pub trait RawDocumentSource: Send + Sync {
    /// What [`acknowledge`](Self::acknowledge) takes back from a [`Taken`].
    type Receipt: Send;

    /// Hands out every reference of the path of the source.
    ///
    /// # Errors
    ///
    /// Returns a [`RawDocumentSourceError`] if the source cannot read its references.
    async fn take(&self) -> Result<Taken<Self::Receipt>, RawDocumentSourceError>;

    /// Acknowledges the references of the take that gave `receipt`, so the source does not hand
    /// them out again.
    ///
    /// # Errors
    ///
    /// Returns a [`RawDocumentSourceError`] if the source cannot record the acknowledgement.
    async fn acknowledge(&self, receipt: Self::Receipt) -> Result<(), RawDocumentSourceError>;
}
