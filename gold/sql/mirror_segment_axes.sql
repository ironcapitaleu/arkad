-- Table: mirror_segment_axes. Inputs: silver.segment_axes. Ticket: STA-771.
-- One row per segment axis, and one row per member of a segment axis with a role. The row of the
-- latest release wins, so an axis that only an older release lists keeps its kind.
SELECT axis, axis_kind, member, member_role
FROM `${silver}.segment_axes`
QUALIFY ROW_NUMBER() OVER (
  PARTITION BY axis, member
  ORDER BY release_id DESC, loaded_at DESC
) = 1
