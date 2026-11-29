//! # Series Plan
//!
//! Provides the decisions of the plan of a series run: [`series_mode()`], [`delta_entities()`],
//! [`run_tasks()`], [`unit_keys()`], and [`plan_id()`].
//!
//! Each decision is a function of values that the plan step reads. The functions read no store and
//! no environment variable, so the plan step only reads, decides, and writes.
//!
//! ## Modules
//!
//! - [`constants`]: The task counts of a run and the format of a plan ID.

use std::collections::{BTreeSet, HashSet};

use jiff::Timestamp;
use xbrl::core::filing::EntityId;

use crate::datasets::implementations::UnitKind;
use crate::datasets::{CurrentUnits, UnitManifestRow};

pub mod constants;

pub use constants::{ENTITIES_PER_TASK, MAX_RUN_TASKS, PLAN_ID_FORMAT};

/// The mode of a series run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SeriesMode {
    /// The run computes every entity with a current `candidates` unit.
    Base,
    /// The run computes the entities of the `candidates` units that changed since the last run.
    Delta,
}

/// The entities of one `candidates` unit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitEntities {
    /// The paths of the files of the unit. A plan names a unit by these paths in its `inputs`.
    pub files: Vec<String>,
    /// The entities of the rows of the unit, from its `entity_scheme` and `entity_id` columns.
    pub entities: BTreeSet<EntityId>,
}

/// Returns the mode of a series run.
///
/// The mode is [`SeriesMode::Base`] if one of these holds, and [`SeriesMode::Delta`] otherwise:
///
/// - `series_units` holds no `series_base` unit.
/// - The newest `series_base` unit of `series_units` has another `transform_version`.
/// - `delta` holds more than half of the entities of `now`.
/// - `operator_asks_for_base` is true.
///
/// `series_units` holds the units that [`series_units()`](crate::datasets::series_units) returns,
/// so only runs that count enter. `delta` is the result of [`delta_entities()`], and `now` holds
/// the current `candidates` units.
///
/// # Examples
///
/// ```rust
/// use sec::datasets::series_plan::{SeriesMode, series_mode};
/// use sec::shared::transform_version::TRANSFORM_VERSION;
///
/// let series_units = Vec::new();
///
/// let expected_result = SeriesMode::Base;
///
/// let result = series_mode(&series_units, TRANSFORM_VERSION, &Default::default(), &[], false);
///
/// assert_eq!(result, expected_result);
/// ```
#[must_use]
pub fn series_mode(
    series_units: &[UnitManifestRow],
    transform_version: u32,
    delta: &BTreeSet<EntityId>,
    now: &[UnitEntities],
    operator_asks_for_base: bool,
) -> SeriesMode {
    let base_version = series_units
        .iter()
        .filter(|unit| unit.unit_kind == UnitKind::SeriesBase)
        .max_by_key(|unit| unit.computed_at)
        .map(|unit| unit.transform_version);
    let current: BTreeSet<&EntityId> = now.iter().flat_map(|unit| &unit.entities).collect();
    let delta_covers_most = delta.len() * 2 > current.len();
    if operator_asks_for_base || base_version != Some(transform_version) || delta_covers_most {
        SeriesMode::Base
    } else {
        SeriesMode::Delta
    }
}

/// Returns the entities that a delta run computes.
///
/// `now` holds the current `candidates` units. `then` holds the `candidates` units in the `inputs`
/// of the plan of the latest run that counts. Two units are the same unit if they hold the same
/// file paths in the same order. The set holds the entities of each unit in `now` and not in `then`, and of each unit in
/// `then` and not in `now`. The second part holds the entities of a unit that a replay replaced,
/// so an entity that the replay drops gets `removed` rows.
///
/// # Examples
///
/// ```rust
/// use std::collections::BTreeSet;
///
/// use sec::datasets::series_plan::{UnitEntities, delta_entities};
/// use xbrl::core::filing::EntityId;
///
/// let entity = EntityId::new("http://www.sec.gov/CIK", "0000320193")
///     .expect("Given a hardcoded valid CIK, the creation should always succeed");
/// let new_unit = UnitEntities {
///     files: vec!["candidates/2026q3/part-0.parquet".to_owned()],
///     entities: BTreeSet::from([entity.clone()]),
/// };
/// let now = vec![new_unit];
///
/// let expected_result = BTreeSet::from([entity]);
///
/// let result = delta_entities(&now, &[]);
///
/// assert_eq!(result, expected_result);
/// ```
#[must_use]
pub fn delta_entities(now: &[UnitEntities], then: &[UnitEntities]) -> BTreeSet<EntityId> {
    only_in(now, then)
        .chain(only_in(then, now))
        .flat_map(|unit| unit.entities.iter().cloned())
        .collect()
}

/// Returns the units of `units` whose files no unit of `other` has.
fn only_in<'a>(
    units: &'a [UnitEntities],
    other: &'a [UnitEntities],
) -> impl Iterator<Item = &'a UnitEntities> {
    let known: HashSet<&[String]> = other.iter().map(|unit| unit.files.as_slice()).collect();
    units
        .iter()
        .filter(move |unit| !known.contains(unit.files.as_slice()))
}

/// Returns the task count of a series run with `entities` entities to compute.
///
/// A base run has [`MAX_RUN_TASKS`] tasks. A delta run has one task per [`ENTITIES_PER_TASK`]
/// entities, rounded up, at least 1 and at most [`MAX_RUN_TASKS`]. A delta with no entity still
/// has one task. That task writes an empty `series_delta` unit, so the run counts.
///
/// # Examples
///
/// ```rust
/// use sec::datasets::series_plan::{SeriesMode, run_tasks};
///
/// let entities = 250;
///
/// let expected_result = 3;
///
/// let result = run_tasks(SeriesMode::Delta, entities);
///
/// assert_eq!(result, expected_result);
/// ```
#[must_use]
pub fn run_tasks(mode: SeriesMode, entities: usize) -> u16 {
    match mode {
        SeriesMode::Base => MAX_RUN_TASKS,
        SeriesMode::Delta => u16::try_from(entities.div_ceil(ENTITIES_PER_TASK))
            .map_or(MAX_RUN_TASKS, |tasks| tasks.clamp(1, MAX_RUN_TASKS)),
    }
}

/// Returns the unit key of each task of a series run, by task index.
///
/// `units` holds the current units of the series dataset, as
/// [`current_units()`](crate::datasets::current_units) returns them, so the units of runs that do
/// not count enter too. The keys are:
///
/// - `base-t<n>` for a base run if `units` holds no `series_base` unit.
/// - `base-<plan ID>-t<n>` for any other base run. So a base after a failed base gets new keys.
/// - `<plan ID>-t<n>` for a delta run.
///
/// The plan ID is [`plan_id()`] of `computed_at`.
///
/// # Examples
///
/// ```rust
/// use jiff::Timestamp;
/// use sec::datasets::CurrentUnits;
/// use sec::datasets::series_plan::{SeriesMode, unit_keys};
///
/// let units = CurrentUnits::new();
///
/// let expected_result = vec!["base-t0".to_owned(), "base-t1".to_owned()];
///
/// let result = unit_keys(SeriesMode::Base, &units, Timestamp::UNIX_EPOCH, 2);
///
/// assert_eq!(result, expected_result);
/// ```
#[must_use]
pub fn unit_keys(
    mode: SeriesMode,
    units: &CurrentUnits,
    computed_at: Timestamp,
    run_tasks: u16,
) -> Vec<String> {
    let holds_base = units
        .keys()
        .any(|(unit_kind, _)| *unit_kind == UnitKind::SeriesBase);
    let prefix = match mode {
        SeriesMode::Base if !holds_base => "base-".to_owned(),
        SeriesMode::Base => format!("base-{}-", plan_id(computed_at)),
        SeriesMode::Delta => format!("{}-", plan_id(computed_at)),
    };
    (0..run_tasks)
        .map(|task| format!("{prefix}t{task}"))
        .collect()
}

/// Returns the plan ID of a plan made at `plan_time`, in the [`PLAN_ID_FORMAT`] in UTC.
///
/// The plan ID holds the seconds and the milliseconds, so two runs in one minute get two plan IDs.
/// It drops the part below one millisecond.
///
/// # Examples
///
/// ```rust
/// use jiff::Timestamp;
/// use sec::datasets::series_plan::plan_id;
///
/// let plan_time: Timestamp = "2026-11-29T11:02:08.713456Z"
///     .parse()
///     .expect("Given a valid RFC 3339 text, the time should always parse");
///
/// let expected_result = "2026-11-29T110208.713Z";
///
/// let result = plan_id(plan_time);
///
/// assert_eq!(result, expected_result);
/// ```
#[must_use]
pub fn plan_id(plan_time: Timestamp) -> String {
    plan_time.strftime(PLAN_ID_FORMAT).to_string()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use pretty_assertions::assert_eq;
    use xbrl::core::filing::EntityId;

    use super::{
        SeriesMode, UnitEntities, delta_entities, plan_id, run_tasks, series_mode, unit_keys,
    };
    use crate::datasets::CurrentUnits;
    use crate::datasets::fixtures::PARSE;
    use crate::datasets::implementations::UnitKind;
    use crate::datasets::unit_reader::fixtures::{series_unit, time};

    const COMPUTED_AT: &str = "2026-11-29T11:02:08.713Z";

    fn cik(id: &str) -> EntityId {
        EntityId::new("http://www.sec.gov/CIK", id).expect(PARSE)
    }

    fn unit(file: &str, ids: &[&str]) -> UnitEntities {
        UnitEntities {
            files: vec![file.to_owned()],
            entities: ids.iter().map(|id| cik(id)).collect(),
        }
    }

    /// Returns four current units of one entity each: `0000000001` to `0000000004`.
    fn four_units() -> Vec<UnitEntities> {
        vec![
            unit("a", &["0000000001"]),
            unit("b", &["0000000002"]),
            unit("c", &["0000000003"]),
            unit("d", &["0000000004"]),
        ]
    }

    fn current(units: Vec<(UnitKind, &str)>) -> CurrentUnits {
        units
            .into_iter()
            .map(|(unit_kind, key)| {
                let row = series_unit(unit_kind, key, 1, COMPUTED_AT, 1);
                ((unit_kind, key.to_owned()), row)
            })
            .collect()
    }

    #[test]
    fn should_pick_base_when_no_run_that_counts_wrote_a_series_base() {
        let series_units = vec![series_unit(
            UnitKind::SeriesDelta,
            "d-t0",
            2,
            COMPUTED_AT,
            1,
        )];
        let now = four_units();
        let delta = BTreeSet::new();
        let transform_version = 1;

        let expected_result = SeriesMode::Base;

        let result = series_mode(&series_units, transform_version, &delta, &now, false);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_pick_base_when_the_newest_base_has_another_transform_version() {
        let mut newest = series_unit(UnitKind::SeriesBase, "base-t0", 2, COMPUTED_AT, 1);
        newest.transform_version = 2;
        let older = series_unit(
            UnitKind::SeriesBase,
            "base-t0",
            1,
            "2026-11-01T00:00:00Z",
            1,
        );
        let series_units = vec![older, newest];
        let now = four_units();
        let delta = BTreeSet::new();
        let transform_version = 1;

        let expected_result = SeriesMode::Base;

        let result = series_mode(&series_units, transform_version, &delta, &now, false);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_pick_base_when_the_delta_covers_more_than_half_of_the_entities() {
        let series_units = vec![series_unit(
            UnitKind::SeriesBase,
            "base-t0",
            1,
            COMPUTED_AT,
            1,
        )];
        let now = four_units();
        let delta = BTreeSet::from([cik("0000000001"), cik("0000000002"), cik("0000000003")]);
        let transform_version = 1;

        let expected_result = SeriesMode::Base;

        let result = series_mode(&series_units, transform_version, &delta, &now, false);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_pick_base_when_the_operator_asks_for_a_base() {
        let series_units = vec![series_unit(
            UnitKind::SeriesBase,
            "base-t0",
            1,
            COMPUTED_AT,
            1,
        )];
        let now = four_units();
        let delta = BTreeSet::new();
        let transform_version = 1;

        let expected_result = SeriesMode::Base;

        let result = series_mode(&series_units, transform_version, &delta, &now, true);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_pick_delta_when_the_delta_covers_half_of_the_entities() {
        let series_units = vec![series_unit(
            UnitKind::SeriesBase,
            "base-t0",
            1,
            COMPUTED_AT,
            1,
        )];
        let now = four_units();
        let delta = BTreeSet::from([cik("0000000001"), cik("0000000002")]);
        let transform_version = 1;

        let expected_result = SeriesMode::Delta;

        let result = series_mode(&series_units, transform_version, &delta, &now, false);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_pick_delta_when_only_an_older_base_has_another_transform_version() {
        let newest = series_unit(UnitKind::SeriesBase, "base-t0", 2, COMPUTED_AT, 1);
        let mut older = series_unit(
            UnitKind::SeriesBase,
            "base-t0",
            1,
            "2026-11-01T00:00:00Z",
            1,
        );
        older.transform_version = 2;
        let series_units = vec![older, newest];
        let now = four_units();
        let delta = BTreeSet::new();
        let transform_version = 1;

        let expected_result = SeriesMode::Delta;

        let result = series_mode(&series_units, transform_version, &delta, &now, false);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_count_each_entity_once_when_it_is_in_many_units() {
        let series_units = vec![series_unit(
            UnitKind::SeriesBase,
            "base-t0",
            1,
            COMPUTED_AT,
            1,
        )];
        let later_filings = vec![
            unit("e", &["0000000001"]),
            unit("f", &["0000000002"]),
            unit("g", &["0000000003"]),
            unit("h", &["0000000004"]),
        ];
        let now = [four_units(), later_filings].concat();
        let delta = BTreeSet::from([cik("0000000001"), cik("0000000002"), cik("0000000003")]);
        let transform_version = 1;

        let expected_result = SeriesMode::Base;

        let result = series_mode(&series_units, transform_version, &delta, &now, false);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_entities_of_a_new_unit_when_then_lacks_it() {
        let then = vec![unit("a", &["0000000001"])];
        let now = vec![unit("a", &["0000000001"]), unit("b", &["0000000002"])];

        let expected_result = BTreeSet::from([cik("0000000002")]);

        let result = delta_entities(&now, &then);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_entities_of_both_units_when_a_replay_replaced_a_unit() {
        let then = vec![unit("a-old", &["0000000001", "0000000002"])];
        let now = vec![unit("a-new", &["0000000001"])];

        let expected_result = BTreeSet::from([cik("0000000001"), cik("0000000002")]);

        let result = delta_entities(&now, &then);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_no_entity_when_now_and_then_hold_the_same_units() {
        let then = four_units();
        let now = four_units();

        let expected_result = BTreeSet::new();

        let result = delta_entities(&now, &then);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_64_tasks_for_a_base_run() {
        let entities = 10;

        let expected_result = 64;

        let result = run_tasks(SeriesMode::Base, entities);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_round_the_tasks_up_when_a_delta_has_201_entities() {
        let entities = 201;

        let expected_result = 3;

        let result = run_tasks(SeriesMode::Delta, entities);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_64_tasks_when_a_delta_has_more_than_6400_entities() {
        let entities = 6_401;

        let expected_result = 64;

        let result = run_tasks(SeriesMode::Delta, entities);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_one_task_when_a_delta_has_no_entity() {
        let entities = 0;

        let expected_result = 1;

        let result = run_tasks(SeriesMode::Delta, entities);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_base_keys_without_a_plan_id_when_no_series_base_unit_exists() {
        let units = current(vec![(UnitKind::SeriesDelta, "2026-11-28T000000.000Z-t0")]);
        let run_tasks = 2;

        let expected_result = vec!["base-t0".to_owned(), "base-t1".to_owned()];

        let result = unit_keys(SeriesMode::Base, &units, time(COMPUTED_AT), run_tasks);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_new_keys_when_a_base_follows_a_failed_base() {
        let failed_base = series_unit(UnitKind::SeriesBase, "base-t0", 1, COMPUTED_AT, 2);
        let units =
            CurrentUnits::from([((UnitKind::SeriesBase, "base-t0".to_owned()), failed_base)]);
        let run_tasks = 2;

        let expected_result = vec![
            "base-2026-11-29T110208.713Z-t0".to_owned(),
            "base-2026-11-29T110208.713Z-t1".to_owned(),
        ];

        let result = unit_keys(SeriesMode::Base, &units, time(COMPUTED_AT), run_tasks);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_keys_with_the_plan_id_for_a_delta_run() {
        let units = current(vec![(UnitKind::SeriesBase, "base-t0")]);
        let run_tasks = 1;

        let expected_result = vec!["2026-11-29T110208.713Z-t0".to_owned()];

        let result = unit_keys(SeriesMode::Delta, &units, time(COMPUTED_AT), run_tasks);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_print_whole_milliseconds_when_the_time_is_on_a_second() {
        let plan_time = time("2026-01-02T03:04:05Z");

        let expected_result = "2026-01-02T030405.000Z";

        let result = plan_id(plan_time);

        assert_eq!(result, expected_result);
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}

    #[test]
    const fn should_implement_auto_traits_for_series_mode() {
        implements_auto_traits::<SeriesMode>();
    }

    #[test]
    const fn should_implement_auto_traits_for_unit_entities() {
        implements_auto_traits::<UnitEntities>();
    }
}
