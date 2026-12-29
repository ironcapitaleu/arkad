-- Table: line_facts. Inputs: gold.statement_lines, gold.mirror_filed_amounts. Tickets: STA-1015, STA-1077, STA-1078, STA-1143.
-- One row per filed fact behind a value of a line that `statement_lines` gives `sources`: per CIK, block, period end, concept, and fact. A fact counts, or the value leaves it out for a `reason`.
-- `gold/design/daily_build.md`, "Facts of a Line", gives the rules.
WITH
  -- One copy of each filed amount. A filing in an instance unit and in a Notes unit has it twice, and the
  -- instance wins.
  amounts AS (
    SELECT cik, filing_id, element, period_start, period_end, quarters, unit, value, copy_rank
    FROM `${gold}.mirror_filed_amounts`
    QUALIFY ROW_NUMBER() OVER (
      PARTITION BY cik, filing_id, element, period_end, quarters, unit, copy_rank
      ORDER BY source, unit_key DESC
    ) = 1
  ),
  -- The elements that a value can leave out. The lists of the operating cash flow and the capital expenditures
  -- leave out the filed total. Each other list holds every element that can give the line, with one exception. The
  -- list of the cash leaves out the elements with restricted cash, because most filers use them only in the cash
  -- flow statement. A line without a list, such as `GrossProfit` or `Assets`, has only one element.
  left_out_elements AS (
    SELECT 'OperatingCashFlow' AS concept, element
    FROM UNNEST([
      'CashProvidedByUsedInOperatingActivitiesDiscontinuedOperations',
      'NetCashProvidedByUsedInDiscontinuedOperations',
      'NetCashProvidedByUsedInOperatingActivitiesContinuingOperations'
    ]) AS element
    UNION ALL
    SELECT 'CapitalExpenditures' AS concept, element
    FROM UNNEST([
      'PaymentForAcquisitionCryptoAsset',
      'PaymentsForDelayedTaxExemptExchange',
      'PaymentsForSoftware',
      'PaymentsToAcquireEquipmentOnLease',
      'PaymentsToAcquireIntangibleAssets',
      'PaymentsToAcquireMineralRights',
      'PaymentsToAcquireOtherProductiveAssets',
      'PaymentsToAcquirePropertyPlantAndEquipment',
      'PaymentsToAcquireSoftware',
      'PaymentsToDevelopSoftware'
    ]) AS element
    UNION ALL
    SELECT 'Revenue' AS concept, element
    FROM UNNEST([
      'ElectricUtilityRevenue',
      'InterestIncomeExpenseNet',
      'NoninterestIncome',
      'OilAndGasRevenue',
      'RegulatedAndUnregulatedOperatingRevenue',
      'RegulatedOperatingRevenue',
      'RevenueFromContractWithCustomerExcludingAssessedTax',
      'RevenueFromContractWithCustomerIncludingAssessedTax',
      'Revenues',
      'RevenuesNetOfInterestExpense',
      'SalesRevenueGoodsNet',
      'SalesRevenueNet',
      'SalesRevenueServicesNet',
      'UtilityRevenue'
    ]) AS element
    UNION ALL
    SELECT 'CostOfRevenue' AS concept, element
    FROM UNNEST([
      'CostOfGoodsAndServicesSold',
      'CostOfRevenue'
    ]) AS element
    UNION ALL
    SELECT 'ResearchDevelopment' AS concept, element
    FROM UNNEST([
      'ResearchAndDevelopmentExpense',
      'ResearchAndDevelopmentExpenseExcludingAcquiredInProcessCost'
    ]) AS element
    UNION ALL
    SELECT 'PretaxIncome' AS concept, element
    FROM UNNEST([
      'IncomeLossFromContinuingOperationsBeforeIncomeTaxesDomestic',
      'IncomeLossFromContinuingOperationsBeforeIncomeTaxesExtraordinaryItemsNoncontrollingInterest',
      'IncomeLossFromContinuingOperationsBeforeIncomeTaxesMinorityInterestAndIncomeLossFromEquityMethodInvestments'
    ]) AS element
    UNION ALL
    SELECT 'NetIncome' AS concept, element
    FROM UNNEST([
      'NetIncomeLoss',
      'ProfitLoss'
    ]) AS element
    UNION ALL
    SELECT 'CashAndEquivalents' AS concept, element
    FROM UNNEST([
      'Cash',
      'CashAndCashEquivalentsAtCarryingValue',
      'CashAndDueFromBanks',
      'InterestBearingDepositsInBanks'
    ]) AS element
    UNION ALL
    SELECT 'ShortTermInvestments' AS concept, element
    FROM UNNEST([
      'MarketableSecuritiesCurrent',
      'ShortTermInvestments'
    ]) AS element
    UNION ALL
    SELECT 'Equity' AS concept, element
    FROM UNNEST([
      'StockholdersEquity',
      'StockholdersEquityIncludingPortionAttributableToNoncontrollingInterest'
    ]) AS element
    UNION ALL
    SELECT 'DividendsPaid' AS concept, element
    FROM UNNEST([
      'PaymentsOfDividends',
      'PaymentsOfDividendsCommonStock',
      'PaymentsOfDividendsPreferredStockAndPreferenceStock',
      'PaymentsOfOrdinaryDividends'
    ]) AS element
    UNION ALL
    SELECT 'ShareRepurchases' AS concept, element
    FROM UNNEST([
      'PaymentsForRepurchaseOfCommonStock',
      'PaymentsForRepurchaseOfEquity',
      'TreasuryStockValueAcquiredCostMethod'
    ]) AS element
    UNION ALL
    SELECT 'InterestExpense' AS concept, element
    FROM UNNEST([
      'InterestExpense',
      'InterestExpenseDebt',
      'InterestExpenseNonoperating',
      'InterestExpenseOperating'
    ]) AS element
    UNION ALL
    SELECT 'LongTermDebtIncludingCurrentMaturities' AS concept, element
    FROM UNNEST([
      'LongTermDebt',
      'LongTermDebtAndCapitalLeaseObligationsIncludingCurrentMaturities'
    ]) AS element
    UNION ALL
    SELECT 'DebtDueInYearOne' AS concept, element
    FROM UNNEST([
      'LongTermDebtMaturitiesRepaymentsOfPrincipalInNextRollingTwelveMonths',
      'LongTermDebtMaturitiesRepaymentsOfPrincipalInNextTwelveMonths'
    ]) AS element
    UNION ALL
    SELECT 'DebtDueInYearTwo' AS concept, element
    FROM UNNEST([
      'LongTermDebtMaturitiesRepaymentsOfPrincipalInRollingYearTwo',
      'LongTermDebtMaturitiesRepaymentsOfPrincipalInYearTwo'
    ]) AS element
    UNION ALL
    SELECT 'DebtDueInYearThree' AS concept, element
    FROM UNNEST([
      'LongTermDebtMaturitiesRepaymentsOfPrincipalInRollingYearThree',
      'LongTermDebtMaturitiesRepaymentsOfPrincipalInYearThree'
    ]) AS element
    UNION ALL
    SELECT 'DebtDueInYearFour' AS concept, element
    FROM UNNEST([
      'LongTermDebtMaturitiesRepaymentsOfPrincipalInRollingYearFour',
      'LongTermDebtMaturitiesRepaymentsOfPrincipalInYearFour'
    ]) AS element
    UNION ALL
    SELECT 'DebtDueInYearFive' AS concept, element
    FROM UNNEST([
      'LongTermDebtMaturitiesRepaymentsOfPrincipalInRollingYearFive',
      'LongTermDebtMaturitiesRepaymentsOfPrincipalInYearFive'
    ]) AS element
    UNION ALL
    SELECT 'DebtDueAfterYearFive' AS concept, element
    FROM UNNEST([
      'LongTermDebtMaturitiesRepaymentsOfPrincipalAfterYearFive',
      'LongTermDebtMaturitiesRepaymentsOfPrincipalInRollingAfterYearFive'
    ]) AS element
  ),
  -- Each input with its sign. A quarter that gold derives subtracts the inputs of its second source. A
  -- fourth quarter that silver derives lists the inputs of the year, then of the nine months. The rule of
  -- the cash roll-up subtracts each flow from the change in cash. The rule of the gross profit gives the
  -- cost of revenue as the revenue less the gross profit, and it gives the revenue as a sum. The rule of the
  -- balance sheet gives the liabilities or the equity as the total less the other lines. A rule of the kind
  -- `reversed-sign` counts the filed amount with the other sign.
  inputs AS (
    SELECT
      line.cik,
      line.block,
      line.period_end,
      line.concept,
      companies.currency,
      line.value AS line_value,
      source.rule,
      source.concept AS source_concept,
      source.year_to_date_difference,
      source.sign
        * IF(
          input.quarters = 3 AND EXISTS (SELECT 1 FROM UNNEST(source.inputs) AS other WHERE other.quarters = 4),
          -1,
          1
        ) AS period_sign,
      CASE
        WHEN source.rule = 'core/roll-up/net-change-in-cash@1'
          AND input.element NOT LIKE 'Cash%PeriodIncreaseDecrease%' THEN -1
        WHEN source.rule = 'core/roll-up/gross-profit@1'
          AND source.concept = 'CostOfRevenue'
          AND input.element = 'GrossProfit' THEN -1
        WHEN source.rule = 'core/roll-up/liabilities-and-equity@1'
          AND input.element != 'LiabilitiesAndStockholdersEquity' THEN -1
        -- The filed amount has the wrong sign, so it counts with the other one.
        WHEN source.rule LIKE '%/reversed-sign/%' THEN -1
        ELSE 1
      END AS element_sign,
      input.filing_id,
      input.element,
      input.period_end AS fact_period_end,
      input.quarters,
      input.copy_rank
    FROM `${gold}.statement_lines` AS line
    JOIN `${gold}.companies` AS companies ON companies.cik = line.cik
    CROSS JOIN UNNEST(line.sources) AS source
    CROSS JOIN UNNEST(source.inputs) AS input
  ),
  signed_inputs AS (
    -- Each input with its amount. `sum_as_filed` adds the amounts up with their signs. A filer can also file a
    -- purchase as a negative amount. `sum_of_sizes` adds the capital expenditures up without the signs of
    -- the amounts. It keeps the sign of the period.
    SELECT
      inputs.*,
      amounts.period_start AS fact_period_start,
      amounts.value,
      COUNTIF(amounts.value IS NULL) OVER line AS missing_amounts,
      SUM(inputs.period_sign * inputs.element_sign * amounts.value) OVER line AS sum_as_filed,
      IF(
        inputs.concept = 'CapitalExpenditures',
        SUM(inputs.period_sign * ABS(amounts.value)) OVER line,
        NULL
      ) AS sum_of_sizes
    FROM inputs
    LEFT JOIN amounts
      ON amounts.cik = inputs.cik
      AND amounts.filing_id = inputs.filing_id
      AND amounts.element = inputs.element
      AND amounts.period_end = inputs.fact_period_end
      AND amounts.quarters = inputs.quarters
      AND amounts.copy_rank = inputs.copy_rank
      AND amounts.unit = inputs.currency
    WINDOW line AS (PARTITION BY inputs.cik, inputs.block, inputs.period_end, inputs.concept)
  ),
  counted AS (
    -- Each filed fact that counts. If a fact has no amount, or the facts of a value do not add up to it,
    -- the value gets no row, so the counted facts of a value always add up to it.
    SELECT
      * EXCEPT (missing_amounts, sum_as_filed, sum_of_sizes),
      period_sign * IF(sum_as_filed = line_value OR value >= 0, element_sign, -1) AS sign
    FROM signed_inputs
    WHERE missing_amounts = 0 AND (sum_as_filed = line_value OR IFNULL(sum_of_sizes = line_value, FALSE))
  ),
  -- The filed periods behind a value, with the elements that count in each.
  counted_periods AS (
    SELECT
      cik, block, period_end, concept, source_concept, currency, filing_id, fact_period_end, quarters,
      period_sign,
      ANY_VALUE(rule) AS rule,
      ANY_VALUE(year_to_date_difference) AS year_to_date_difference,
      ARRAY_AGG(element) AS elements
    FROM counted
    GROUP BY cik, block, period_end, concept, source_concept, currency, filing_id, fact_period_end, quarters,
      period_sign
  ),
  left_out AS (
    -- The other facts of the same filing and period. `sign` is the sign that the fact would have.
    SELECT
      period.cik,
      period.block,
      period.period_end,
      period.concept,
      period.rule,
      period.year_to_date_difference,
      period.period_sign AS sign,
      CASE
        WHEN amounts.value = 0 THEN 'zero'
        WHEN period.source_concept NOT IN ('OperatingCashFlow', 'CapitalExpenditures')
          THEN 'other_element_counts'
        WHEN amounts.element = 'NetCashProvidedByUsedInDiscontinuedOperations' THEN 'covers_other_flows'
        WHEN 'NetCashProvidedByUsedInOperatingActivities' IN UNNEST(period.elements)
          THEN 'part_of_counted_fact'
        -- If the continuing operations count without the discontinued operations, the filing proves that they hold them.
        WHEN 'NetCashProvidedByUsedInOperatingActivitiesContinuingOperations' IN UNNEST(period.elements)
          THEN 'part_of_counted_fact'
        -- Next to another counted element, this element is one line of a filed sum, not the filed total.
        WHEN 'PaymentsToAcquireProductiveAssets' IN UNNEST(period.elements)
          AND ARRAY_LENGTH(period.elements) = 1 THEN 'part_of_counted_fact'
        WHEN amounts.element IN UNNEST([
          'PaymentForAcquisitionCryptoAsset',
          'PaymentsToAcquireIntangibleAssets'
        ]) THEN 'not_capital_expenditure'
        -- The payments for software already hold these two.
        WHEN 'PaymentsForSoftware' IN UNNEST(period.elements) AND amounts.element IN UNNEST([
          'PaymentsToDevelopSoftware',
          'PaymentsToAcquireSoftware'
        ]) THEN 'part_of_counted_fact'
        -- Only a filed sum leaves out any other line. The amounts do not prove that a counted fact holds it.
        WHEN period.concept = 'CapitalExpenditures' THEN 'other_element_counts'
        ELSE 'part_of_operating_cash_flow'
      END AS reason,
      amounts.element,
      amounts.value,
      amounts.period_start AS fact_period_start,
      amounts.period_end AS fact_period_end,
      amounts.filing_id
    FROM counted_periods AS period
    JOIN amounts
      ON amounts.cik = period.cik
      AND amounts.filing_id = period.filing_id
      AND amounts.period_end = period.fact_period_end
      AND amounts.quarters = period.quarters
      AND amounts.unit = period.currency
      AND amounts.copy_rank = 0
    JOIN left_out_elements
      ON left_out_elements.concept = period.source_concept
      AND left_out_elements.element = amounts.element
    WHERE amounts.element NOT IN UNNEST(period.elements)
  )
SELECT
  cik, block, period_end, concept, rule, year_to_date_difference, sign, CAST(NULL AS STRING) AS reason,
  element, value, fact_period_start, fact_period_end, filing_id
FROM counted
UNION ALL
SELECT
  cik, block, period_end, concept, rule, year_to_date_difference, sign, reason, element, value,
  fact_period_start, fact_period_end, filing_id
FROM left_out
