//! # Transition: `ReadSeriesInputs` → `StandardizeSeries`
//!
//! Implements the [`TryFrom`] conversion that produces a [`StandardizeSeries`] from a [`ReadSeriesInputs`].
//!
//! It moves the [`SeriesInputs`](crate::shared::series_inputs::SeriesInputs) of the source state into the input of the next state,
//! and keeps the [`SeriesTaskContext`](crate::shared::series_task::SeriesTaskContext). The
//! conversion fails if the source state has no output.
//!
//! # Errors
//!
//! Returns [`TransitionError::MissingOutput`] when the source state has no computed output.

use crate::error::state_machine::transition;
use crate::error::state_machine::transition::Transition as TransitionError;
use crate::implementations::states::series::read_series_inputs::ReadSeriesInputs;
use crate::implementations::states::series::read_series_inputs::constants::STATE_NAME as SOURCE;
use crate::implementations::states::series::standardize_series::StandardizeSeries;
use crate::implementations::states::series::standardize_series::constants::STATE_NAME as TARGET;

impl<D> TryFrom<ReadSeriesInputs<D>> for StandardizeSeries<D> {
    type Error = TransitionError;

    fn try_from(state: ReadSeriesInputs<D>) -> Result<Self, TransitionError> {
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

    #[test]
    fn should_return_missing_output_when_the_source_state_has_no_output() {
        let state = ReadSeriesInputs::new(empty_task(), context());

        let expected_result = Some(TransitionError::MissingOutput(MissingOutput::new(
            SOURCE, TARGET,
        )));

        let result = StandardizeSeries::try_from(state).err();

        assert_eq!(result, expected_result);
    }
}
