-- Table: filings. Inputs: gold.mirror_filings. Ticket: STA-718.
-- One row per filing of a company: per accession number.
-- `mirror_filings` holds one row per accession number. The rule of `gold/DESIGN.md`, "Current
-- Rows", runs here again, so a second row of one filing cannot reach the company file: the row of
-- the instance document wins over a Notes row.
SELECT
  cik,
  accession_number,
  form,
  filed,
  period_of_report,
  fiscal_year,
  fiscal_period
FROM `${gold}.mirror_filings`
WHERE cik IS NOT NULL
QUALIFY ROW_NUMBER() OVER (
  PARTITION BY accession_number
  ORDER BY IF(source = 'instance', 0, 1), accepted DESC, filing_id
) = 1
