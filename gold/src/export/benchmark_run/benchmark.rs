//! # Benchmark
//!
//! Provides [`Benchmark`], the benchmarks that score a release.

use std::fmt::{self, Display, Formatter};

/// A benchmark whose answer key is in the store of the benchmarks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Benchmark {
    /// The first benchmark of the domestic filers. It holds yearly figures of large companies.
    D1,
    /// The second benchmark of the domestic filers. It adds more companies and quarterly figures to
    /// those of D1.
    D2,
}

impl Benchmark {
    /// Every benchmark, in the order of a run.
    pub const ALL: [Self; 2] = [Self::D1, Self::D2];

    /// Returns the folder of the benchmark in the store.
    #[must_use]
    pub const fn folder(self) -> &'static str {
        match self {
            Self::D1 => "benchmark-1",
            Self::D2 => "benchmark-2",
        }
    }

    /// Returns true if a run fails when the release does not pass this benchmark.
    ///
    /// A benchmark that no release has passed yet only measures. Otherwise each run fails for the
    /// gaps that are already known.
    #[must_use]
    pub const fn is_required(self) -> bool {
        match self {
            Self::D1 => true,
            Self::D2 => false,
        }
    }
}

impl Display for Benchmark {
    /// Writes the name of the benchmark, such as `D1`.
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::D1 => "D1",
            Self::D2 => "D2",
        })
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn should_give_each_benchmark_its_own_folder_when_listing_all() {
        let benchmarks = Benchmark::ALL;

        let expected_result = ["benchmark-1", "benchmark-2"];

        let result = benchmarks.map(Benchmark::folder);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_write_the_name_when_displaying_a_benchmark() {
        let benchmark = Benchmark::D2;

        let expected_result = "D2";

        let result = benchmark.to_string();

        assert_eq!(result, expected_result);
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_benchmark() {
        implements_auto_traits::<Benchmark>();
    }
}
