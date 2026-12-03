//! # Bucket Count
//!
//! Provides [`bucket_count()`], the number K of buckets of the bucket split of one Notes file, and
//! [`BUCKET_TEXT_BYTES`], the text size of one bucket.

use std::num::NonZeroU64;

use crate::shared::notes_archive::{NotesArchive, NotesTable};

/// The text size of `num.tsv` and `txt.tsv` that one bucket of the bucket split holds: 256 MB.
pub const BUCKET_TEXT_BYTES: u64 = 256_000_000;

/// Returns the number K of buckets of `archive`: the unzipped size of `num.tsv` plus `txt.tsv`
/// from the ZIP index, divided by [`BUCKET_TEXT_BYTES`] and rounded up. K is at least 1.
#[must_use]
pub fn bucket_count(archive: &NotesArchive) -> NonZeroU64 {
    buckets_for(text_size(archive))
}

fn text_size(archive: &NotesArchive) -> u64 {
    archive.unzipped_size(NotesTable::Num) + archive.unzipped_size(NotesTable::Txt)
}

fn buckets_for(text_size: u64) -> NonZeroU64 {
    NonZeroU64::new(text_size.div_ceil(BUCKET_TEXT_BYTES)).unwrap_or(NonZeroU64::MIN)
}

#[cfg(test)]
mod tests {
    use bytes::Bytes;
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::tests::fixtures::sample_notes_archive::NotesZipBuilder;

    #[test]
    fn should_return_one_bucket_for_the_sample_archive() {
        let archive = NotesArchive::open(&Bytes::from(NotesZipBuilder::sample().build()))
            .expect("Given the sample members, the container checks should always pass");

        let expected_result = 1;

        let result = bucket_count(&archive).get();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_add_the_sizes_of_num_tsv_and_txt_tsv_for_the_text_size() {
        let mut builder = NotesZipBuilder::sample();
        builder.member_mut("num.tsv").content = b"0123456789".to_vec();
        builder.member_mut("txt.tsv").content = b"0123456".to_vec();
        let archive = NotesArchive::open(&Bytes::from(builder.build()))
            .expect("Given the sample members, the container checks should always pass");

        let expected_result = 17;

        let result = text_size(&archive);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_one_bucket_when_the_tables_hold_no_text() {
        let text_size = 0;

        let expected_result = 1;

        let result = buckets_for(text_size).get();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_one_bucket_when_the_text_fills_exactly_one_bucket() {
        let text_size = BUCKET_TEXT_BYTES;

        let expected_result = 1;

        let result = buckets_for(text_size).get();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_round_up_when_the_text_passes_one_bucket_by_one_byte() {
        let text_size = BUCKET_TEXT_BYTES + 1;

        let expected_result = 2;

        let result = buckets_for(text_size).get();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_eleven_buckets_when_the_text_passes_ten_buckets() {
        let text_size = 10 * BUCKET_TEXT_BYTES + 1;

        let expected_result = 11;

        let result = buckets_for(text_size).get();

        assert_eq!(result, expected_result);
    }
}
