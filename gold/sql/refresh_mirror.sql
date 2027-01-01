-- Table: mirror_share_totals, mirror_share_counts, mirror_average_shares, mirror_filed_amounts, mirror_customer_shares, built_units, build_lock, build_runs. Inputs: silver.unit_manifests, silver.candidates_all_units, silver.as_is_facts_all_units, gold.built_units, gold.build_lock. Tickets: STA-713, STA-772, STA-848, STA-904, STA-912, STA-979, STA-1014, STA-1093, STA-1137, STA-1145, STA-1147.
-- A script: the body of the procedure `gold.refresh_mirror(mode STRING, build_id STRING)`.
-- It replaces the rows of the changed units of `candidates` in `mirror_share_totals`,
-- `mirror_share_counts`, and `mirror_average_shares`, and the rows of the changed units of
-- `as_is_facts` in `mirror_filed_amounts` and `mirror_customer_shares`. It writes one row of `build_runs`.
-- `gold/design/daily_build.md`, "Staging", describes each step.

-- The tables have columns named `mode` and `build_id`. In a query, a column name wins over a
-- variable of the same name, so the script copies the arguments into variables of other names.
DECLARE run_mode STRING DEFAULT mode;
DECLARE run_id STRING DEFAULT build_id;
DECLARE run_started_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP();
DECLARE insert_bytes INT64;
DECLARE instance_keys ARRAY<STRING>;
DECLARE notes_keys ARRAY<STRING>;
DECLARE insert_paths ARRAY<STRING>;
DECLARE run_as_of DATE;
DECLARE changed_units INT64;
DECLARE conflicts INT64;
DECLARE failure STRING;
-- Each standard concept of a share count, with the kind of the stock and the measure. The kind is
-- null if the filed element does not name the stock. The test `share_count_list` of the crate `gold`
-- compares the list with the concepts of the crate `xbrl`.
DECLARE share_concepts ARRAY<STRUCT<concept STRING, kind STRING, measure STRING>> DEFAULT [
  ('SharesOutstanding', 'common', 'outstanding'),
  ('CommonSharesIssued', 'common', 'issued'),
  ('CommonSharesAuthorized', 'common', 'authorized'),
  ('PreferredSharesOutstanding', 'preferred', 'outstanding'),
  ('PreferredSharesIssued', 'preferred', 'issued'),
  ('PreferredSharesAuthorized', 'preferred', 'authorized'),
  ('RedeemableSharesOutstanding', 'redeemable', 'outstanding'),
  ('RedeemableSharesIssued', 'redeemable', 'issued'),
  ('RedeemableSharesAuthorized', 'redeemable', 'authorized'),
  ('UnspecifiedSharesOutstanding', NULL, 'outstanding'),
  ('UnspecifiedSharesIssued', NULL, 'issued'),
  ('TreasurySharesHeld', 'treasury', 'held'),
  ('CommonTreasurySharesHeld', 'treasury', 'held'),
  ('PreferredTreasurySharesHeld', 'treasury', 'held'),
  ('SharesBoughtIntoTreasury', NULL, 'bought_into_treasury'),
  ('SharesBoughtBack', NULL, 'bought_back'),
  ('SharesBoughtAndRetired', NULL, 'bought_and_retired')
];
-- Each US GAAP element that can give, or stop, a value of the operating cash flow or of the capital
-- expenditures, each child of the filed total of the capital expenditures, and each element that can give
-- a value of another line with facts. The test
-- `filed_amount_list` of the crate `gold` compares the list with the crate `xbrl`.
DECLARE amount_elements ARRAY<STRING> DEFAULT [
  'Assets',
  'Cash',
  'CashAndCashEquivalentsAtCarryingValue',
  'CashAndCashEquivalentsPeriodIncreaseDecrease',
  'CashAndDueFromBanks',
  'CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalents',
  'CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalentsContinuingOperations',
  'CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalentsIncludingDisposalGroupAndDiscontinuedOperations',
  'CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalentsPeriodIncreaseDecreaseExcludingExchangeRateEffect',
  'CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalentsPeriodIncreaseDecreaseIncludingExchangeRateEffect',
  'CashPeriodIncreaseDecrease',
  'CashProvidedByUsedInFinancingActivitiesDiscontinuedOperations',
  'CashProvidedByUsedInInvestingActivitiesDiscontinuedOperations',
  'CashProvidedByUsedInOperatingActivitiesDiscontinuedOperations',
  'CostOfGoodsAndServicesSold',
  'CostOfRevenue',
  'EffectOfExchangeRateOnCashAndCashEquivalents',
  'EffectOfExchangeRateOnCashAndCashEquivalentsContinuingOperations',
  'EffectOfExchangeRateOnCashAndCashEquivalentsDiscontinuedOperations',
  'EffectOfExchangeRateOnCashCashEquivalentsRestrictedCashAndRestrictedCashEquivalents',
  'EffectOfExchangeRateOnCashCashEquivalentsRestrictedCashAndRestrictedCashEquivalentsDisposalGroupIncludingDiscontinuedOperations',
  'EffectOfExchangeRateOnCashCashEquivalentsRestrictedCashAndRestrictedCashEquivalentsIncludingDisposalGroupAndDiscontinuedOperations',
  'ElectricUtilityRevenue',
  'GrossProfit',
  'IncomeLossFromContinuingOperationsBeforeIncomeTaxesDomestic',
  'IncomeLossFromContinuingOperationsBeforeIncomeTaxesExtraordinaryItemsNoncontrollingInterest',
  'IncomeLossFromContinuingOperationsBeforeIncomeTaxesMinorityInterestAndIncomeLossFromEquityMethodInvestments',
  'InterestBearingDepositsInBanks',
  'InterestExpense',
  'InterestExpenseDebt',
  'InterestExpenseNonoperating',
  'InterestExpenseOperating',
  'InterestIncomeExpenseNet',
  'Liabilities',
  'LiabilitiesAndStockholdersEquity',
  'LongTermDebt',
  'LongTermDebtAndCapitalLeaseObligationsIncludingCurrentMaturities',
  'LongTermDebtMaturitiesRepaymentsOfPrincipalAfterYearFive',
  'LongTermDebtMaturitiesRepaymentsOfPrincipalInNextRollingTwelveMonths',
  'LongTermDebtMaturitiesRepaymentsOfPrincipalInNextTwelveMonths',
  'LongTermDebtMaturitiesRepaymentsOfPrincipalInRollingAfterYearFive',
  'LongTermDebtMaturitiesRepaymentsOfPrincipalInRollingYearFive',
  'LongTermDebtMaturitiesRepaymentsOfPrincipalInRollingYearFour',
  'LongTermDebtMaturitiesRepaymentsOfPrincipalInRollingYearThree',
  'LongTermDebtMaturitiesRepaymentsOfPrincipalInRollingYearTwo',
  'LongTermDebtMaturitiesRepaymentsOfPrincipalInYearFive',
  'LongTermDebtMaturitiesRepaymentsOfPrincipalInYearFour',
  'LongTermDebtMaturitiesRepaymentsOfPrincipalInYearThree',
  'LongTermDebtMaturitiesRepaymentsOfPrincipalInYearTwo',
  'LongTermDebtNoncurrent',
  'MarketableSecuritiesCurrent',
  'NetCashProvidedByUsedInDiscontinuedOperations',
  'NetCashProvidedByUsedInFinancingActivities',
  'NetCashProvidedByUsedInFinancingActivitiesContinuingOperations',
  'NetCashProvidedByUsedInInvestingActivities',
  'NetCashProvidedByUsedInInvestingActivitiesContinuingOperations',
  'NetCashProvidedByUsedInOperatingActivities',
  'NetCashProvidedByUsedInOperatingActivitiesContinuingOperations',
  'NetIncomeLoss',
  'NetIncomeLossAttributableToNoncontrollingInterest',
  'NoninterestIncome',
  'OilAndGasRevenue',
  'OperatingIncomeLoss',
  'PaymentForAcquisitionCryptoAsset',
  'PaymentsForCapitalImprovements',
  'PaymentsForConstructionInProcess',
  'PaymentsForDelayedTaxExemptExchange',
  'PaymentsForRepurchaseOfCommonStock',
  'PaymentsForRepurchaseOfEquity',
  'PaymentsForSoftware',
  'PaymentsOfDividends',
  'PaymentsOfDividendsCommonStock',
  'PaymentsOfDividendsPreferredStockAndPreferenceStock',
  'PaymentsOfOrdinaryDividends',
  'PaymentsToAcquireEquipmentOnLease',
  'PaymentsToAcquireFurnitureAndFixtures',
  'PaymentsToAcquireIntangibleAssets',
  'PaymentsToAcquireMachineryAndEquipment',
  'PaymentsToAcquireMineralRights',
  'PaymentsToAcquireOtherProductiveAssets',
  'PaymentsToAcquireOtherPropertyPlantAndEquipment',
  'PaymentsToAcquireProductiveAssets',
  'PaymentsToAcquirePropertyPlantAndEquipment',
  'PaymentsToAcquireSoftware',
  'PaymentsToDevelopSoftware',
  'ProfitLoss',
  'RedeemableNoncontrollingInterestEquityCarryingAmount',
  'RedeemableNoncontrollingInterestEquityCommonCarryingAmount',
  'RedeemableNoncontrollingInterestEquityOtherCarryingAmount',
  'RedeemableNoncontrollingInterestEquityOtherFairValue',
  'RedeemableNoncontrollingInterestEquityPreferredCarryingAmount',
  'RegulatedAndUnregulatedOperatingRevenue',
  'RegulatedOperatingRevenue',
  'ResearchAndDevelopmentExpense',
  'ResearchAndDevelopmentExpenseExcludingAcquiredInProcessCost',
  'RevenueFromContractWithCustomerExcludingAssessedTax',
  'RevenueFromContractWithCustomerIncludingAssessedTax',
  'Revenues',
  'RevenuesNetOfInterestExpense',
  'SalesRevenueGoodsNet',
  'SalesRevenueNet',
  'SalesRevenueServicesNet',
  'ShareBasedCompensation',
  'ShortTermInvestments',
  'StockholdersEquity',
  'StockholdersEquityIncludingPortionAttributableToNoncontrollingInterest',
  'TemporaryEquityCarryingAmountAttributableToParent',
  'TemporaryEquityCarryingAmountIncludingPortionAttributableToNoncontrollingInterests',
  'TreasuryStockValueAcquiredCostMethod',
  'UtilityRevenue'
];
-- Each word that can count a line of the filed sum of the capital expenditures. Such a line can be any element of
-- US GAAP or of the filer, so no list can name it. The same test compares the words with the crate `xbrl`.
DECLARE filed_sum_words ARRAY<STRING> DEFAULT [
  'acquireland',
  'aircraft',
  'building',
  'capitaladdition',
  'capitalasset',
  'capitalexpenditure',
  'capitalimprovement',
  'capitalizedcost',
  'capitalizedsoftware',
  'construction',
  'drillingrig',
  'drydock',
  'energystorage',
  'energysystem',
  'equipment',
  'fixedasset',
  'furniture',
  'hotel',
  'independentpower',
  'landandland',
  'landcontract',
  'landheld',
  'landpurchase',
  'leasehold',
  'machinery',
  'minedevelopment',
  'mineral',
  'mining',
  'newbuild',
  'nuclearfuel',
  'ofland',
  'oilandgas',
  'oilandnaturalgas',
  'plantand',
  'premises',
  'productiveasset',
  'properties',
  'property',
  'railcar',
  'realestate',
  'rentalasset',
  'rollingstock',
  'satellite',
  'software',
  'solarpower',
  'tenantimprovement',
  'timberland',
  'tools',
  'vehicle',
  'vendingmachine',
  'vessel',
  'watersystem',
  'website'
];
-- Each benchmark that stands for the total revenue of the company: two members of US GAAP, then members that
-- filers define. For each member of a filer, one annual report states the tagged share as a share of the total
-- revenue. A member for one product, one segment, leases, gross sales, or receivables is not on the list. The US
-- GAAP member `SalesRevenueGoodsNet` leaves out services. Some filers use the member `Sales` for product sales
-- only. So these two are not on the list either.
DECLARE total_revenue_benchmarks ARRAY<STRING> DEFAULT [
  'SalesRevenueNet',
  'RevenueFromContractWithCustomer',
  'ConsolidatedSalesRevenue',
  'NetSalesBenchmark',
  'Revenue',
  'RevenueBenchmark',
  'RevenueNet',
  'RevenuesNet',
  'SalesNet',
  'SalesRevenuesGoodsNet',
  'TotalRevenue',
  'TotalRevenues'
];
-- Each company that names a segment on a customer share of the total revenue, such as NVIDIA. An annual report for
-- 2025 or 2026 of each one states the tagged share as a share of the total revenue. Other companies tag a share of
-- the segment in the same way, such as Oshkosh, so a company enters only after a check of its report.
DECLARE segment_tag_companies ARRAY<STRING> DEFAULT [
  '0000034067', -- DMC Global
  '0000077543', -- Tutor Perini
  '0001045810', -- NVIDIA
  '0001069258', -- Kratos Defense & Security Solutions
  '0001076930', -- Novanta
  '0001124198', -- Fluor
  '0001370946', -- Owens Corning
  '0001421517', -- Energy Recovery
  '0001590364', -- FTAI Aviation
  '0001674335', -- JELD-WEN
  '0001674930', -- Fulgent Genetics
  '0001895262' -- Noble
];
-- The checked reports state the shares of three years. An older share with a segment stays out.
DECLARE segment_tag_first_period_end DATE DEFAULT DATE '2023-12-01';

IF run_mode IS NULL OR run_mode NOT IN ('daily', 'full') THEN
  RAISE USING MESSAGE = FORMAT("[InvalidMode] The mode must be 'daily' or 'full', Reason: '%t'", run_mode);
END IF;
IF run_id IS NULL OR run_id = '' THEN
  RAISE USING MESSAGE = '[MissingBuildId] The build ID must not be empty';
END IF;

-- A snapshot of the ledger, taken before the read of the manifests. Both sets come from it, and
-- the transaction compares the ledger with it. A run that commits after this statement changes the
-- ledger, and the comparison finds the change.
CREATE OR REPLACE TEMP TABLE refresh_ledger AS
SELECT dataset, source, unit_kind, unit_key, execution_id, written_at, build_id, built_at
FROM `${gold}.built_units`;

-- The current units of the four datasets that gold reads.
CREATE OR REPLACE TEMP TABLE refresh_current_units AS
SELECT dataset, source, unit_kind, unit_key, execution_id, written_at, files
FROM `${silver}.unit_manifests`
WHERE dataset IN ('standardized_facts', 'candidates', 'as_is_facts', 'filings');

-- Insert set: each current unit of `candidates` or `as_is_facts` with no ledger row of the same
-- version. In the mode `full`, every such unit.
CREATE OR REPLACE TEMP TABLE refresh_insert_set AS
SELECT unit.*
FROM refresh_current_units AS unit
WHERE unit.dataset IN ('candidates', 'as_is_facts')
  AND (
    run_mode = 'full'
    OR NOT EXISTS (
      SELECT 1
      FROM refresh_ledger AS ledger
      WHERE ledger.dataset = unit.dataset
        AND ledger.source IS NOT DISTINCT FROM unit.source
        AND ledger.unit_kind = unit.unit_kind
        AND ledger.unit_key = unit.unit_key
        AND ledger.execution_id IS NOT DISTINCT FROM unit.execution_id
        AND ledger.written_at = unit.written_at
    )
  );

-- Delete set: each ledger row with no current unit of the same version. In the mode `full`, every
-- ledger row.
CREATE OR REPLACE TEMP TABLE refresh_delete_set AS
SELECT ledger.dataset, ledger.source, ledger.unit_kind, ledger.unit_key, ledger.execution_id, ledger.written_at
FROM refresh_ledger AS ledger
WHERE run_mode = 'full'
  OR NOT EXISTS (
    SELECT 1
    FROM refresh_current_units AS unit
    WHERE unit.dataset = ledger.dataset
      AND unit.source IS NOT DISTINCT FROM ledger.source
      AND unit.unit_kind = ledger.unit_kind
      AND unit.unit_key = ledger.unit_key
      AND unit.execution_id IS NOT DISTINCT FROM ledger.execution_id
      AND unit.written_at = ledger.written_at
  );

-- The units whose rows the transaction replaces. A replaced unit keeps its `source` and `unit_key`. The
-- two datasets share their unit keys, so each `DELETE` also filters on `dataset`.
CREATE OR REPLACE TEMP TABLE refresh_changed_units AS
SELECT dataset, source, unit_key FROM refresh_delete_set
UNION DISTINCT
SELECT dataset, source, unit_key FROM refresh_insert_set;

-- One statement sets every variable, because each statement that reads a table bills at least
-- 10 MB. Only a filter on `unit_key` through a variable makes BigQuery skip the folders of the
-- other units. A folder also holds the files of a replaced version or a failed attempt of its unit,
-- so the read keeps only the files that the manifests list. The keys cover both datasets, and the path of
-- a file starts with its dataset, so a read skips a unit that changed only in the other dataset.
SET (run_as_of, insert_bytes, instance_keys, notes_keys, insert_paths, changed_units) = (
  SELECT AS STRUCT
    (SELECT DATE(MAX(written_at)) FROM refresh_current_units),
    (SELECT IFNULL(SUM(file.item.bytes), 0) FROM refresh_insert_set, UNNEST(files) AS file),
    (SELECT IFNULL(ARRAY_AGG(unit_key), []) FROM refresh_insert_set WHERE source = 'instance'),
    (SELECT IFNULL(ARRAY_AGG(unit_key), []) FROM refresh_insert_set WHERE source = 'notes'),
    (SELECT IFNULL(ARRAY_AGG(file.item.path), []) FROM refresh_insert_set, UNNEST(files) AS file),
    (SELECT COUNT(*) FROM refresh_insert_set) + (SELECT COUNT(*) FROM refresh_delete_set)
);

-- Guard: a daily run reads at most 2 GB of Parquet files. It fails before it reads them.
IF run_mode = 'daily' AND insert_bytes > 2000000000 THEN
  RAISE USING MESSAGE = FORMAT(
    "[UnexpectedInsertSize] The changed units hold more than 2 GB of files, run the mode 'full', Reason: '%d bytes'",
    insert_bytes
  );
END IF;

-- Every candidate of a share count, of an average, of the earnings per share, and of the net income.
-- Only the rows of a share count have a `measure`. One statement reads all of them, because each read of
-- silver bills. A manifest lists a path below the bucket, and `_FILE_NAME` starts with
-- `gs://<bucket>/`.
CREATE OR REPLACE TEMP TABLE refresh_share_rows AS
SELECT
  filing_id, entity_id, concept, share_concept.kind, share_concept.measure, period_start,
  period_end, quarters, unit, value, rule, dimensions, inputs, filed, accepted, source, unit_key
FROM (
  SELECT *
  FROM `${silver}.candidates_all_units`
  WHERE source = 'instance'
    AND unit_key IN UNNEST(instance_keys)
    AND REGEXP_REPLACE(_FILE_NAME, r'^gs://[^/]+/', '') IN UNNEST(insert_paths)
  UNION ALL
  SELECT *
  FROM `${silver}.candidates_all_units`
  WHERE source = 'notes'
    AND unit_key IN UNNEST(notes_keys)
    AND REGEXP_REPLACE(_FILE_NAME, r'^gs://[^/]+/', '') IN UNNEST(insert_paths)
)
LEFT JOIN UNNEST(share_concepts) AS share_concept USING (concept)
WHERE scope IS NULL
  AND (
    share_concept.measure IS NOT NULL
    OR concept IN (
      'WeightedAverageSharesBasic',
      'EarningsPerShareBasic',
      'NetIncome',
      'NetIncomeAttributableToParent'
    )
  );

-- Each share count as filed. A count without dimensions is a count of the whole company. The rule
-- tells whether the one pair of any other count names a class of stock or a component of equity. A
-- candidate without dimensions of a share-total rule is the count of a component, or that count less
-- the treasury shares. The component has a row of its own, so the candidate stays out.
CREATE OR REPLACE TEMP TABLE refresh_new_counts AS
SELECT
  filing_id,
  LPAD(entity_id, 10, '0') AS cik,
  concept,
  kind,
  measure,
  CASE
    WHEN ARRAY_LENGTH(dimensions) = 0 THEN 'company'
    WHEN STARTS_WITH(rule, 'core/share-total/class@') THEN 'class'
    WHEN STARTS_WITH(rule, 'core/share-total/component@') THEN 'component'
  END AS place,
  dimensions[SAFE_OFFSET(0)].item.axis,
  dimensions[SAFE_OFFSET(0)].item.member,
  period_start,
  period_end,
  value,
  rule,
  -- The element of the one filed fact that the count copies.
  IF(ARRAY_LENGTH(inputs) = 1, inputs[OFFSET(0)].item.concept_name, NULL) AS element,
  filed,
  accepted,
  source,
  unit_key
FROM refresh_share_rows
WHERE measure IS NOT NULL
  AND (
    (ARRAY_LENGTH(dimensions) = 0 AND NOT STARTS_WITH(rule, 'core/share-total/'))
    OR (
      ARRAY_LENGTH(dimensions) = 1
      AND (
        STARTS_WITH(rule, 'core/share-total/class@')
        OR STARTS_WITH(rule, 'core/share-total/component@')
      )
    )
  );

-- Each weighted average of the shares of the whole company. The basic earnings per share and the net
-- income come from the same filing, period, and silver unit. If a filing gives them in two currencies,
-- the first unit in alphabetical order counts. The two net incomes have one unit.
CREATE OR REPLACE TEMP TABLE refresh_new_averages AS
WITH
  company_rows AS (
    SELECT *
    FROM refresh_share_rows
    WHERE measure IS NULL
      AND ARRAY_LENGTH(dimensions) = 0
      AND period_start IS NOT NULL
  ),
  earnings AS (
    SELECT
      filing_id,
      entity_id,
      period_start,
      period_end,
      source,
      unit_key,
      MAX(IF(concept = 'EarningsPerShareBasic', value, NULL)) AS earnings_per_share,
      MAX(IF(concept = 'NetIncome', value, NULL)) AS net_income,
      MAX(IF(concept = 'NetIncomeAttributableToParent', value, NULL)) AS net_income_to_parent,
      MIN(
        IF(concept IN ('NetIncome', 'NetIncomeAttributableToParent'), unit, NULL)
      ) AS net_income_unit
    FROM (
      SELECT *
      FROM company_rows
      WHERE concept != 'WeightedAverageSharesBasic'
      QUALIFY unit = MIN(unit) OVER (
        PARTITION BY
          filing_id, entity_id, period_start, period_end, source, unit_key,
          concept = 'EarningsPerShareBasic'
      )
    )
    GROUP BY filing_id, entity_id, period_start, period_end, source, unit_key
  )
SELECT
  average.filing_id,
  LPAD(average.entity_id, 10, '0') AS cik,
  average.period_start,
  average.period_end,
  average.value AS shares,
  earnings.earnings_per_share,
  average.filed,
  average.accepted,
  average.source,
  average.unit_key,
  earnings.net_income,
  earnings.net_income_to_parent,
  earnings.net_income_unit
FROM company_rows AS average
LEFT JOIN earnings
  ON earnings.filing_id = average.filing_id
  AND earnings.entity_id = average.entity_id
  AND earnings.period_start = average.period_start
  AND earnings.period_end = average.period_end
  AND earnings.source = average.source
  AND earnings.unit_key = average.unit_key
WHERE average.concept = 'WeightedAverageSharesBasic';

-- Each total, with the classes of the same filing, entity, date, unit, and silver unit. A total is a
-- candidate of `SharesOutstanding` without dimensions. A class is a candidate of
-- `SharesOutstanding` of a class rule, with the one pair of the class.
CREATE OR REPLACE TEMP TABLE refresh_new_rows AS
WITH
  outstanding AS (
    SELECT *
    FROM refresh_share_rows
    WHERE concept = 'SharesOutstanding'
      AND quarters = 0
      AND period_start IS NULL
  ),
  classes AS (
    SELECT
      filing_id,
      entity_id,
      period_end,
      unit,
      source,
      unit_key,
      ARRAY_AGG(
        STRUCT(
          dimensions[OFFSET(0)].item.axis,
          dimensions[OFFSET(0)].item.member,
          value,
          IF(ARRAY_LENGTH(inputs) = 1, inputs[OFFSET(0)].item.concept_name, NULL) AS element
        )
        ORDER BY dimensions[OFFSET(0)].item.axis, dimensions[OFFSET(0)].item.member
      ) AS classes
    FROM outstanding
    WHERE ARRAY_LENGTH(dimensions) = 1
      AND STARTS_WITH(rule, 'core/share-total/class@')
    GROUP BY filing_id, entity_id, period_end, unit, source, unit_key
  )
SELECT
  total.filing_id,
  LPAD(total.entity_id, 10, '0') AS cik,
  total.period_end,
  total.value,
  total.rule,
  -- The element of the one filed fact that the total copies. Null for a total of two facts, such as the
  -- issued shares less the treasury shares.
  IF(ARRAY_LENGTH(total.inputs) = 1, total.inputs[OFFSET(0)].item.concept_name, NULL) AS element,
  ARRAY(
    SELECT dimension
    FROM UNNEST(total.inputs) AS input WITH OFFSET AS input_offset,
      UNNEST(input.item.dimensions) AS dimension WITH OFFSET AS dimension_offset
    ORDER BY input_offset, dimension_offset
  ) AS input_members,
  IFNULL(classes.classes, []) AS classes,
  total.filed,
  total.accepted,
  total.source,
  total.unit_key
FROM outstanding AS total
LEFT JOIN classes
  ON classes.filing_id = total.filing_id
  AND classes.entity_id = total.entity_id
  AND classes.period_end = total.period_end
  AND classes.unit = total.unit
  AND classes.source = total.source
  AND classes.unit_key = total.unit_key
WHERE ARRAY_LENGTH(total.dimensions) = 0;

-- The filed facts of the two tables that come from `as_is_facts`. One statement reads all of them, because each
-- read of silver bills. A fact without dimensions is a filed amount of the whole company: of a listed element, or
-- of a period and an element with a word of `filed_sum_words`. A fact with three or four dimensions is a share of
-- a concentration risk for one year.
CREATE OR REPLACE TEMP TABLE refresh_filed_facts AS
SELECT
  filing_id,
  LPAD(entity_id, 10, '0') AS cik,
  concept_family,
  concept_name,
  period_start,
  period_end,
  quarters,
  unit,
  dimensions,
  value_numeric,
  copy_rank,
  source,
  unit_key
FROM (
  SELECT *
  FROM `${silver}.as_is_facts_all_units`
  WHERE source = 'instance'
    AND unit_key IN UNNEST(instance_keys)
    AND REGEXP_REPLACE(_FILE_NAME, r'^gs://[^/]+/', '') IN UNNEST(insert_paths)
  UNION ALL
  SELECT *
  FROM `${silver}.as_is_facts_all_units`
  WHERE source = 'notes'
    AND unit_key IN UNNEST(notes_keys)
    AND REGEXP_REPLACE(_FILE_NAME, r'^gs://[^/]+/', '') IN UNNEST(insert_paths)
)
WHERE value_numeric IS NOT NULL
  AND (
    (
      ARRAY_LENGTH(dimensions) = 0
      AND (
        (concept_family = 'us-gaap' AND concept_name IN UNNEST(amount_elements))
        OR (
          concept_family IN ('us-gaap', filing_id)
          AND quarters BETWEEN 1 AND 4
          AND REGEXP_CONTAINS(LOWER(concept_name), ARRAY_TO_STRING(filed_sum_words, '|'))
        )
      )
    )
    OR (
      ARRAY_LENGTH(dimensions) IN (3, 4)
      AND concept_family = 'us-gaap'
      AND concept_name = 'ConcentrationRiskPercentage1'
      AND quarters = 4
    )
  );

-- Each filed amount of the whole company. A fact names its element without the year of the taxonomy. If an
-- element of the filer has the name of a US GAAP element, the US GAAP element counts. A rank above 0 is another
-- copy of the fact in the same filing.
CREATE OR REPLACE TEMP TABLE refresh_new_amounts AS
SELECT
  filing_id,
  cik,
  concept_name AS element,
  period_start,
  period_end,
  quarters,
  unit,
  value_numeric AS value,
  copy_rank,
  source,
  unit_key
FROM refresh_filed_facts
WHERE ARRAY_LENGTH(dimensions) = 0
QUALIFY RANK() OVER (
  PARTITION BY filing_id, cik, concept_name, period_start, period_end, quarters, unit, copy_rank, source, unit_key
  ORDER BY IF(concept_family = 'us-gaap', 0, 1)
) = 1;

-- Each share of a customer in the total revenue of the company for one year. A fourth axis makes the share a share
-- of a part, so such a fact stays out. The exception is the segment axis of a company in `segment_tag_companies`.
-- Silver sorts the dimensions of a fact by axis, and `BusinessSegments` comes first. So the three axes have fixed
-- places after it. A share with a segment also stays out if the filing holds a total share of the customer for the
-- year. So does a share with one of several segments. Each is then only a part of the total.
CREATE OR REPLACE TEMP TABLE refresh_new_customers AS
SELECT
  filing_id,
  cik,
  dimensions[SAFE_OFFSET(first_axis + 2)].item.member AS member,
  dimensions[SAFE_OFFSET(first_axis)].item.member AS benchmark,
  dimensions[SAFE_OFFSET(first_axis + 1)].item.member AS risk_type,
  period_start,
  period_end,
  value_numeric AS share,
  source,
  unit_key
FROM (
  SELECT
    *,
    IF(
      dimensions[SAFE_OFFSET(0)].item.axis = 'BusinessSegments'
        AND cik IN UNNEST(segment_tag_companies)
        AND period_end >= segment_tag_first_period_end,
      1,
      0
    ) AS first_axis
  FROM refresh_filed_facts
)
WHERE ARRAY_LENGTH(dimensions) = first_axis + 3
  AND copy_rank = 0
  AND value_numeric > 0
  AND value_numeric <= 1
  AND dimensions[SAFE_OFFSET(first_axis)].item.axis = 'ConcentrationRiskByBenchmark'
  AND dimensions[SAFE_OFFSET(first_axis)].item.member IN UNNEST(total_revenue_benchmarks)
  AND dimensions[SAFE_OFFSET(first_axis + 1)].item.axis = 'ConcentrationRiskByType'
  AND dimensions[SAFE_OFFSET(first_axis + 1)].item.member IN (
    'CustomerConcentrationRisk', 'GovernmentContractsConcentrationRisk'
  )
  AND dimensions[SAFE_OFFSET(first_axis + 2)].item.axis = 'MajorCustomers'
QUALIFY first_axis = 0
  OR COUNT(DISTINCT IF(first_axis = 0, 'total', dimensions[SAFE_OFFSET(0)].item.member)) OVER (
    PARTITION BY filing_id, cik, dimensions[SAFE_OFFSET(first_axis + 2)].item.member, period_end, source, unit_key
  ) = 1;

-- The first run finds no lock row. If first runs overlap, each can insert one.
INSERT INTO `${gold}.build_lock` (build_id, locked_at)
SELECT run_id, run_started_at
FROM UNNEST([1])
WHERE NOT EXISTS (SELECT 1 FROM `${gold}.build_lock`);

BEGIN
  BEGIN TRANSACTION;

  -- Each run updates every lock row, so BigQuery cancels one of two transactions that overlap.
  UPDATE `${gold}.build_lock`
  SET build_id = run_id, locked_at = run_started_at
  WHERE TRUE;
  IF @@row_count = 0 THEN
    RAISE USING MESSAGE = '[MissingBuildLock] The table build_lock holds no row';
  END IF;

  -- A run that committed after the snapshot changed the ledger. Set operations treat NULLs as equal.
  SET conflicts = (
    SELECT COUNT(*)
    FROM (
      (
        SELECT dataset, source, unit_kind, unit_key, execution_id, written_at, build_id, built_at
        FROM `${gold}.built_units`
        EXCEPT DISTINCT
        SELECT * FROM refresh_ledger
      )
      UNION ALL
      (
        SELECT * FROM refresh_ledger
        EXCEPT DISTINCT
        SELECT dataset, source, unit_kind, unit_key, execution_id, written_at, build_id, built_at
        FROM `${gold}.built_units`
      )
    )
  );
  IF conflicts > 0 THEN
    RAISE USING MESSAGE = FORMAT(
      '[UnexpectedLedgerChange] Another run changed the ledger built_units, Reason: \'%d units differ\'',
      conflicts
    );
  END IF;

  -- Replace the rows of each changed unit. A `DELETE` can bill the size of the whole table, so a run
  -- without a changed unit skips it.
  IF run_mode = 'full' OR changed_units > 0 THEN
    DELETE FROM `${gold}.mirror_share_totals` AS fact
    WHERE run_mode = 'full'
      OR EXISTS (
        SELECT 1
        FROM refresh_changed_units AS changed
        WHERE changed.dataset = 'candidates'
          AND changed.source = fact.source
          AND changed.unit_key = fact.unit_key
      );

    INSERT INTO `${gold}.mirror_share_totals` (
      filing_id, cik, period_end, value, rule, element, input_members, classes, filed, accepted, source,
      unit_key
    )
    SELECT
      filing_id, cik, period_end, value, rule, element, input_members, classes, filed, accepted, source,
      unit_key
    FROM refresh_new_rows;

    DELETE FROM `${gold}.mirror_share_counts` AS fact
    WHERE run_mode = 'full'
      OR EXISTS (
        SELECT 1
        FROM refresh_changed_units AS changed
        WHERE changed.dataset = 'candidates'
          AND changed.source = fact.source
          AND changed.unit_key = fact.unit_key
      );

    INSERT INTO `${gold}.mirror_share_counts` (
      filing_id, cik, concept, kind, measure, place, axis, member, period_start, period_end, value,
      rule, element, filed, accepted, source, unit_key
    )
    SELECT
      filing_id, cik, concept, kind, measure, place, axis, member, period_start, period_end, value,
      rule, element, filed, accepted, source, unit_key
    FROM refresh_new_counts;

    DELETE FROM `${gold}.mirror_average_shares` AS fact
    WHERE run_mode = 'full'
      OR EXISTS (
        SELECT 1
        FROM refresh_changed_units AS changed
        WHERE changed.dataset = 'candidates'
          AND changed.source = fact.source
          AND changed.unit_key = fact.unit_key
      );

    INSERT INTO `${gold}.mirror_average_shares` (
      filing_id, cik, period_start, period_end, shares, earnings_per_share, filed, accepted, source,
      unit_key, net_income, net_income_to_parent, net_income_unit
    )
    SELECT
      filing_id, cik, period_start, period_end, shares, earnings_per_share, filed, accepted, source,
      unit_key, net_income, net_income_to_parent, net_income_unit
    FROM refresh_new_averages;

    DELETE FROM `${gold}.mirror_filed_amounts` AS fact
    WHERE run_mode = 'full'
      OR EXISTS (
        SELECT 1
        FROM refresh_changed_units AS changed
        WHERE changed.dataset = 'as_is_facts'
          AND changed.source = fact.source
          AND changed.unit_key = fact.unit_key
      );

    INSERT INTO `${gold}.mirror_filed_amounts` (
      filing_id, cik, element, period_start, period_end, quarters, unit, value, copy_rank, source,
      unit_key
    )
    SELECT
      filing_id, cik, element, period_start, period_end, quarters, unit, value, copy_rank, source,
      unit_key
    FROM refresh_new_amounts;

    DELETE FROM `${gold}.mirror_customer_shares` AS fact
    WHERE run_mode = 'full'
      OR EXISTS (
        SELECT 1
        FROM refresh_changed_units AS changed
        WHERE changed.dataset = 'as_is_facts'
          AND changed.source = fact.source
          AND changed.unit_key = fact.unit_key
      );

    INSERT INTO `${gold}.mirror_customer_shares` (
      filing_id, cik, member, benchmark, risk_type, period_start, period_end, share, source, unit_key
    )
    SELECT
      filing_id, cik, member, benchmark, risk_type, period_start, period_end, share, source, unit_key
    FROM refresh_new_customers;
  END IF;

  DELETE FROM `${gold}.built_units` AS ledger
  WHERE run_mode = 'full'
    OR EXISTS (
      SELECT 1
      FROM refresh_delete_set AS gone
      WHERE gone.dataset = ledger.dataset
        AND gone.source IS NOT DISTINCT FROM ledger.source
        AND gone.unit_kind = ledger.unit_kind
        AND gone.unit_key = ledger.unit_key
        AND gone.execution_id IS NOT DISTINCT FROM ledger.execution_id
        AND gone.written_at = ledger.written_at
    );

  INSERT INTO `${gold}.built_units` (
    dataset, source, unit_kind, unit_key, execution_id, written_at, build_id, built_at
  )
  SELECT dataset, source, unit_kind, unit_key, execution_id, written_at, run_id, CURRENT_TIMESTAMP()
  FROM refresh_insert_set;

  INSERT INTO `${gold}.build_runs` (build_id, mode, started_at, inserted_units, deleted_units, as_of)
  SELECT
    run_id,
    run_mode,
    run_started_at,
    (SELECT COUNT(*) FROM refresh_insert_set),
    (SELECT COUNT(*) FROM refresh_delete_set),
    run_as_of;

  COMMIT TRANSACTION;
EXCEPTION WHEN ERROR THEN
  -- A failed `COMMIT` can end the transaction, and the `ROLLBACK` then fails. The script keeps the
  -- first error and raises it.
  SET failure = @@error.message;
  BEGIN
    ROLLBACK TRANSACTION;
  EXCEPTION WHEN ERROR THEN
    SET failure = failure;
  END;
  RAISE USING MESSAGE = failure;
END;
