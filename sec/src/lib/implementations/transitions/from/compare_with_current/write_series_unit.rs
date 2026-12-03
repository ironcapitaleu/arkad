//! # Transition: `CompareWithCurrent` → `WriteSeriesUnit`
//!
//! Implements the [`TryFrom`] conversion that produces a [`WriteSeriesUnit`] from a [`CompareWithCurrent`].
//!
//! It moves the [`SeriesRows`](crate::shared::series_rows::SeriesRows) of the source state into the input of the next state,
//! and keeps the [`SeriesTaskContext`](crate::shared::series_task::SeriesTaskContext). The
//! conversion fails if the source state has no output.
//!
//! # Errors
//!
//! Returns [`TransitionError::MissingOutput`] when the source state has no computed output.

use crate::error::state_machine::transition;
use crate::error::state_machine::transition::Transition as TransitionError;
use crate::implementations::states::series::compare_with_current::CompareWithCurrent;
use crate::implementations::states::series::compare_with_current::constants::STATE_NAME as SOURCE;
use crate::implementations::states::series::write_series_unit::WriteSeriesUnit;
use crate::implementations::states::series::write_series_unit::constants::STATE_NAME as TARGET;

impl<D> TryFrom<CompareWithCurrent<D>> for WriteSeriesUnit<D> {
    type Error = TransitionError;

    fn try_from(state: CompareWithCurrent<D>) -> Result<Self, TransitionError> {
        let (_input, output, context) = state.into_parts();
        let output = output.ok_or_else(|| transition::MissingOutput::new(SOURCE, TARGET))?;
        Ok(Self::new(output, context))
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::error::state_machine::transition::MissingOutput;
    use crate::shared::series_task::fixtures::{context, empty_task};
    use crate::shared::standardized_series::StandardizedSeries;

    #[test]
    fn should_return_missing_output_when_the_source_state_has_no_output() {
        let state = CompareWithCurrent::new(
            StandardizedSeries {
                task: empty_task(),
                entities: Vec::new(),
                inputs: Vec::new(),
            },
            context(),
        );

        let expected_result = Some(TransitionError::MissingOutput(MissingOutput::new(
            SOURCE, TARGET,
        )));

        let result = WriteSeriesUnit::try_from(state).err();

        assert_eq!(result, expected_result);
    }
}
