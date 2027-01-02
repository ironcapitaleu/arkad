-- Table: files. Inputs: gold.build_runs, gold.companies, gold.filings, gold.statement_periods, gold.statement_lines, gold.per_share_lines, gold.metrics, gold.screener, gold.shares, gold.segments, gold.share_counts, gold.split_events, gold.line_facts, gold.customers, gold.mirror_not_reported. Tickets: STA-719, STA-848, STA-877, STA-898, STA-1008, STA-1093, STA-1137, STA-1142, STA-1143, STA-1144, STA-1145, STA-1147.
-- One row per served file: companies.json, screener.json, and companies/<cik>.json for each company of gold.companies.
--
-- The body is the JSON text of the file, by the schemas of gold/contract/. The SQL writes the text
-- itself: TO_JSON_STRING quotes a BIGNUMERIC and a large INT64, and the contract needs numbers.
-- - An amount (BIGNUMERIC) and a share count (INT64 or BIGNUMERIC) print with CAST AS STRING: digits, no exponent,
--   no trailing zeros.
-- - A ratio (FLOAT64) prints with CAST AS STRING, the shortest text that reads back as the same
--   value. NaN and infinity print as null.
-- - A string, a date, and a small INT64 print with TO_JSON_STRING, which prints null for NULL.
-- - A missing value prints as null.
-- A table that a file shows as columns gets one array entry per period, fiscal year, or company.
-- So all arrays of one table have the same length. If an input table holds two rows for one entry,
-- the step fails. The second row would shift every later entry of its array to the wrong period.
-- The table tickers reaches the files through companies, so this file does not read it.
WITH
-- `companies.json` has schema version 2. `screener.json` and the company files have schema
-- version 4.
contract AS (
  SELECT 2 AS schema_version, 4 AS screener_schema_version, 4 AS company_schema_version
),

-- `as_of` of the latest run, by started_at. If no run exists, or the latest run has no as_of, the
-- step fails.
run AS (
  SELECT as_of, TO_JSON_STRING(as_of) AS as_of_json
  FROM (
    SELECT
      IFNULL(
        (
          SELECT as_of
          FROM `${gold}.build_runs`
          ORDER BY started_at DESC, build_id DESC
          LIMIT 1
        ),
        ERROR('gold.build_runs has no run, or its latest run has no as_of')
      ) AS as_of
  )
),

header AS (
  SELECT
    run.as_of,
    contract.schema_version,
    CONCAT('"schema_version":', CAST(contract.schema_version AS STRING), ',"as_of":', run.as_of_json) AS fields_json,
    contract.screener_schema_version,
    CONCAT('"schema_version":', CAST(contract.screener_schema_version AS STRING), ',"as_of":', run.as_of_json)
      AS screener_fields_json,
    contract.company_schema_version,
    CONCAT('"schema_version":', CAST(contract.company_schema_version AS STRING), ',"as_of":', run.as_of_json)
      AS company_fields_json
  FROM contract
  CROSS JOIN run
),

-- Financials -----------------------------------------------------------------------------------

periods AS (
  SELECT DISTINCT cik, block, period_end
  FROM `${gold}.statement_periods`
),

-- The per-share lines come from per_share_lines, which holds them adjusted for splits.
line_values AS (
  SELECT
    cik,
    block,
    period_end,
    concept,
    IF(
      COUNT(*) > 1,
      ERROR(CONCAT('gold.statement_lines or gold.per_share_lines holds two values of ', concept, ' at ', CAST(period_end AS STRING), ' for ', cik)),
      ANY_VALUE(value_json)
    ) AS value_json,
    LOGICAL_OR(derived) AS derived
  FROM (
    SELECT cik, block, period_end, concept, CAST(value AS STRING) AS value_json, IFNULL(derived, FALSE) AS derived
    FROM `${gold}.statement_lines`
    WHERE value IS NOT NULL
      AND concept NOT IN ('EarningsPerShareBasic', 'EarningsPerShareDiluted')
    UNION ALL
    SELECT cik, block, period_end, concept, CAST(value AS STRING) AS value_json, FALSE AS derived
    FROM `${gold}.per_share_lines`
    WHERE value IS NOT NULL
  )
  GROUP BY cik, block, period_end, concept
),

-- A block shows a line if the line has a value at one of its period ends.
line_concepts AS (
  SELECT line_values.cik, line_values.block, line_values.concept, LOGICAL_OR(line_values.derived) AS has_derived
  FROM line_values
  JOIN periods USING (cik, block, period_end)
  GROUP BY line_values.cik, line_values.block, line_values.concept
),

line_arrays AS (
  SELECT
    line_concepts.cik,
    line_concepts.block,
    line_concepts.concept,
    line_concepts.has_derived,
    CONCAT('[', STRING_AGG(IFNULL(line_values.value_json, 'null'), ',' ORDER BY periods.period_end), ']') AS values_json,
    CONCAT('[', STRING_AGG(IF(IFNULL(line_values.derived, FALSE), 'true', 'false'), ',' ORDER BY periods.period_end), ']') AS derived_json
  FROM line_concepts
  JOIN periods
    ON periods.cik = line_concepts.cik
    AND periods.block = line_concepts.block
  LEFT JOIN line_values
    ON line_values.cik = line_concepts.cik
    AND line_values.block = line_concepts.block
    AND line_values.concept = line_concepts.concept
    AND line_values.period_end = periods.period_end
  GROUP BY line_concepts.cik, line_concepts.block, line_concepts.concept, line_concepts.has_derived
),

-- `derived` holds only the lines with at least one derived value.
block_lines AS (
  SELECT
    cik,
    block,
    CONCAT('{', STRING_AGG(CONCAT(TO_JSON_STRING(concept), ':', values_json), ',' ORDER BY concept), '}') AS lines_json,
    CONCAT('{', IFNULL(STRING_AGG(IF(has_derived, CONCAT(TO_JSON_STRING(concept), ':', derived_json), NULL), ',' ORDER BY concept), ''), '}') AS derived_json
  FROM line_arrays
  GROUP BY cik, block
),

metric_names AS (
  SELECT metric, position
  FROM UNNEST([
    'gross_margin',
    'operating_margin',
    'net_margin',
    'research_development_share',
    'free_cash_flow',
    'free_cash_flow_margin',
    'shareholder_returns',
    'cash_and_investments',
    'revenue_growth'
  ]) AS metric WITH OFFSET AS position
),

-- A row of metrics sets one of `amount` and `value`.
metric_values AS (
  SELECT
    cik,
    block,
    period_end,
    metric,
    IF(
      COUNT(*) > 1,
      ERROR(CONCAT('gold.metrics holds two values of ', metric, ' at ', CAST(period_end AS STRING), ' for ', cik)),
      ANY_VALUE(COALESCE(
        CAST(amount AS STRING),
        IF(value IS NULL OR IS_NAN(value) OR IS_INF(value), NULL, CAST(value AS STRING))
      ))
    ) AS value_json
  FROM `${gold}.metrics`
  GROUP BY cik, block, period_end, metric
),

metric_arrays AS (
  SELECT
    periods.cik,
    periods.block,
    metric_names.metric,
    metric_names.position,
    CONCAT('[', STRING_AGG(IFNULL(metric_values.value_json, 'null'), ',' ORDER BY periods.period_end), ']') AS values_json
  FROM periods
  CROSS JOIN metric_names
  LEFT JOIN metric_values
    ON metric_values.cik = periods.cik
    AND metric_values.block = periods.block
    AND metric_values.period_end = periods.period_end
    AND metric_values.metric = metric_names.metric
  GROUP BY periods.cik, periods.block, metric_names.metric, metric_names.position
),

block_metrics AS (
  SELECT cik, block, CONCAT('{', STRING_AGG(CONCAT(TO_JSON_STRING(metric), ':', values_json), ',' ORDER BY position), '}') AS metrics_json
  FROM metric_arrays
  GROUP BY cik, block
),

-- The metrics of a block without periods: each metric with an empty array.
empty_metrics AS (
  SELECT CONCAT('{', STRING_AGG(CONCAT(TO_JSON_STRING(metric), ':[]'), ',' ORDER BY position), '}') AS metrics_json
  FROM metric_names
),

block_period_ends AS (
  SELECT cik, block, CONCAT('[', STRING_AGG(TO_JSON_STRING(period_end), ',' ORDER BY period_end), ']') AS period_ends_json
  FROM periods
  GROUP BY cik, block
),

blocks AS (
  SELECT
    companies.cik,
    block,
    CONCAT(
      '{"period_ends":', IFNULL(block_period_ends.period_ends_json, '[]'),
      ',"lines":', IFNULL(block_lines.lines_json, '{}'),
      ',"derived":', IFNULL(block_lines.derived_json, '{}'),
      ',"metrics":', IFNULL(block_metrics.metrics_json, empty_metrics.metrics_json),
      '}'
    ) AS block_json
  FROM `${gold}.companies` AS companies
  CROSS JOIN UNNEST(['annual', 'quarterly']) AS block
  CROSS JOIN empty_metrics
  LEFT JOIN block_period_ends
    ON block_period_ends.cik = companies.cik
    AND block_period_ends.block = block
  LEFT JOIN block_lines
    ON block_lines.cik = companies.cik
    AND block_lines.block = block
  LEFT JOIN block_metrics
    ON block_metrics.cik = companies.cik
    AND block_metrics.block = block
),

financials AS (
  SELECT
    cik,
    CONCAT(
      '{"annual":', MAX(IF(block = 'annual', block_json, NULL)),
      ',"quarterly":', MAX(IF(block = 'quarterly', block_json, NULL)),
      '}'
    ) AS financials_json
  FROM blocks
  GROUP BY cik
),

-- Shares, segments, filings --------------------------------------------------------------------

share_columns AS (
  SELECT
    cik,
    CONCAT(
      '{"period_ends":[', STRING_AGG(TO_JSON_STRING(period_end), ',' ORDER BY period_end),
      '],"shares_outstanding":[', STRING_AGG(IFNULL(CAST(shares_outstanding AS STRING), 'null'), ',' ORDER BY period_end),
      '],"split_factor":[', STRING_AGG(
        IF(split_factor IS NULL OR IS_NAN(split_factor) OR IS_INF(split_factor), 'null', CAST(split_factor AS STRING)),
        ',' ORDER BY period_end
      ),
      ']'
    ) AS columns_json
  FROM `${gold}.shares`
  GROUP BY cik
  HAVING IF(
    COUNT(*) > COUNT(DISTINCT period_end),
    ERROR(CONCAT('gold.shares holds two rows of one period end for ', cik)),
    TRUE
  )
),

-- One entry per class of stock of a company, by member, with its count at each period end of
-- `shares`. A period end without a count of the class shows null.
share_class_arrays AS (
  SELECT
    members.cik,
    members.member,
    CONCAT(
      '{"member":', TO_JSON_STRING(members.member),
      ',"name":', TO_JSON_STRING(ANY_VALUE(members.name)),
      ',"shares_outstanding":[', STRING_AGG(
        IFNULL(
          CAST((SELECT class.shares FROM UNNEST(shares.classes) AS class WHERE class.member = members.member) AS STRING),
          'null'
        ),
        ',' ORDER BY shares.period_end
      ),
      ']}'
    ) AS entry_json
  FROM (
    SELECT DISTINCT shares.cik, class.member, class.name
    FROM `${gold}.shares` AS shares, UNNEST(shares.classes) AS class
  ) AS members
  JOIN `${gold}.shares` AS shares USING (cik)
  GROUP BY members.cik, members.member
  HAVING IF(
    COUNT(*) > COUNT(DISTINCT shares.period_end),
    ERROR(CONCAT('gold.shares holds two rows of one class and date for ', members.cik, ', ', members.member)),
    TRUE
  )
),

shares AS (
  SELECT
    share_columns.cik,
    CONCAT(
      share_columns.columns_json,
      ',"classes":[', IFNULL(STRING_AGG(share_class_arrays.entry_json, ',' ORDER BY share_class_arrays.member), ''),
      ']}'
    ) AS shares_json
  FROM share_columns
  LEFT JOIN share_class_arrays USING (cik)
  GROUP BY share_columns.cik, share_columns.columns_json
),

-- One entry per concept, place, and member of `share_counts`, with one value per period. The place
-- `company` comes first, then the classes, then the components. Only shares bought back have a first
-- day of the period. For any other count, `period_starts` is null.
share_count_entries AS (
  SELECT
    cik,
    concept,
    place,
    member,
    CONCAT(
      '{"concept":', TO_JSON_STRING(concept),
      ',"kind":', TO_JSON_STRING(ANY_VALUE(kind)),
      ',"measure":', TO_JSON_STRING(ANY_VALUE(measure)),
      ',"place":', TO_JSON_STRING(place),
      ',"member":', TO_JSON_STRING(member),
      ',"name":', TO_JSON_STRING(ANY_VALUE(name)),
      ',"period_starts":', IF(
        ANY_VALUE(measure) IN ('bought_into_treasury', 'bought_back', 'bought_and_retired'),
        CONCAT('[', STRING_AGG(TO_JSON_STRING(period_start), ',' ORDER BY period_end, period_start), ']'),
        'null'
      ),
      ',"period_ends":[', STRING_AGG(TO_JSON_STRING(period_end), ',' ORDER BY period_end, period_start),
      '],"values":[', STRING_AGG(CAST(value AS STRING), ',' ORDER BY period_end, period_start),
      '],"filed":[', STRING_AGG(TO_JSON_STRING(filed), ',' ORDER BY period_end, period_start),
      ']}'
    ) AS entry_json
  FROM `${gold}.share_counts`
  GROUP BY cik, concept, place, member
  HAVING IF(
    COUNT(*) > COUNT(DISTINCT CONCAT(TO_JSON_STRING(period_start), TO_JSON_STRING(period_end))),
    ERROR(CONCAT('gold.share_counts holds two rows of one period of ', concept, ' for ', cik)),
    TRUE
  )
),

share_count_lists AS (
  SELECT
    cik,
    STRING_AGG(
      entry_json,
      ',' ORDER BY concept, CASE place WHEN 'company' THEN 0 WHEN 'class' THEN 1 ELSE 2 END, member
    ) AS counts_json
  FROM share_count_entries
  GROUP BY cik
),

split_lists AS (
  SELECT
    cik,
    STRING_AGG(
      CONCAT('{"filed":', TO_JSON_STRING(filed), ',"ratio":', CAST(ratio AS STRING), '}'),
      ',' ORDER BY filed, filing_id, ratio
    ) AS splits_json
  FROM `${gold}.split_events`
  GROUP BY cik
),

segment_years AS (
  SELECT cik, fiscal_year_end
  FROM `${gold}.segments`
  GROUP BY cik, fiscal_year_end
),

segment_entries AS (
  SELECT cik, axis, parent_member, member, MAX(name) AS name, MAX(full_name) AS full_name, MAX(template) AS template
  FROM `${gold}.segments`
  GROUP BY cik, axis, parent_member, member
  HAVING IF(
    COUNT(*) > COUNT(DISTINCT fiscal_year_end),
    ERROR(CONCAT('gold.segments holds two rows of one fiscal year for ', cik, ', ', axis, ', ', IFNULL(parent_member, '-'), ', ', member)),
    TRUE
  )
),

segment_arrays AS (
  SELECT
    segment_entries.cik,
    segment_entries.axis,
    segment_entries.parent_member,
    segment_entries.member,
    CONCAT(
      '{"axis":', TO_JSON_STRING(segment_entries.axis),
      ',"member":', TO_JSON_STRING(segment_entries.member),
      ',"name":', TO_JSON_STRING(segment_entries.name),
      ',"full_name":', TO_JSON_STRING(segment_entries.full_name),
      ',"parent_member":', TO_JSON_STRING(segment_entries.parent_member),
      ',"template":', TO_JSON_STRING(segment_entries.template),
      ',"revenue":[', STRING_AGG(IFNULL(CAST(segments.revenue AS STRING), 'null'), ',' ORDER BY segment_years.fiscal_year_end),
      '],"operating_income":[', STRING_AGG(IFNULL(CAST(segments.operating_income AS STRING), 'null'), ',' ORDER BY segment_years.fiscal_year_end),
      ']}'
    ) AS entry_json
  FROM segment_entries
  JOIN segment_years
    ON segment_years.cik = segment_entries.cik
  LEFT JOIN `${gold}.segments` AS segments
    ON segments.cik = segment_entries.cik
    AND segments.axis = segment_entries.axis
    AND segments.parent_member IS NOT DISTINCT FROM segment_entries.parent_member
    AND segments.member = segment_entries.member
    AND segments.fiscal_year_end = segment_years.fiscal_year_end
  GROUP BY segment_entries.cik, segment_entries.axis, segment_entries.parent_member, segment_entries.member, segment_entries.name, segment_entries.full_name, segment_entries.template
),

segment_year_lists AS (
  SELECT cik, CONCAT('[', STRING_AGG(TO_JSON_STRING(fiscal_year_end), ',' ORDER BY fiscal_year_end), ']') AS fiscal_year_ends_json
  FROM segment_years
  GROUP BY cik
),

-- The entries come in the order of the axes `business`, `geographic`, `product`, and
-- `subsegment`, each by parent member, then by member.
segments AS (
  SELECT
    segment_arrays.cik,
    CONCAT(
      '{"fiscal_year_ends":', ANY_VALUE(segment_year_lists.fiscal_year_ends_json),
      ',"segments":[',
      STRING_AGG(
        segment_arrays.entry_json, ','
        ORDER BY
          CASE segment_arrays.axis WHEN 'business' THEN 0 WHEN 'geographic' THEN 1 WHEN 'product' THEN 2 ELSE 3 END,
          segment_arrays.parent_member,
          segment_arrays.member
      ),
      ']}'
    ) AS segments_json
  FROM segment_arrays
  JOIN segment_year_lists USING (cik)
  GROUP BY segment_arrays.cik
),

-- Provenance -----------------------------------------------------------------------------------

-- How each rule gives a value, in words for a user. A rule without a row leaves its values without
-- provenance. The test `provenance_rules` of the crate `gold` compares the rules with the crate `xbrl`.
rule_texts AS (
  SELECT rule, formula, reason
  FROM UNNEST([
    STRUCT(
      'us-gaap/alias/shares-outstanding@1' AS rule,
      'Common shares outstanding as filed times the later stock splits' AS formula,
      'The filing reports the total. The value counts the stock splits after the filing, so all dates compare.' AS reason
    ),
    STRUCT(
      'core/share-total/common-stock@1',
      'Shares outstanding of common stock in the statement of equity times the later stock splits',
      'The balance sheet of the filing reports no total, so the count of the statement of equity counts.'
    ),
    STRUCT(
      'core/share-total/class@3',
      'Shares outstanding of the class as filed times the later stock splits',
      'The filing reports the count of each class. The value counts the stock splits after the filing, so all dates compare.'
    ),
    STRUCT(
      'us-gaap/alias/operating-cash-flow@1',
      'Operating cash flow as filed',
      'The filing reports the total, so the value needs no calculation.'
    ),
    STRUCT(
      'us-gaap/part/operating-cash-flow@1',
      'Operating cash flow of the continuing operations',
      'The filing reports no total and no operating cash flow from discontinued operations, so the continuing operations are the whole flow.'
    ),
    STRUCT(
      'us-gaap/proven-sum/operating-cash-flow@1',
      'Operating cash flow of the continuing operations + operating cash flow of the discontinued operations',
      'The filing reports no total, or its total holds only the continuing operations. The sums of the filing or its change in cash prove that the two parts are separate.'
    ),
    STRUCT(
      'us-gaap/proven-part/operating-cash-flow@1',
      'Operating cash flow of the continuing operations, with the discontinued operations inside',
      'The filing reports no total. Its sums prove that the continuing operations already hold the discontinued operations.'
    ),
    STRUCT(
      'us-gaap/alias/capital-expenditures@1',
      'Payments for productive assets as filed',
      'The filing reports one total, so the value needs no calculation. The total can include purchased intangible assets.'
    ),
    STRUCT(
      'us-gaap/total/capital-expenditures@1',
      'Payments for property, plant, and equipment + software + equipment to lease to others + mineral rights + other productive assets',
      'The filing reports no total, so its lines add up. Purchased intangible assets and crypto assets do not count.'
    ),
    STRUCT(
      'us-gaap/parts-total/capital-expenditures@1',
      'Payments for machinery and equipment + furniture and fixtures + capital improvements + construction in process + other property, plant, and equipment + software + equipment to lease to others + mineral rights + other productive assets',
      'The filing reports no total for its property, plant, and equipment of the period, so the parts add up. Purchased intangible assets and crypto assets do not count.'
    ),
    STRUCT(
      'us-gaap/confirmed-alias/capital-expenditures@1',
      'Payments for productive assets as filed',
      'The filing reports one total, and the lines of its cash flow statement give the same value. The total can include purchased intangible assets.'
    ),
    STRUCT(
      'us-gaap/confirmed-total/capital-expenditures@1',
      'Payments for property, plant, and equipment + software + equipment to lease to others + mineral rights + other productive assets',
      'The filing reports no total, so its lines add up. The lines of its cash flow statement give the same value. Purchased intangible assets and crypto assets do not count.'
    ),
    STRUCT(
      'us-gaap/confirmed-parts-total/capital-expenditures@1',
      'Payments for machinery and equipment + furniture and fixtures + capital improvements + construction in process + other property, plant, and equipment + software + equipment to lease to others + mineral rights + other productive assets',
      'The filing reports no total for its property, plant, and equipment of the period, so the parts add up. The lines of its cash flow statement give the same value. Purchased intangible assets and crypto assets do not count.'
    ),
    STRUCT(
      'us-gaap/filed-sum/capital-expenditures@1',
      'The lines of the cash flow statement that count as capital expenditures, added up',
      'The lines of the cash flow statement give the value, because no standard element gives the same one. The lines of the statement add up to its filed total. If the company has one line for all its capital expenditures, real estate next to it does not count.'
    ),
    STRUCT(
      'us-gaap/none-reported/capital-expenditures@1',
      'None reported',
      'The cash flow statement of a period is complete and reports no capital expenditures, so they are 0. If the company has one line for all of them, real estate next to it does not count. For a quarter, that period can be the earlier months of the fiscal year, before the quarter starts.'
    ),
    STRUCT(
      'us-gaap/alias/revenue@1',
      'Revenue as filed',
      'The filing reports the total, so the value needs no calculation. If it reports total revenues and revenues net of interest expense, total revenues count.'
    ),
    STRUCT(
      'us-gaap/alias/cost-of-revenue@1',
      'Cost of revenue as filed',
      'The filing reports the total, so the value needs no calculation.'
    ),
    STRUCT(
      'us-gaap/alias/gross-profit@1',
      'Gross profit as filed',
      'The filing reports the total, so the value needs no calculation.'
    ),
    STRUCT(
      'us-gaap/alias/research-development@1',
      'Research and development expense as filed',
      'The filing reports the total, so the value needs no calculation.'
    ),
    STRUCT(
      'us-gaap/alias/operating-income@1',
      'Operating income as filed',
      'The filing reports the total, so the value needs no calculation.'
    ),
    STRUCT(
      'us-gaap/alias/pretax-income@1',
      'Income before income taxes as filed',
      'The filing reports the total, so the value needs no calculation.'
    ),
    STRUCT(
      'us-gaap/alias/net-income@1',
      'Net income with the share of the noncontrolling interest as filed',
      'The filing reports the total, so the value needs no calculation.'
    ),
    STRUCT(
      'us-gaap/part/revenue@2',
      'Revenue from contracts with customers, from goods, from services, or from one industry',
      'The filing reports no total, or the calculation of its income statement does not use the total. If it reports the revenue with and without sales taxes, the revenue without them counts. Net interest income does not count, because most companies report it outside revenue.'
    ),
    STRUCT(
      'us-gaap/proven-part/revenue@2',
      'Revenue from contracts with customers, from goods, from services, from regulated operations, or from one industry',
      'The calculation of the income statement shows that no other revenue adds to this value. It uses no filed total.'
    ),
    STRUCT(
      'us-gaap/total/revenue@1',
      'Net interest income + noninterest income',
      'The filing reports no total. The net revenue of a bank is the sum of these two lines.'
    ),
    STRUCT(
      'us-gaap/part/cost-of-revenue@1',
      'Cost of goods and services sold',
      'The filing reports no total and no other cost of revenue, so this line is the whole cost.'
    ),
    STRUCT(
      'us-gaap/part/research-development@1',
      'Research and development expense without acquired projects',
      'The filing reports no total and no acquired projects, so this line is the whole expense.'
    ),
    STRUCT(
      'us-gaap/part/pretax-income@2',
      'Income before income taxes and equity method investments, or domestic income before income taxes',
      'The filing reports no total and no line that adds to this one. If it reports both lines, the income before equity method investments counts.'
    ),
    STRUCT(
      'us-gaap/proven-part/pretax-income@2',
      'Income before income taxes, without equity method investments that the company reports after the tax',
      'The filing reports no total, or only a note shows one. The calculation of its income statement subtracts the income tax from this line. If the calculation lists other income before the tax, the label of the line shows that this income comes after the tax.'
    ),
    STRUCT(
      'us-gaap/reversed-sign/pretax-income@1',
      'Income before income taxes, with the opposite of the filed sign',
      'The operating income and the net income of the filing both have the other sign. The amount less the income tax gives the net income only with the sign of these two lines.'
    ),
    STRUCT(
      'us-gaap/reversed-sign/pretax-income@2',
      'Income before income taxes, from a line that stands for the total, with the opposite of the filed sign',
      'The filing reports no total. The operating income and the net income of the filing both have the other sign. The amount less the income tax gives the net income only with the sign of these two lines.'
    ),
    STRUCT(
      'us-gaap/proven-part/net-income@1',
      'Net income of all owners, filed with the element for the net income of the parent company',
      'The filing reports no total. The calculation of its income statement starts from this line and subtracts the shares of other owners.'
    ),
    STRUCT(
      'us-gaap/part/net-income@1',
      'Net income of the parent company',
      'The filing reports no total and no noncontrolling interest, so this line is the whole net income.'
    ),
    STRUCT(
      'core/roll-up/gross-profit@1',
      'Revenue - cost of revenue = gross profit',
      'No filing reports this line for the period, so the other two lines give it.'
    ),
    STRUCT(
      'core/roll-up/net-income-attribution@1',
      'Net income of the parent company + net income of the noncontrolling interest',
      'No filing reports the total for the period, and these two lines always add up to it.'
    ),
    STRUCT(
      'gold/roll-up/gross-profit@1',
      'Revenue - cost of revenue',
      'No filing gives one clear gross profit for the period, so the value comes from these two lines. The cost of revenue of some companies leaves out depreciation.'
    ),
    STRUCT(
      'us-gaap/alias/assets@1',
      'Total assets as filed',
      'The filing reports the total, so the value needs no calculation.'
    ),
    STRUCT(
      'us-gaap/alias/liabilities@1',
      'Total liabilities as filed',
      'The filing reports the total, so the value needs no calculation.'
    ),
    STRUCT(
      'us-gaap/alias/equity@1',
      'Equity with the share of the noncontrolling interest as filed',
      'The filing reports the total, so the value needs no calculation.'
    ),
    STRUCT(
      'us-gaap/alias/long-term-debt@1',
      'Long-term debt without its current part as filed',
      'The filing reports the total, so the value needs no calculation.'
    ),
    STRUCT(
      'us-gaap/alias/cash-and-equivalents@1',
      'Cash and cash equivalents as filed',
      'The filing reports the total, so the value needs no calculation.'
    ),
    STRUCT(
      'us-gaap/alias/short-term-investments@1',
      'Short-term investments as filed',
      'The filing reports the total, so the value needs no calculation.'
    ),
    STRUCT(
      'us-gaap/alias/dividends-paid@1',
      'Payments of dividends as filed',
      'The filing reports the total, so the value needs no calculation.'
    ),
    STRUCT(
      'us-gaap/alias/share-repurchases@1',
      'Payments to buy back equity as filed',
      'The filing reports the total, so the value needs no calculation.'
    ),
    STRUCT(
      'us-gaap/alias/share-based-compensation@1',
      'Stock-based compensation of the cash flow statement as filed',
      'The filing reports the total, so the value needs no calculation.'
    ),
    STRUCT(
      'us-gaap/alias/interest-expense@1',
      'Interest expense as filed',
      'The filing reports the total, so the value needs no calculation.'
    ),
    STRUCT(
      'us-gaap/part/interest-expense@2',
      'Nonoperating or operating interest expense',
      'The filing reports no total and no line that adds to this one, so this line is the whole expense. The interest on debt can be a part of it.'
    ),
    STRUCT(
      'us-gaap/narrow-part/interest-expense@2',
      'Interest expense on debt',
      'The filing reports no total, so the interest on debt counts. If the company has other interest, such as on leases, the value can be too low.'
    ),
    STRUCT(
      'us-gaap/alias/long-term-debt-including-current-maturities@1',
      'Long-term debt with its current part as filed',
      'The filing reports the total, so the value needs no calculation. If it reports the total with and without finance leases, the total without them counts. If it reports only the total with them, the value holds them.'
    ),
    STRUCT(
      'us-gaap/alias/debt-due-in-year-one@1',
      'Long-term debt due in the first year after the balance sheet date, as filed',
      'The filing reports this amount in its debt note, so the value needs no calculation. If it reports the amount by fiscal year and by 12-month span, the amount by fiscal year counts.'
    ),
    STRUCT(
      'us-gaap/alias/debt-due-in-year-two@1',
      'Long-term debt due in the second year after the balance sheet date, as filed',
      'The filing reports this amount in its debt note, so the value needs no calculation. If it reports the amount by fiscal year and by 12-month span, the amount by fiscal year counts.'
    ),
    STRUCT(
      'us-gaap/alias/debt-due-in-year-three@1',
      'Long-term debt due in the third year after the balance sheet date, as filed',
      'The filing reports this amount in its debt note, so the value needs no calculation. If it reports the amount by fiscal year and by 12-month span, the amount by fiscal year counts.'
    ),
    STRUCT(
      'us-gaap/alias/debt-due-in-year-four@1',
      'Long-term debt due in the fourth year after the balance sheet date, as filed',
      'The filing reports this amount in its debt note, so the value needs no calculation. If it reports the amount by fiscal year and by 12-month span, the amount by fiscal year counts.'
    ),
    STRUCT(
      'us-gaap/alias/debt-due-in-year-five@1',
      'Long-term debt due in the fifth year after the balance sheet date, as filed',
      'The filing reports this amount in its debt note, so the value needs no calculation. If it reports the amount by fiscal year and by 12-month span, the amount by fiscal year counts.'
    ),
    STRUCT(
      'us-gaap/alias/debt-due-after-year-five@1',
      'Long-term debt due later than five years after the balance sheet date, as filed',
      'The filing reports this amount in its debt note, so the value needs no calculation. If it reports the amount by fiscal year and by 12-month span, the amount by fiscal year counts.'
    ),
    STRUCT(
      'us-gaap/part/equity@1',
      'Equity of the shareholders of the parent company',
      'The filing reports no total and no noncontrolling interest, so this line is the whole equity.'
    ),
    STRUCT(
      'us-gaap/part/short-term-investments@1',
      'Current marketable securities',
      'The filing reports no total and no line that adds to this one. So it is the whole amount.'
    ),
    STRUCT(
      'us-gaap/narrow-part/cash-and-equivalents@2',
      'Cash and due from banks, or cash',
      'The filing reports no total and no line that adds to this one. If it reports both lines, cash and due from banks counts.'
    ),
    STRUCT(
      'us-gaap/balance-line/cash-and-equivalents@1',
      'The cash line of the balance sheet, from an element other than the one for cash and cash equivalents',
      'The sum with this line has no other cash line, and the filing reports no amount of restricted cash. If its element is not one for cash with restricted cash, the line equals the amount that the filing reports with such an element.'
    ),
    -- Silver holds values of each version of the rule. The version changes which filings the rule accepts, not
    -- the calculation.
    STRUCT(
      'us-gaap/balance-line/cash-and-equivalents@2',
      'The cash line of the balance sheet, from an element other than the one for cash and cash equivalents',
      'The sum with this line has no other cash line. If the filing also reports restricted cash, the label of the line does not name it, or the line and the restricted cash add up to a wider amount of the filing. If the filing reports no restricted cash and the element is not one for cash with restricted cash, the line equals the amount that the filing reports with such an element.'
    ),
    STRUCT(
      'us-gaap/balance-line/cash-and-equivalents@3',
      'The cash line of the balance sheet, from an element other than the one for cash and cash equivalents',
      'The sum with this line has no other cash line, except one for restricted cash, for cash and securities segregated under federal and other regulations, or for the cash of consolidated funds. If the filing also reports restricted cash, the label of the line does not name it, or the line and the restricted cash add up to a wider amount of the filing. If the filing reports no restricted cash and the element is not one for cash with restricted cash, the line equals the amount that the filing reports with such an element. If the filing reports the cash of consolidated funds apart, the line and this cash can add up to the wider amount instead.'
    ),
    STRUCT(
      'us-gaap/closing-balance/cash-and-equivalents@1',
      'Cash at the end of the period, from the cash flow statement',
      'The filing reports no total. Its cash and due from banks, alone or with other lines, equals this amount.'
    ),
    STRUCT(
      'us-gaap/total/cash-and-equivalents@1',
      'Cash and due from banks + interest-bearing deposits in banks',
      'The filing of a bank reports no total, so its two lines add up.'
    ),
    STRUCT(
      'us-gaap/narrow-part/dividends-paid@2',
      'Payments of ordinary dividends, or of dividends on common stock',
      'The filing reports no total and no line that adds to this one. If it reports both lines, the ordinary dividends count.'
    ),
    STRUCT(
      'us-gaap/total/dividends-paid@1',
      'Payments of dividends on common stock + on preferred stock',
      'The filing reports no total, so its two lines add up.'
    ),
    -- Silver holds values of both versions of the rule. The version changes which filings the rule accepts, not
    -- the calculation.
    STRUCT(
      'us-gaap/part/share-repurchases@2',
      'Payments to buy back common stock',
      'The filing reports no total. If it also reports the cost of the shares bought back, the cash paid counts.'
    ),
    STRUCT(
      'us-gaap/narrow-part/share-repurchases@2',
      'Cost of the shares bought back',
      'The filing reports no cash paid under a standard element, so the cost of the shares counts.'
    ),
    STRUCT(
      'us-gaap/part/share-repurchases@3',
      'Payments to buy back common stock',
      'The filing reports no total. If it also reports the cost of the shares bought back, the cash paid counts.'
    ),
    STRUCT(
      'us-gaap/narrow-part/share-repurchases@3',
      'Cost of the shares bought back',
      'The filing reports no cash paid under a standard element, so the cost of the shares counts.'
    ),
    STRUCT(
      'core/roll-up/liabilities-and-equity@1',
      'Total liabilities and equity = liabilities + temporary equity + equity',
      'No filing gives the whole line for the period, so the total and the other lines give it. If the company has a noncontrolling interest, equity without its share is not the whole equity. If no filing reports temporary equity, it counts as zero.'
    ),
    STRUCT(
      'core/period/q4-from-fy@2',
      'Full year - first nine months',
      'Companies file no report for the fourth quarter alone.'
    ),
    STRUCT(
      'core/roll-up/net-change-in-cash@1',
      'Change in cash - investing cash flow - financing cash flow - effect of exchange rates',
      'No filing reports the total for the period, and these flows always add up to the change in cash.'
    ),
    STRUCT(
      'gold/period/year-to-date-difference@1',
      'Year to date - year to date at the end of the previous quarter',
      'The filing reports the line only for the year to date.'
    )
  ])
),

-- The values without a filed fact, because the filings report no capital expenditures. Each of them is 0.
none_reported_lines AS (
  SELECT cik, block, period_end, concept, sources
  FROM `${gold}.statement_lines`
  WHERE concept = 'CapitalExpenditures'
    AND ARRAY_LENGTH(sources) > 0
    AND NOT EXISTS (SELECT 1 FROM UNNEST(sources) AS source WHERE ARRAY_LENGTH(source.inputs) > 0)
),

-- The rules of each value. A quarter from two year-to-date values also has the rule of gold.
line_rules AS (
  SELECT DISTINCT cik, block, period_end, concept, rule
  FROM `${gold}.line_facts`
  UNION DISTINCT
  SELECT cik, block, period_end, concept, 'gold/period/year-to-date-difference@1' AS rule
  FROM `${gold}.line_facts`
  WHERE year_to_date_difference
  UNION DISTINCT
  -- Only its own element gives a filed gross profit. With another element, gold derived the value.
  SELECT cik, block, period_end, concept, 'gold/roll-up/gross-profit@1' AS rule
  FROM `${gold}.line_facts`
  WHERE concept = 'GrossProfit' AND reason IS NULL AND element != 'GrossProfit'
  UNION DISTINCT
  -- A fourth quarter of silver names only its last rule. The filed element tells which rule gave the year
  -- and the nine months.
  SELECT
    cik, block, period_end, concept,
    -- The alias of the capital expenditures counts one element alone. Next to another line, that element is a line of
    -- a filed sum, so the last branch names its rule.
    CASE IF(
        element = 'PaymentsToAcquireProductiveAssets'
          AND COUNTIF(element != 'PaymentsToAcquireProductiveAssets') OVER filed_period > 0,
        NULL,
        element
      )
      -- A filer can give the continuing operations the element of the total. The discontinued operations then count next to it.
      WHEN 'NetCashProvidedByUsedInOperatingActivities' THEN IF(
        COUNTIF(element = 'CashProvidedByUsedInOperatingActivitiesDiscontinuedOperations') OVER filed_period > 0,
        'us-gaap/proven-sum/operating-cash-flow@1',
        'us-gaap/alias/operating-cash-flow@1'
      )
      WHEN 'CashProvidedByUsedInOperatingActivitiesDiscontinuedOperations' THEN 'us-gaap/proven-sum/operating-cash-flow@1'
      -- The continuing operations count next to the discontinued operations, hold them, or stand alone.
      WHEN 'NetCashProvidedByUsedInOperatingActivitiesContinuingOperations' THEN CASE
        WHEN COUNTIF(element = 'CashProvidedByUsedInOperatingActivitiesDiscontinuedOperations') OVER filed_period > 0
          THEN 'us-gaap/proven-sum/operating-cash-flow@1'
        WHEN holds_discontinued_operations THEN 'us-gaap/proven-part/operating-cash-flow@1'
        ELSE 'us-gaap/part/operating-cash-flow@1'
      END
      WHEN 'PaymentsToAcquireProductiveAssets' THEN 'us-gaap/alias/capital-expenditures@1'
      WHEN 'Revenues' THEN 'us-gaap/alias/revenue@1'
      WHEN 'SalesRevenueNet' THEN 'us-gaap/alias/revenue@1'
      WHEN 'RevenuesNetOfInterestExpense' THEN 'us-gaap/alias/revenue@1'
      WHEN 'RegulatedAndUnregulatedOperatingRevenue' THEN 'us-gaap/alias/revenue@1'
      -- The filed element does not say if the calculation of the filer proved the part. So a part gives the part rule.
      WHEN 'RevenueFromContractWithCustomerExcludingAssessedTax' THEN 'us-gaap/part/revenue@2'
      WHEN 'RevenueFromContractWithCustomerIncludingAssessedTax' THEN 'us-gaap/part/revenue@2'
      WHEN 'SalesRevenueGoodsNet' THEN 'us-gaap/part/revenue@2'
      WHEN 'SalesRevenueServicesNet' THEN 'us-gaap/part/revenue@2'
      WHEN 'UtilityRevenue' THEN 'us-gaap/part/revenue@2'
      WHEN 'ElectricUtilityRevenue' THEN 'us-gaap/part/revenue@2'
      WHEN 'OilAndGasRevenue' THEN 'us-gaap/part/revenue@2'
      -- This element counts only with the proof.
      WHEN 'RegulatedOperatingRevenue' THEN 'us-gaap/proven-part/revenue@2'
      WHEN 'InterestIncomeExpenseNet' THEN 'us-gaap/total/revenue@1'
      WHEN 'NoninterestIncome' THEN 'us-gaap/total/revenue@1'
      WHEN 'CostOfRevenue' THEN 'us-gaap/alias/cost-of-revenue@1'
      WHEN 'CostOfGoodsAndServicesSold' THEN 'us-gaap/part/cost-of-revenue@1'
      WHEN 'GrossProfit' THEN 'us-gaap/alias/gross-profit@1'
      WHEN 'ResearchAndDevelopmentExpense' THEN 'us-gaap/alias/research-development@1'
      WHEN 'ResearchAndDevelopmentExpenseExcludingAcquiredInProcessCost' THEN 'us-gaap/part/research-development@1'
      WHEN 'OperatingIncomeLoss' THEN 'us-gaap/alias/operating-income@1'
      WHEN 'IncomeLossFromContinuingOperationsBeforeIncomeTaxesExtraordinaryItemsNoncontrollingInterest' THEN 'us-gaap/alias/pretax-income@1'
      WHEN 'IncomeLossFromContinuingOperationsBeforeIncomeTaxesMinorityInterestAndIncomeLossFromEquityMethodInvestments' THEN 'us-gaap/part/pretax-income@2'
      WHEN 'IncomeLossFromContinuingOperationsBeforeIncomeTaxesDomestic' THEN 'us-gaap/part/pretax-income@2'
      WHEN 'ProfitLoss' THEN 'us-gaap/alias/net-income@1'
      WHEN 'NetIncomeLoss' THEN 'us-gaap/part/net-income@1'
      WHEN 'PaymentsOfDividends' THEN 'us-gaap/alias/dividends-paid@1'
      WHEN 'PaymentsOfOrdinaryDividends' THEN 'us-gaap/narrow-part/dividends-paid@2'
      WHEN 'PaymentsOfDividendsPreferredStockAndPreferenceStock' THEN 'us-gaap/total/dividends-paid@1'
      WHEN 'PaymentsForRepurchaseOfEquity' THEN 'us-gaap/alias/share-repurchases@1'
      -- A fourth quarter does not say the version of its inputs. It names the newest one. The texts of both versions
      -- are the same.
      WHEN 'PaymentsForRepurchaseOfCommonStock' THEN 'us-gaap/part/share-repurchases@3'
      WHEN 'TreasuryStockValueAcquiredCostMethod' THEN 'us-gaap/narrow-part/share-repurchases@3'
      WHEN 'ShareBasedCompensation' THEN 'us-gaap/alias/share-based-compensation@1'
      WHEN 'InterestExpense' THEN 'us-gaap/alias/interest-expense@1'
      WHEN 'InterestExpenseNonoperating' THEN 'us-gaap/part/interest-expense@2'
      WHEN 'InterestExpenseOperating' THEN 'us-gaap/part/interest-expense@2'
      WHEN 'InterestExpenseDebt' THEN 'us-gaap/narrow-part/interest-expense@2'
      -- The dividends on common stock count alone, or next to the dividends on preferred stock.
      WHEN 'PaymentsOfDividendsCommonStock' THEN IF(
        COUNTIF(element = 'PaymentsOfDividendsPreferredStockAndPreferenceStock')
          OVER filed_period > 0,
        'us-gaap/total/dividends-paid@1',
        'us-gaap/narrow-part/dividends-paid@2'
      )
      -- An element without a rule leaves its value without provenance.
      ELSE CASE
        WHEN concept != 'CapitalExpenditures' THEN NULL
        -- Only a filed sum leaves out a line for this reason. An exchange stops the other two sums. If only
        -- the year or the nine months are a filed sum, the lines of the filed statement also give the other value.
        WHEN leaves_out_a_line THEN 'us-gaap/filed-sum/capital-expenditures@1'
        -- The line total needs property and equipment. The parts total needs one of its parts and never counts
        -- property and equipment. Any other sum is a filed sum. The first list has each line of the two totals.
        WHEN COUNTIF(element NOT IN UNNEST([
          'PaymentsForCapitalImprovements',
          'PaymentsForConstructionInProcess',
          'PaymentsForSoftware',
          'PaymentsToAcquireEquipmentOnLease',
          'PaymentsToAcquireFurnitureAndFixtures',
          'PaymentsToAcquireMachineryAndEquipment',
          'PaymentsToAcquireMineralRights',
          'PaymentsToAcquireOtherProductiveAssets',
          'PaymentsToAcquireOtherPropertyPlantAndEquipment',
          'PaymentsToAcquirePropertyPlantAndEquipment',
          'PaymentsToAcquireSoftware',
          'PaymentsToDevelopSoftware'
        ])) OVER filed_period > 0 THEN 'us-gaap/filed-sum/capital-expenditures@1'
        WHEN COUNTIF(element IN UNNEST([
          'PaymentsToAcquireOtherPropertyPlantAndEquipment',
          'PaymentsToAcquireMachineryAndEquipment',
          'PaymentsForCapitalImprovements',
          'PaymentsToAcquireFurnitureAndFixtures',
          'PaymentsForConstructionInProcess'
        ])) OVER filed_period > 0 THEN IF(
          COUNTIF(element = 'PaymentsToAcquirePropertyPlantAndEquipment') OVER filed_period > 0,
          'us-gaap/filed-sum/capital-expenditures@1',
          'us-gaap/parts-total/capital-expenditures@1'
        )
        WHEN COUNTIF(element = 'PaymentsToAcquirePropertyPlantAndEquipment') OVER filed_period > 0
          THEN 'us-gaap/total/capital-expenditures@1'
        ELSE 'us-gaap/filed-sum/capital-expenditures@1'
      END
    END AS rule
  FROM (
    SELECT
      *,
      COUNTIF(reason = 'other_element_counts') OVER (PARTITION BY cik, block, period_end, concept) > 0 AS leaves_out_a_line,
      COUNTIF(element = 'CashProvidedByUsedInOperatingActivitiesDiscontinuedOperations' AND reason = 'part_of_counted_fact')
        OVER (PARTITION BY cik, block, period_end, concept, filing_id, fact_period_end) > 0 AS holds_discontinued_operations
    FROM `${gold}.line_facts`
    WHERE rule = 'core/period/q4-from-fy@2'
  )
  WHERE reason IS NULL
  WINDOW filed_period AS (PARTITION BY cik, block, period_end, concept, filing_id, fact_period_end)
  UNION DISTINCT
  -- A roll-up of fourth quarters names only the roll-up. Its facts end at the year and at the nine months.
  SELECT cik, block, period_end, concept, 'core/period/q4-from-fy@2' AS rule
  FROM `${gold}.line_facts`
  WHERE reason IS NULL AND rule LIKE 'core/roll-up/%' AND NOT year_to_date_difference
  GROUP BY cik, block, period_end, concept
  HAVING COUNT(DISTINCT fact_period_end) > 1
  UNION DISTINCT
  -- Months with none reported have no fact, so their rule comes from the sources of the value. A fourth
  -- quarter of silver with inputs of the year alone subtracts nine months with none reported.
  SELECT line.cik, line.block, line.period_end, line.concept, rule_id AS rule
  FROM `${gold}.statement_lines` AS line
  CROSS JOIN UNNEST(line.sources) AS source
  CROSS JOIN UNNEST([source.rule, 'us-gaap/none-reported/capital-expenditures@1']) AS rule_id
  WHERE line.concept = 'CapitalExpenditures'
    AND (
      ARRAY_LENGTH(source.inputs) = 0
      OR (
        source.rule = 'core/period/q4-from-fy@2'
        AND NOT EXISTS (SELECT 1 FROM UNNEST(source.inputs) AS input WHERE input.quarters = 3)
      )
    )
  UNION DISTINCT
  SELECT cik, block, period_end, concept, 'gold/period/year-to-date-difference@1' AS rule
  FROM none_reported_lines
  WHERE ARRAY_LENGTH(sources) = 2
),

-- The values that the file shows, each with a text for each of its rules.
explained_lines AS (
  SELECT
    line_rules.cik,
    line_rules.block,
    line_rules.period_end,
    line_rules.concept,
    STRING_AGG(TO_JSON_STRING(line_rules.rule), ',' ORDER BY line_rules.rule) AS rules_json
  FROM line_rules
  JOIN line_values USING (cik, block, period_end, concept)
  JOIN periods USING (cik, block, period_end)
  LEFT JOIN rule_texts ON rule_texts.rule = line_rules.rule
  GROUP BY line_rules.cik, line_rules.block, line_rules.period_end, line_rules.concept
  HAVING COUNTIF(rule_texts.rule IS NULL) = 0
),

line_facts AS (
  SELECT facts.*, SUBSTR(facts.filing_id, 5) AS accession_number
  FROM `${gold}.line_facts` AS facts
  JOIN explained_lines USING (cik, block, period_end, concept)
  -- The export refuses an entry that names one fact twice, so such a value stays without provenance.
  QUALIFY COUNT(*) OVER line = COUNT(DISTINCT TO_JSON_STRING(STRUCT(
    facts.filing_id, facts.element, facts.fact_period_start, facts.fact_period_end, facts.value
  ))) OVER line
  WINDOW line AS (PARTITION BY facts.cik, facts.block, facts.period_end, facts.concept)
),

-- Each fact once per company. An entry of `values` names a fact by its position, from 0.
provenance_facts AS (
  SELECT
    cik, accession_number, fact_period_end, fact_period_start, element, value,
    ROW_NUMBER() OVER (
      PARTITION BY cik
      ORDER BY fact_period_end, fact_period_start, element, accession_number, value
    ) - 1 AS position
  FROM line_facts
  GROUP BY cik, accession_number, fact_period_end, fact_period_start, element, value
),

fact_lists AS (
  SELECT
    cik,
    CONCAT(
      '{"element":[', STRING_AGG(TO_JSON_STRING(element), ',' ORDER BY position),
      '],"value":[', STRING_AGG(CAST(value AS STRING), ',' ORDER BY position),
      '],"period_start":[', STRING_AGG(TO_JSON_STRING(fact_period_start), ',' ORDER BY position),
      '],"period_end":[', STRING_AGG(TO_JSON_STRING(fact_period_end), ',' ORDER BY position),
      '],"accession_number":[', STRING_AGG(TO_JSON_STRING(accession_number), ',' ORDER BY position),
      ']}'
    ) AS facts_json
  FROM provenance_facts
  GROUP BY cik
),

provenance_values AS (
  SELECT
    facts.cik,
    facts.block,
    facts.period_end,
    facts.concept,
    CONCAT(
      '{"concept":', TO_JSON_STRING(facts.concept),
      ',"block":', TO_JSON_STRING(facts.block),
      ',"period_end":', TO_JSON_STRING(facts.period_end),
      ',"rules":[', ANY_VALUE(explained_lines.rules_json),
      '],"add":[', IFNULL(STRING_AGG(IF(facts.reason IS NULL AND facts.sign = 1, CAST(position AS STRING), NULL), ',' ORDER BY position), ''),
      '],"subtract":[', IFNULL(STRING_AGG(IF(facts.reason IS NULL AND facts.sign = -1, CAST(position AS STRING), NULL), ',' ORDER BY position), ''),
      '],"left_out":[', IFNULL(STRING_AGG(IF(facts.reason IS NOT NULL, CONCAT('{"fact":', CAST(position AS STRING), ',"reason":', TO_JSON_STRING(facts.reason), '}'), NULL), ',' ORDER BY position), ''),
      ']}'
    ) AS value_json
  FROM line_facts AS facts
  JOIN explained_lines USING (cik, block, period_end, concept)
  JOIN provenance_facts
    ON provenance_facts.cik = facts.cik
    AND provenance_facts.accession_number = facts.accession_number
    AND provenance_facts.fact_period_end = facts.fact_period_end
    AND provenance_facts.fact_period_start IS NOT DISTINCT FROM facts.fact_period_start
    AND provenance_facts.element = facts.element
    AND provenance_facts.value = facts.value
  GROUP BY facts.cik, facts.block, facts.period_end, facts.concept
  UNION ALL
  SELECT
    line.cik,
    line.block,
    line.period_end,
    line.concept,
    CONCAT(
      '{"concept":', TO_JSON_STRING(line.concept),
      ',"block":', TO_JSON_STRING(line.block),
      ',"period_end":', TO_JSON_STRING(line.period_end),
      ',"rules":[', explained_lines.rules_json,
      '],"add":[],"subtract":[],"left_out":[]}'
    ) AS value_json
  FROM none_reported_lines AS line
  JOIN explained_lines USING (cik, block, period_end, concept)
),

value_lists AS (
  SELECT cik, STRING_AGG(value_json, ',' ORDER BY concept, block, period_end) AS values_json
  FROM provenance_values
  GROUP BY cik
),

-- The filed fact of each value of `segments`, one row per value. A value copies one fact, so the row
-- holds the fact itself. A value whose rule has no text has no row.
segment_facts AS (
  SELECT
    segments.cik,
    segments.axis,
    segments.parent_member,
    segments.member,
    segments.fiscal_year_end,
    copied.measure,
    copied.value,
    copied.fact.rule,
    copied.fact.element,
    copied.fact.period_start,
    copied.fact.period_end,
    SUBSTR(copied.fact.filing_id, 5) AS accession_number,
    (
      SELECT CONCAT('[', STRING_AGG(
        CONCAT('{"axis":', TO_JSON_STRING(pair.item.axis), ',"member":', TO_JSON_STRING(pair.item.member), '}'),
        ',' ORDER BY pair.item.axis, pair.item.member
      ), ']')
      FROM UNNEST(copied.fact.dimensions) AS pair
    ) AS dimensions_json
  FROM `${gold}.segments` AS segments
  CROSS JOIN UNNEST([
    STRUCT('revenue' AS measure, segments.revenue AS value, segments.revenue_fact AS fact),
    STRUCT('operating_income', segments.operating_income, segments.operating_income_fact)
  ]) AS copied
  JOIN rule_texts ON rule_texts.rule = copied.fact.rule
  WHERE copied.value IS NOT NULL AND copied.fact.element IS NOT NULL
),

segment_fact_lists AS (
  SELECT
    cik,
    CONCAT(
      '{"axis":[', STRING_AGG(TO_JSON_STRING(axis), ',' ORDER BY axis, parent_member, member, measure, fiscal_year_end),
      '],"parent_member":[', STRING_AGG(TO_JSON_STRING(parent_member), ',' ORDER BY axis, parent_member, member, measure, fiscal_year_end),
      '],"member":[', STRING_AGG(TO_JSON_STRING(member), ',' ORDER BY axis, parent_member, member, measure, fiscal_year_end),
      '],"measure":[', STRING_AGG(TO_JSON_STRING(measure), ',' ORDER BY axis, parent_member, member, measure, fiscal_year_end),
      '],"fiscal_year_end":[', STRING_AGG(TO_JSON_STRING(fiscal_year_end), ',' ORDER BY axis, parent_member, member, measure, fiscal_year_end),
      '],"rule":[', STRING_AGG(TO_JSON_STRING(rule), ',' ORDER BY axis, parent_member, member, measure, fiscal_year_end),
      '],"element":[', STRING_AGG(TO_JSON_STRING(element), ',' ORDER BY axis, parent_member, member, measure, fiscal_year_end),
      '],"value":[', STRING_AGG(CAST(value AS STRING), ',' ORDER BY axis, parent_member, member, measure, fiscal_year_end),
      '],"period_start":[', STRING_AGG(TO_JSON_STRING(period_start), ',' ORDER BY axis, parent_member, member, measure, fiscal_year_end),
      '],"period_end":[', STRING_AGG(TO_JSON_STRING(period_end), ',' ORDER BY axis, parent_member, member, measure, fiscal_year_end),
      '],"accession_number":[', STRING_AGG(TO_JSON_STRING(accession_number), ',' ORDER BY axis, parent_member, member, measure, fiscal_year_end),
      '],"dimensions":[', STRING_AGG(dimensions_json, ',' ORDER BY axis, parent_member, member, measure, fiscal_year_end),
      ']}'
    ) AS segments_json
  FROM segment_facts
  GROUP BY cik
),

-- The filed fact of each count of `shares`, one row per count: the total of a date, with no `member`, and
-- the count of each class. The value times `later_splits` is the count. The rule of a class is
-- `xbrl::core::share_place::CLASS`, because `mirror_share_totals.classes` holds no rule.
share_facts AS (
  SELECT
    cik,
    period_end,
    member,
    copied.rule,
    copied.element,
    copied.value,
    copied.later_splits,
    SUBSTR(copied.filing_id, 5) AS accession_number,
    (
      SELECT CONCAT('[', IFNULL(STRING_AGG(
        CONCAT('{"axis":', TO_JSON_STRING(pair.axis), ',"member":', TO_JSON_STRING(pair.member), '}'),
        ',' ORDER BY pair.axis, pair.member
      ), ''), ']')
      FROM UNNEST(copied.dimensions) AS pair
    ) AS dimensions_json
  FROM (
    SELECT
      cik,
      period_end,
      CAST(NULL AS STRING) AS member,
      STRUCT(
        fact.filing_id, fact.rule, fact.element, fact.value, fact.later_splits,
        ARRAY(SELECT AS STRUCT pair.item.axis, pair.item.member FROM UNNEST(fact.dimensions) AS pair) AS dimensions
      ) AS copied
    FROM `${gold}.shares`
    WHERE fact.element IS NOT NULL
    UNION ALL
    SELECT
      shares.cik,
      shares.period_end,
      class.member,
      STRUCT(
        class.fact.filing_id, 'core/share-total/class@3' AS rule, class.fact.element, class.fact.value,
        class.fact.later_splits, [STRUCT(class.fact.axis, class.member)] AS dimensions
      )
    FROM `${gold}.shares` AS shares
    CROSS JOIN UNNEST(shares.classes) AS class
    WHERE class.fact.element IS NOT NULL
  )
  JOIN rule_texts ON rule_texts.rule = copied.rule
),

share_fact_lists AS (
  SELECT
    cik,
    CONCAT(
      '{"period_end":[', STRING_AGG(TO_JSON_STRING(period_end), ',' ORDER BY member, period_end),
      '],"member":[', STRING_AGG(TO_JSON_STRING(member), ',' ORDER BY member, period_end),
      '],"rule":[', STRING_AGG(TO_JSON_STRING(rule), ',' ORDER BY member, period_end),
      '],"element":[', STRING_AGG(TO_JSON_STRING(element), ',' ORDER BY member, period_end),
      '],"value":[', STRING_AGG(CAST(value AS STRING), ',' ORDER BY member, period_end),
      '],"later_splits":[', STRING_AGG(CAST(later_splits AS STRING), ',' ORDER BY member, period_end),
      '],"accession_number":[', STRING_AGG(TO_JSON_STRING(accession_number), ',' ORDER BY member, period_end),
      '],"dimensions":[', STRING_AGG(dimensions_json, ',' ORDER BY member, period_end),
      ']}'
    ) AS shares_json
  FROM share_facts
  GROUP BY cik
),

-- The filing and the element of each value of `share_counts` with a known element, one entry per concept, place,
-- member, axis, and element. Such a value is one filed fact, so `share_counts` already holds the amount.
share_count_facts AS (
  SELECT
    cik,
    CONCAT('[', STRING_AGG(entry_json, ',' ORDER BY concept, place, member, axis, element), ']') AS share_counts_json
  FROM (
    SELECT
      cik,
      concept,
      place,
      member,
      axis,
      element,
      CONCAT(
        '{"concept":', TO_JSON_STRING(concept),
        ',"place":', TO_JSON_STRING(place),
        ',"member":', TO_JSON_STRING(member),
        ',"axis":', TO_JSON_STRING(axis),
        ',"element":', TO_JSON_STRING(element),
        ',"period_starts":[', STRING_AGG(TO_JSON_STRING(period_start), ',' ORDER BY period_end, period_start),
        '],"period_ends":[', STRING_AGG(TO_JSON_STRING(period_end), ',' ORDER BY period_end, period_start),
        '],"accession_numbers":[', STRING_AGG(TO_JSON_STRING(SUBSTR(filing_id, 5)), ',' ORDER BY period_end, period_start),
        ']}'
      ) AS entry_json
    FROM `${gold}.share_counts`
    WHERE element IS NOT NULL
    GROUP BY cik, concept, place, member, axis, element
  )
  GROUP BY cik
),

rule_lists AS (
  SELECT
    cik,
    STRING_AGG(
      CONCAT('{"rule":', TO_JSON_STRING(rule), ',"formula":', TO_JSON_STRING(formula), ',"reason":', TO_JSON_STRING(reason), '}'),
      ',' ORDER BY rule
    ) AS rules_json
  FROM (
    SELECT DISTINCT line_rules.cik, line_rules.rule
    FROM line_rules
    JOIN provenance_values USING (cik, block, period_end, concept)
    UNION DISTINCT
    SELECT cik, rule FROM segment_facts
    UNION DISTINCT
    SELECT cik, rule FROM share_facts
  )
  JOIN rule_texts USING (rule)
  GROUP BY cik
),

provenance AS (
  SELECT
    cik,
    CONCAT(
      '{"rules":[', IFNULL(rules_json, ''),
      '],"facts":', IFNULL(
        facts_json,
        '{"element":[],"value":[],"period_start":[],"period_end":[],"accession_number":[]}'
      ),
      ',"values":[', IFNULL(values_json, ''),
      ']', IFNULL(CONCAT(',"segments":', segments_json), ''),
      IFNULL(CONCAT(',"shares":', shares_json), ''),
      IFNULL(CONCAT(',"share_counts":', share_counts_json), ''),
      '}'
    ) AS provenance_json
  FROM rule_lists
  FULL JOIN share_count_facts USING (cik)
  LEFT JOIN value_lists USING (cik)
  LEFT JOIN fact_lists USING (cik)
  LEFT JOIN segment_fact_lists USING (cik)
  LEFT JOIN share_fact_lists USING (cik)
),

-- Filings run oldest first.
filings AS (
  SELECT
    cik,
    CONCAT(
      '{"accession_number":[', STRING_AGG(TO_JSON_STRING(accession_number), ',' ORDER BY filed, accession_number),
      '],"form":[', STRING_AGG(TO_JSON_STRING(form), ',' ORDER BY filed, accession_number),
      '],"filed":[', STRING_AGG(TO_JSON_STRING(filed), ',' ORDER BY filed, accession_number),
      '],"period_of_report":[', STRING_AGG(TO_JSON_STRING(period_of_report), ',' ORDER BY filed, accession_number),
      '],"fiscal_year":[', STRING_AGG(TO_JSON_STRING(fiscal_year), ',' ORDER BY filed, accession_number),
      '],"fiscal_period":[', STRING_AGG(TO_JSON_STRING(fiscal_period), ',' ORDER BY filed, accession_number),
      ']}'
    ) AS filings_json
  FROM `${gold}.filings`
  GROUP BY cik
),

-- One entry per share of a large customer, over all fiscal years. The name stays as filed.
large_customers AS (
  SELECT
    cik,
    STRING_AGG(
      CONCAT(
        '{"fiscal_year":', TO_JSON_STRING(fiscal_year),
        ',"fiscal_year_end":', TO_JSON_STRING(fiscal_year_end),
        ',"member":', TO_JSON_STRING(member),
        ',"name":', TO_JSON_STRING(name),
        ',"share":', CAST(share AS STRING),
        ',"customer_cik":', TO_JSON_STRING(customer_cik),
        ',"is_group":', TO_JSON_STRING(is_group),
        ',"accession_number":', TO_JSON_STRING(accession_number),
        '}'
      ),
      ',' ORDER BY fiscal_year_end, share DESC, member
    ) AS entries_json
  FROM `${gold}.customers`
  GROUP BY cik
),

-- The companies that name a listed company as a customer in their latest annual report. A company
-- that files no more, or that names the customer in an older report only, does not count. The two
-- dates of one fiscal year end can differ by some days, as in customers.sql. If a company files two
-- members for one customer, the larger share counts, because one can hold the other.
dependent_companies AS (
  SELECT
    customers.customer_cik AS cik,
    companies.cik AS dependent_cik,
    companies.name,
    customers.fiscal_year,
    customers.fiscal_year_end,
    customers.share,
    customers.accession_number
  FROM `${gold}.customers` AS customers
  JOIN `${gold}.companies` AS companies USING (cik)
  CROSS JOIN header
  JOIN (
    SELECT cik, MAX(period_of_report) AS period_of_report
    FROM `${gold}.filings`
    -- A 10-KT mostly covers less than a year, so it holds no share and is not the latest report here.
    WHERE form IN ('10-K', '10-K/A', '20-F', '20-F/A', '40-F', '40-F/A')
    GROUP BY cik
  ) AS latest_report USING (cik)
  WHERE customers.customer_cik IS NOT NULL
    AND companies.latest_filed >= DATE_SUB(header.as_of, INTERVAL 15 MONTH)
    AND ABS(DATE_DIFF(customers.fiscal_year_end, latest_report.period_of_report, DAY)) <= 15
  QUALIFY ROW_NUMBER() OVER (
    PARTITION BY customers.customer_cik, companies.cik
    ORDER BY customers.share DESC, customers.member
  ) = 1
),

-- Only the 10 largest shares go into the public file, with the count of all companies (ADR 0184).
dependent_company_lists AS (
  SELECT
    cik,
    CONCAT(
      '{"count":', CAST(COUNT(*) AS STRING),
      ',"companies":[', STRING_AGG(
        CONCAT(
          '{"cik":', TO_JSON_STRING(dependent_cik),
          ',"name":', TO_JSON_STRING(name),
          ',"fiscal_year":', TO_JSON_STRING(fiscal_year),
          ',"fiscal_year_end":', TO_JSON_STRING(fiscal_year_end),
          ',"share":', CAST(share AS STRING),
          ',"accession_number":', TO_JSON_STRING(accession_number),
          '}'
        ),
        ',' ORDER BY share DESC, dependent_cik LIMIT 10
      ),
      ']}'
    ) AS list_json
  FROM dependent_companies
  GROUP BY cik
),

-- Concepts without a line ----------------------------------------------------------------------

-- The date of the latest annual report. An amendment can hold no statement, so the date decides, and
-- each annual filing of that date can give the proof. A Notes file gives the nearest month end, so two
-- filings of one year can differ by up to 15 days.
latest_annual_dates AS (
  SELECT cik, MAX(period_of_report) AS period_of_report
  FROM `${gold}.filings`
  WHERE form IN ('10-K', '10-K/A', '10-KT', '10-KT/A', '20-F', '20-F/A', '40-F', '40-F/A')
  GROUP BY cik
),

-- A company with a value of the concept at that date or later gets no entry. For the same reason, a
-- value up to 15 days earlier counts as one of that date.
not_reported_entries AS (
  SELECT
    filings.cik,
    not_reported.concept,
    ARRAY_AGG(filings.accession_number ORDER BY filings.filed DESC, filings.accession_number DESC LIMIT 1)[OFFSET(0)]
      AS accession_number
  FROM `${gold}.mirror_not_reported` AS not_reported
  JOIN `${gold}.filings` AS filings
    ON filings.cik = not_reported.cik
    AND filings.accession_number = REGEXP_REPLACE(not_reported.filing_id, r'^sec:', '')
  JOIN latest_annual_dates
    ON latest_annual_dates.cik = filings.cik
    AND filings.period_of_report >= DATE_SUB(latest_annual_dates.period_of_report, INTERVAL 15 DAY)
  LEFT JOIN (
    SELECT cik, concept, MAX(period_end) AS period_end
    FROM `${gold}.statement_lines`
    WHERE value IS NOT NULL
    GROUP BY cik, concept
  ) AS latest_values
    ON latest_values.cik = not_reported.cik
    AND latest_values.concept = not_reported.concept
  WHERE filings.form IN ('10-K', '10-K/A', '10-KT', '10-KT/A', '20-F', '20-F/A', '40-F', '40-F/A')
    AND (
      latest_values.period_end IS NULL
      OR latest_values.period_end < DATE_SUB(filings.period_of_report, INTERVAL 15 DAY)
    )
  GROUP BY filings.cik, not_reported.concept
),

not_reported_lists AS (
  SELECT
    cik,
    STRING_AGG(
      CONCAT(
        '{"concept":', TO_JSON_STRING(concept),
        ',"accession_number":', TO_JSON_STRING(accession_number),
        '}'
      ),
      ',' ORDER BY concept
    ) AS entries_json
  FROM not_reported_entries
  GROUP BY cik
),

-- The three kinds of file ----------------------------------------------------------------------

company_files AS (
  SELECT
    CONCAT('companies/', companies.cik, '.json') AS path,
    companies.cik,
    'company' AS kind,
    header.company_schema_version AS schema_version,
    CONCAT(
      '{', header.company_fields_json,
      ',"company":{"cik":', TO_JSON_STRING(companies.cik),
      ',"name":', TO_JSON_STRING(companies.name),
      ',"tickers":', TO_JSON_STRING(companies.tickers),
      ',"currency":', TO_JSON_STRING(companies.currency),
      ',"fiscal_year_end_month":', TO_JSON_STRING(companies.fiscal_year_end_month),
      ',"sic":', TO_JSON_STRING(companies.sic),
      ',"template":', TO_JSON_STRING(companies.template),
      ',"template_rule":', TO_JSON_STRING(companies.template_rule),
      '},"financials":', financials.financials_json,
      -- A company without an entry does not have the key.
      IFNULL(CONCAT(',"not_reported":[', not_reported_lists.entries_json, ']'), ''),
      ',"shares":', IFNULL(shares.shares_json, '{"period_ends":[],"shares_outstanding":[],"split_factor":[],"classes":[]}'),
      ',"share_counts":{"counts":[', IFNULL(share_count_lists.counts_json, ''),
      '],"splits":[', IFNULL(split_lists.splits_json, ''),
      ']}',
      -- A company without a customer, or that no company names, does not have the key.
      IFNULL(CONCAT(',"large_customers":[', large_customers.entries_json, ']'), ''),
      IFNULL(CONCAT(',"dependent_companies":', dependent_company_lists.list_json), ''),
      ',"segments":', IFNULL(segments.segments_json, '{"fiscal_year_ends":[],"segments":[]}'),
      ',"filings":', IFNULL(
        filings.filings_json,
        '{"accession_number":[],"form":[],"filed":[],"period_of_report":[],"fiscal_year":[],"fiscal_period":[]}'
      ),
      ',"provenance":', IFNULL(
        provenance.provenance_json,
        '{"rules":[],"facts":{"element":[],"value":[],"period_start":[],"period_end":[],"accession_number":[]},"values":[]}'
      ),
      '}'
    ) AS body
  FROM `${gold}.companies` AS companies
  CROSS JOIN header
  JOIN financials USING (cik)
  LEFT JOIN not_reported_lists USING (cik)
  LEFT JOIN shares USING (cik)
  LEFT JOIN share_count_lists USING (cik)
  LEFT JOIN split_lists USING (cik)
  LEFT JOIN large_customers USING (cik)
  LEFT JOIN dependent_company_lists USING (cik)
  LEFT JOIN segments USING (cik)
  LEFT JOIN filings USING (cik)
  LEFT JOIN provenance USING (cik)
),

-- The list files hold one entry per company, by CIK. The arrays come from an aggregate over the
-- companies, which gives one row even without companies, and the header joins that row.
companies_file AS (
  SELECT
    'companies.json' AS path,
    CAST(NULL AS STRING) AS cik,
    'companies' AS kind,
    header.schema_version,
    CONCAT(
      '{', header.fields_json,
      ',"columns":{"cik":[', IFNULL(lists.cik, ''),
      '],"name":[', IFNULL(lists.name, ''),
      '],"tickers":[', IFNULL(lists.tickers, ''),
      ']}}'
    ) AS body
  FROM header
  CROSS JOIN (
    SELECT
      STRING_AGG(TO_JSON_STRING(cik), ',' ORDER BY cik) AS cik,
      STRING_AGG(TO_JSON_STRING(name), ',' ORDER BY cik) AS name,
      STRING_AGG(TO_JSON_STRING(tickers), ',' ORDER BY cik) AS tickers
    FROM `${gold}.companies`
  ) AS lists
),

-- Each company of gold.companies gets an entry. A company without a screener row gets nulls.
-- A company is active if its latest filing date lies on or after as_of minus 15 months
-- (gold/DESIGN.md, "Companies the Screener Shows"). A company without a filing date fails the step.
screener_entries AS (
  SELECT
    companies.cik,
    companies.tickers[SAFE_OFFSET(0)] AS ticker,
    companies.name,
    companies.currency,
    screener.latest_quarter_end,
    companies.latest_filed >= DATE_SUB(header.as_of, INTERVAL 15 MONTH) AS active,
    IFNULL(
      companies.latest_filed,
      ERROR(CONCAT('gold.companies has no latest_filed for the CIK ', companies.cik))
    ) AS latest_filed,
    companies.template,
    IFNULL(CAST(screener.revenue_ttm AS STRING), 'null') AS revenue_ttm,
    IF(screener.revenue_growth_ttm IS NULL OR IS_NAN(screener.revenue_growth_ttm) OR IS_INF(screener.revenue_growth_ttm), 'null', CAST(screener.revenue_growth_ttm AS STRING)) AS revenue_growth_ttm,
    IF(screener.gross_margin_ttm IS NULL OR IS_NAN(screener.gross_margin_ttm) OR IS_INF(screener.gross_margin_ttm), 'null', CAST(screener.gross_margin_ttm AS STRING)) AS gross_margin_ttm,
    IF(screener.operating_margin_ttm IS NULL OR IS_NAN(screener.operating_margin_ttm) OR IS_INF(screener.operating_margin_ttm), 'null', CAST(screener.operating_margin_ttm AS STRING)) AS operating_margin_ttm,
    IF(screener.pretax_margin_ttm IS NULL OR IS_NAN(screener.pretax_margin_ttm) OR IS_INF(screener.pretax_margin_ttm), 'null', CAST(screener.pretax_margin_ttm AS STRING)) AS pretax_margin_ttm,
    IFNULL(CAST(screener.net_income_ttm AS STRING), 'null') AS net_income_ttm,
    IF(screener.net_margin_ttm IS NULL OR IS_NAN(screener.net_margin_ttm) OR IS_INF(screener.net_margin_ttm), 'null', CAST(screener.net_margin_ttm AS STRING)) AS net_margin_ttm,
    IF(screener.research_development_share_ttm IS NULL OR IS_NAN(screener.research_development_share_ttm) OR IS_INF(screener.research_development_share_ttm), 'null', CAST(screener.research_development_share_ttm AS STRING)) AS research_development_share_ttm,
    IFNULL(CAST(screener.free_cash_flow_ttm AS STRING), 'null') AS free_cash_flow_ttm,
    IF(screener.free_cash_flow_margin_ttm IS NULL OR IS_NAN(screener.free_cash_flow_margin_ttm) OR IS_INF(screener.free_cash_flow_margin_ttm), 'null', CAST(screener.free_cash_flow_margin_ttm AS STRING)) AS free_cash_flow_margin_ttm,
    IFNULL(CAST(screener.cash_and_investments AS STRING), 'null') AS cash_and_investments,
    IFNULL(CAST(screener.long_term_debt AS STRING), 'null') AS long_term_debt,
    IFNULL(CAST(screener.net_debt AS STRING), 'null') AS net_debt,
    IFNULL(CAST(screener.equity AS STRING), 'null') AS equity,
    IFNULL(CAST(screener.shares_outstanding AS STRING), 'null') AS shares_outstanding,
    IF(screener.shares_change_1y IS NULL OR IS_NAN(screener.shares_change_1y) OR IS_INF(screener.shares_change_1y), 'null', CAST(screener.shares_change_1y AS STRING)) AS shares_change_1y
  FROM `${gold}.companies` AS companies
  CROSS JOIN header
  LEFT JOIN `${gold}.screener` AS screener
    USING (cik)
),

screener_file AS (
  SELECT
    'screener.json' AS path,
    CAST(NULL AS STRING) AS cik,
    'screener' AS kind,
    header.screener_schema_version AS schema_version,
    CONCAT(
      '{', header.screener_fields_json,
      ',"columns":{', lists.columns_json,
      '}}'
    ) AS body
  FROM header
  CROSS JOIN (
    SELECT
      CONCAT(
        '"cik":[', IFNULL(STRING_AGG(TO_JSON_STRING(cik), ',' ORDER BY cik), ''),
        '],"ticker":[', IFNULL(STRING_AGG(TO_JSON_STRING(ticker), ',' ORDER BY cik), ''),
        '],"name":[', IFNULL(STRING_AGG(TO_JSON_STRING(name), ',' ORDER BY cik), ''),
        '],"currency":[', IFNULL(STRING_AGG(TO_JSON_STRING(currency), ',' ORDER BY cik), ''),
        '],"latest_quarter_end":[', IFNULL(STRING_AGG(TO_JSON_STRING(latest_quarter_end), ',' ORDER BY cik), ''),
        '],"active":[', IFNULL(STRING_AGG(TO_JSON_STRING(active), ',' ORDER BY cik), ''),
        '],"latest_filed":[', IFNULL(STRING_AGG(TO_JSON_STRING(latest_filed), ',' ORDER BY cik), ''),
        '],"template":[', IFNULL(STRING_AGG(TO_JSON_STRING(template), ',' ORDER BY cik), ''),
        '],"revenue_ttm":[', IFNULL(STRING_AGG(revenue_ttm, ',' ORDER BY cik), ''),
        '],"revenue_growth_ttm":[', IFNULL(STRING_AGG(revenue_growth_ttm, ',' ORDER BY cik), ''),
        '],"gross_margin_ttm":[', IFNULL(STRING_AGG(gross_margin_ttm, ',' ORDER BY cik), ''),
        '],"operating_margin_ttm":[', IFNULL(STRING_AGG(operating_margin_ttm, ',' ORDER BY cik), ''),
        '],"pretax_margin_ttm":[', IFNULL(STRING_AGG(pretax_margin_ttm, ',' ORDER BY cik), ''),
        '],"net_income_ttm":[', IFNULL(STRING_AGG(net_income_ttm, ',' ORDER BY cik), ''),
        '],"net_margin_ttm":[', IFNULL(STRING_AGG(net_margin_ttm, ',' ORDER BY cik), ''),
        '],"research_development_share_ttm":[', IFNULL(STRING_AGG(research_development_share_ttm, ',' ORDER BY cik), ''),
        '],"free_cash_flow_ttm":[', IFNULL(STRING_AGG(free_cash_flow_ttm, ',' ORDER BY cik), ''),
        '],"free_cash_flow_margin_ttm":[', IFNULL(STRING_AGG(free_cash_flow_margin_ttm, ',' ORDER BY cik), ''),
        '],"cash_and_investments":[', IFNULL(STRING_AGG(cash_and_investments, ',' ORDER BY cik), ''),
        '],"long_term_debt":[', IFNULL(STRING_AGG(long_term_debt, ',' ORDER BY cik), ''),
        '],"net_debt":[', IFNULL(STRING_AGG(net_debt, ',' ORDER BY cik), ''),
        '],"equity":[', IFNULL(STRING_AGG(equity, ',' ORDER BY cik), ''),
        '],"shares_outstanding":[', IFNULL(STRING_AGG(shares_outstanding, ',' ORDER BY cik), ''),
        '],"shares_change_1y":[', IFNULL(STRING_AGG(shares_change_1y, ',' ORDER BY cik), ''),
        ']'
      ) AS columns_json
    FROM screener_entries
  ) AS lists
)

SELECT path, cik, kind, schema_version, body FROM companies_file
UNION ALL
SELECT path, cik, kind, schema_version, body FROM screener_file
UNION ALL
SELECT path, cik, kind, schema_version, body FROM company_files
