-- Table: tickers. Inputs: gold.mirror_company_tickers. Ticket: STA-718.
-- One row per company in the SEC file `company_tickers.json`.
-- Rule for STA-718: raise an error if `mirror_company_tickers` holds a number of rows other than 1.
-- The file is one JSON object. Each key is the position of an entry, from "0". Each entry holds
-- `cik_str`, `ticker`, and `title`. The main ticker of a company is its ticker with the lowest
-- position, and `name` is the title of that entry.
WITH
  file AS (
    SELECT
      IF(
        COUNT(*) = 1,
        PARSE_JSON(ANY_VALUE(body)),
        ERROR(FORMAT(
          "[UnexpectedRowCount] Table mirror_company_tickers holds %d rows, Reason: 'the table must hold the SEC file as one row'",
          COUNT(*)))
      ) AS body
    FROM `${gold}.mirror_company_tickers`
  ),
  entries AS (
    SELECT
      CAST(position AS INT64) AS position,
      LPAD(CAST(LAX_INT64(file.body[position].cik_str) AS STRING), 10, '0') AS cik,
      LAX_STRING(file.body[position].ticker) AS ticker,
      LAX_STRING(file.body[position].title) AS title
    FROM file, UNNEST(JSON_KEYS(file.body, 1)) AS position
  ),
  -- A ticker that the file lists twice for one CIK keeps its first position.
  ticker_positions AS (
    SELECT cik, ticker, MIN(position) AS position
    FROM entries
    WHERE cik IS NOT NULL AND ticker IS NOT NULL
    GROUP BY cik, ticker
  ),
  names AS (
    SELECT cik, ARRAY_AGG(title IGNORE NULLS ORDER BY position LIMIT 1)[SAFE_OFFSET(0)] AS name
    FROM entries
    WHERE cik IS NOT NULL
    GROUP BY cik
  )
SELECT
  names.cik,
  IFNULL(
    ARRAY_AGG(ticker_positions.ticker IGNORE NULLS ORDER BY ticker_positions.position),
    []) AS tickers,
  ANY_VALUE(names.name) AS name
FROM names
LEFT JOIN ticker_positions USING (cik)
GROUP BY names.cik
