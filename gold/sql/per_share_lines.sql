-- Table: per_share_lines. Inputs: gold.statement_lines, gold.split_events. Tickets: STA-711, STA-973.
-- One row per split-adjusted value per share: per CIK, block, period end, and concept.
-- The value is the filed value over the product of the ratios of the splits that the company
-- filed after the filing of the value, rounded to six decimals (`gold/DESIGN.md`, "Rules for
-- Every File").
WITH
  -- Each ratio as a fraction of whole numbers, so the product stays exact: 4 is 4/1, 0.1 is 1/10,
  -- and 1.5 is 3/2. The denominator is the smallest whole number from 1 to 100 that makes the
  -- ratio whole. A ratio that no such number makes whole keeps six decimals. A reverse split above 1 for
  -- 100 is 1 for a whole number, as `split_events` rounds it. That number is its denominator.
  split_fractions AS (
    SELECT
      cik,
      filed,
      CAST(ROUND(ratio * denominator) AS INT64) AS numerator,
      denominator
    FROM (
      SELECT
        cik,
        filed,
        ratio,
        IF(
          ratio < 1 / 100,
          CAST(ROUND(1 / ratio) AS INT64),
          COALESCE(
            (
              SELECT MIN(candidate)
              FROM UNNEST(GENERATE_ARRAY(1, 100)) AS candidate
              WHERE ABS(ratio * candidate - ROUND(ratio * candidate)) < 1e-6
            ),
            1000000
          )
        ) AS denominator
      FROM `${gold}.split_events`
    )
  ),
  per_share_values AS (
    SELECT cik, block, period_end, concept, value, filed
    FROM `${gold}.statement_lines`
    WHERE concept IN ('EarningsPerShareBasic', 'EarningsPerShareDiluted')
  ),
  -- The product of the numerators and of the denominators of the later splits. The logarithm sum
  -- rounds back to the exact product while the product stays below 2^53.
  later_splits AS (
    SELECT
      line.cik,
      line.block,
      line.period_end,
      line.concept,
      CAST(ROUND(EXP(SUM(LN(split.numerator)))) AS BIGNUMERIC) AS numerator,
      CAST(ROUND(EXP(SUM(LN(split.denominator)))) AS BIGNUMERIC) AS denominator
    FROM per_share_values AS line
    JOIN split_fractions AS split
      ON split.cik = line.cik
      AND split.filed > line.filed
    GROUP BY line.cik, line.block, line.period_end, line.concept
  )
SELECT
  line.cik,
  line.block,
  line.period_end,
  line.concept,
  IF(
    later_splits.numerator IS NULL,
    line.value,
    ROUND(line.value * later_splits.denominator / later_splits.numerator, 6)
  ) AS value
FROM per_share_values AS line
LEFT JOIN later_splits USING (cik, block, period_end, concept)
