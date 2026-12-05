-- Table: example. Inputs: gold.statement_lines. Ticket: STA-707.
-- One row per company and block: the count of lines with a value and the sum of the values.
-- The example case of the runner. It is no file of `gold/sql/`.
SELECT
  cik,
  block,
  COUNT(*) AS line_count,
  SUM(value) AS value_sum
FROM `${gold}.statement_lines`
WHERE value IS NOT NULL
GROUP BY cik, block
