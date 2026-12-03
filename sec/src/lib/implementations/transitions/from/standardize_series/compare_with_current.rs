//! # Transition: `StandardizeSeries` → `CompareWithCurrent`
//!
//! Implements the [`TryFrom`] conversion that produces a [`CompareWithCurrent`] from a [`StandardizeSeries`].
//!
//! It moves the [`StandardizedSeries`](crate::shared::standardized_series::StandardizedSeries) of the source state into the input of the next state,
//! and keeps the [`SeriesTaskContext`](crate::shared::series_task::SeriesTaskContext). The
//! conversion fails if the source state has no output.
//!
//! # Errors
//!
//! Returns [`TransitionError::MissingOutput`] when the source state has no computed output.

use crate::error::state_machine::transition;
use crate::error::state_machine::transition::Transition as TransitionError;
use crate::implementations::states::series::compare_with_current::CompareWithCurrent;
use crate::implementations::states::series::compare_with_current::constants::STATE_NAME as TARGET;
use crate::implementations::states::series::standardize_series::StandardizeSeries;
use crate::implementations::states::series::standardize_series::constants::STATE_NAME as SOURCE;

impl<D> TryFrom<StandardizeSeries<D>> for CompareWithCurrent<D> {
    type Error = TransitionError;

    fn try_from(state: StandardizeSeries<D>) -> Result<Self, TransitionError> {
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
    use crate::shared::series_inputs::SeriesInputs;
    use crate::shared::series_task::fixtures::{context, empty_task};

    #[test]
    fn should_return_missing_output_when_the_source_state_has_no_output() {
        let state = StandardizeSeries::new(
            SeriesInputs {
                task: empty_task(),
                entities: Vec::new(),
                inputs: Vec::new(),
            },
            context(),
        );

        let expected_result = Some(TransitionError::MissingOutput(MissingOutput::new(
            SOURCE, TARGET,
        )));

        let result = CompareWithCurrent::try_from(state).err();

        assert_eq!(result, expected_result);
    }
}
