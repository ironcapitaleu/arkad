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
  -- The contract `gold/contract/company.schema.json` allows these values only. A filer can file
  -- another value, such as `CY`.
  IF(fiscal_period IN ('FY', 'Q1', 'Q2', 'Q3', 'Q4'), fiscal_period, NULL) AS fiscal_period
FROM `${gold}.mirror_filings`
WHERE cik IS NOT NULL
QUALIFY ROW_NUMBER() OVER (
  PARTITION BY accession_number
  ORDER BY IF(source = 'instance', 0, 1), accepted DESC, filing_id
) = 1
