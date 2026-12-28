# Checks the BigQuery dataset `silver`, its external tables, its views, and the roles on it. The mock
# provider needs no credentials: run `tofu init -backend=false` and `tofu test` in `deploy/tofu/`.

mock_provider "google" {
  mock_resource "google_iam_workload_identity_pool" {
    defaults = {
      name = "projects/123/locations/global/workloadIdentityPools/github"
    }
  }

  mock_resource "google_service_account" {
    defaults = {
      name   = "projects/arkad-dev-516509/serviceAccounts/sa@arkad-dev-516509.iam.gserviceaccount.com"
      member = "serviceAccount:sa@arkad-dev-516509.iam.gserviceaccount.com"
    }
  }
}

variables {
  environment            = "development"
  project_id             = "arkad-dev-516509"
  region                 = "europe-west6"
  github_repository      = "ironcapitaleu/arkad"
  github_repository_id   = "851844471"
  planner_principal_set  = "attribute.repository/ironcapitaleu/arkad"
  deployer_principal_set = "attribute.ref/refs/heads/main"
  agent_members          = []
  sec_user_agent         = "Example Org ops@example.com"
  images = {
    backfill      = "europe-west6-docker.pkg.dev/arkad-dev-516509/arkad/backfill@sha256:1111111111111111111111111111111111111111111111111111111111111111"
    daily-filings = "europe-west6-docker.pkg.dev/arkad-dev-516509/arkad/daily-filings@sha256:2222222222222222222222222222222222222222222222222222222222222222"
    transform     = "europe-west6-docker.pkg.dev/arkad-dev-516509/arkad/transform@sha256:3333333333333333333333333333333333333333333333333333333333333333"
    series        = "europe-west6-docker.pkg.dev/arkad-dev-516509/arkad/series@sha256:4444444444444444444444444444444444444444444444444444444444444444"
    gold-export   = "europe-west6-docker.pkg.dev/arkad-dev-516509/arkad/gold-export@sha256:5555555555555555555555555555555555555555555555555555555555555555"
    api           = "europe-west6-docker.pkg.dev/arkad-dev-516509/arkad/api@sha256:6666666666666666666666666666666666666666666666666666666666666666"
  }

  supabase_project_ref      = "abcdefghijklmnopqrst"
  plan_limits               = "{\"login\":{\"daily_limit\":40,\"minute_limit\":4},\"plans\":{\"free\":{},\"screener_pro\":{},\"api_developer\":{},\"api_business\":{}}}"
  api_key_environment       = "test"
  api_internal_docs_enabled = true
  site_url                  = "https://arkadic.dev"
  api_max_instances         = 2
  api_public_url            = ""
}

run "should_place_the_dataset_in_the_region_for_silver" {
  command = plan

  assert {
    condition     = "${google_bigquery_dataset.silver.dataset_id} ${google_bigquery_dataset.silver.location}" == "silver europe-west6"
    error_message = "Got '${google_bigquery_dataset.silver.dataset_id} ${google_bigquery_dataset.silver.location}'."
  }
}

run "should_create_an_external_table_for_every_silver_dataset" {
  command = plan

  assert {
    condition     = jsonencode(sort(distinct([for table in google_bigquery_table.silver_all_units : table.external_data_configuration[0].hive_partitioning_options[0].source_uri_prefix]))) == jsonencode(["gs://arkad-dev-516509-datasets/as_is_facts/{source:STRING}/{unit_key:STRING}", "gs://arkad-dev-516509-datasets/candidates/{source:STRING}/{unit_key:STRING}", "gs://arkad-dev-516509-datasets/filing_templates/{source:STRING}/{unit_key:STRING}", "gs://arkad-dev-516509-datasets/filings/{source:STRING}/{unit_key:STRING}", "gs://arkad-dev-516509-datasets/findings/{source:STRING}/{unit_key:STRING}", "gs://arkad-dev-516509-datasets/findings/{unit_key:STRING}", "gs://arkad-dev-516509-datasets/member_labels/{source:STRING}/{unit_key:STRING}", "gs://arkad-dev-516509-datasets/segment_axes/{unit_key:STRING}", "gs://arkad-dev-516509-datasets/standardized_facts/{unit_key:STRING}", "gs://arkad-dev-516509-datasets/taxonomy_elements/{unit_key:STRING}", "gs://arkad-dev-516509-datasets/unit_manifests/{execution:STRING}"])
    error_message = "Got '${jsonencode([for table in google_bigquery_table.silver_all_units : table.external_data_configuration[0].hive_partitioning_options[0].source_uri_prefix])}'."
  }
}

run "should_split_the_files_by_the_source_folder_for_findings" {
  command = plan

  assert {
    condition     = jsonencode([for key in ["findings_all_units_by_source", "findings_all_units_of_series"] : google_bigquery_table.silver_all_units[key].external_data_configuration[0].source_uris]) == jsonencode([["gs://arkad-dev-516509-datasets/findings/source=*"], ["gs://arkad-dev-516509-datasets/findings/unit_key=*"]])
    error_message = "Got '${jsonencode([for key in ["findings_all_units_by_source", "findings_all_units_of_series"] : google_bigquery_table.silver_all_units[key].external_data_configuration[0].source_uris])}'."
  }
}

run "should_read_parquet_with_lists_and_big_decimals_for_every_external_table" {
  command = plan

  assert {
    condition     = alltrue([for table in google_bigquery_table.silver_all_units : table.external_data_configuration[0].source_format == "PARQUET" && table.external_data_configuration[0].autodetect == false && table.external_data_configuration[0].parquet_options[0].enable_list_inference && table.external_data_configuration[0].decimal_target_types == toset(["BIGNUMERIC"]) && table.external_data_configuration[0].hive_partitioning_options[0].mode == "CUSTOM"])
    error_message = "Got '${jsonencode([for table in google_bigquery_table.silver_all_units : [table.external_data_configuration[0].source_format, table.external_data_configuration[0].autodetect, table.external_data_configuration[0].decimal_target_types]])}'."
  }
}

# The writer checks in one schema snapshot per schema version of a dataset. A new column in the
# newest snapshot must reach `bigquery/`. The test compares the top-level column names, not the types.
run "should_name_the_columns_of_the_schema_snapshot_for_every_external_table" {
  command = plan

  assert {
    condition = alltrue([for dataset, row in {
      as_is_facts        = "as_is_fact_row"
      filings            = "filing_row"
      candidates         = "candidate_row"
      standardized_facts = "standardized_fact_row"
      findings           = "finding_row"
      member_labels      = "member_label_row"
      filing_templates   = "filing_template_row"
      segment_axes       = "segment_axis_row"
      taxonomy_elements  = "taxonomy_element_row"
      unit_manifests     = "unit_manifest_row"
      } : jsonencode([for field in jsondecode(file("${path.module}/bigquery/${dataset}.json")) : field.name]) == jsonencode(flatten(regexall("(?m)^([a-z0-9_]+):", file("${path.module}/../../sec/src/lib/datasets/implementations/${row}/schema_v${max([for snapshot in fileset("${path.module}/../../sec/src/lib/datasets/implementations/${row}", "schema_v*.txt") : tonumber(regex("[0-9]+", snapshot))]...)}.txt"))))
    ])
    error_message = "A file of `bigquery/` names other columns than the schema snapshot of its dataset."
  }
}

# The writer names each list element `item`, and BigQuery reads it as a field of each element. A
# list column without that field reads every value as NULL. The check covers the list columns of
# the top level and of the element of a list, such as `inputs.item.dimensions`. It does not reach a
# deeper list.
run "should_hold_one_field_named_item_for_every_list_column" {
  command = plan

  assert {
    condition = alltrue(flatten([for table in google_bigquery_table.silver_all_units : [
      for field in flatten([for column in jsondecode(table.external_data_configuration[0].schema) : concat([column], try(column.fields[0].fields, []))]) :
      length(try(field.fields, [])) == 1 && try(field.fields[0].name, "") == "item" if field.mode == "REPEATED"
    ]]))
    error_message = "Got '${jsonencode(flatten([for key, table in google_bigquery_table.silver_all_units : [
      for field in flatten([for column in jsondecode(table.external_data_configuration[0].schema) : concat([column], try(column.fields[0].fields, []))]) :
      "${key}.${field.name}: ${jsonencode([for inner in try(field.fields, []) : inner.name])}" if field.mode == "REPEATED"
    ]]))}'."
  }
}

# A column with the name of a folder key of its own path would clash with the column that the
# folder adds.
run "should_name_no_column_after_a_folder_key_for_every_external_table" {
  command = plan

  assert {
    condition     = alltrue([for table in google_bigquery_table.silver_all_units : length(setintersection([for field in jsondecode(table.external_data_configuration[0].schema) : field.name], flatten(regexall("\\{([a-z_]+):", table.external_data_configuration[0].hive_partitioning_options[0].source_uri_prefix)))) == 0])
    error_message = "Got '${jsonencode({ for key, table in google_bigquery_table.silver_all_units : key => setintersection([for field in jsondecode(table.external_data_configuration[0].schema) : field.name], flatten(regexall("\\{([a-z_]+):", table.external_data_configuration[0].hive_partitioning_options[0].source_uri_prefix))) })}'."
  }
}

run "should_create_a_view_for_every_silver_dataset" {
  command = plan

  assert {
    condition     = jsonencode(sort(concat(keys(google_bigquery_table.silver_current_units), [google_bigquery_table.silver_current_unit_manifests.table_id]))) == jsonencode(["as_is_facts", "candidates", "filing_templates", "filings", "findings", "member_labels", "segment_axes", "standardized_facts", "taxonomy_elements", "unit_manifests"])
    error_message = "Got '${jsonencode(concat(keys(google_bigquery_table.silver_current_units), [google_bigquery_table.silver_current_unit_manifests.table_id]))}'."
  }
}

run "should_read_only_the_files_of_the_current_units_for_the_view_filings" {
  command = plan

  assert {
    condition     = google_bigquery_table.silver_current_units["filings"].view[0].query == "-- The rows of `filings` in the files of its current units.\nSELECT *\nFROM `arkad-dev-516509.silver.filings_all_units`\nWHERE _FILE_NAME IN (\n  SELECT CONCAT('gs://arkad-dev-516509-datasets/', file.item.path)\n  FROM `arkad-dev-516509.silver.unit_manifests`, UNNEST(files) AS file\n  WHERE dataset = 'filings'\n)\n"
    error_message = "Got '${google_bigquery_table.silver_current_units["filings"].view[0].query}'."
  }
}

run "should_join_both_tables_with_a_null_source_for_series_rows_for_the_view_findings" {
  command = plan

  assert {
    condition     = google_bigquery_table.silver_current_units["findings"].view[0].query == "-- The rows of `findings` in the files of its current units.\nSELECT * EXCEPT (source, unit_key), source, unit_key\nFROM `arkad-dev-516509.silver.findings_all_units_by_source`\nWHERE _FILE_NAME IN (\n  SELECT CONCAT('gs://arkad-dev-516509-datasets/', file.item.path)\n  FROM `arkad-dev-516509.silver.unit_manifests`, UNNEST(files) AS file\n  WHERE dataset = 'findings'\n)\nUNION ALL\nSELECT * EXCEPT (unit_key), CAST(NULL AS STRING) AS source, unit_key\nFROM `arkad-dev-516509.silver.findings_all_units_of_series`\nWHERE _FILE_NAME IN (\n  SELECT CONCAT('gs://arkad-dev-516509-datasets/', file.item.path)\n  FROM `arkad-dev-516509.silver.unit_manifests`, UNNEST(files) AS file\n  WHERE dataset = 'findings'\n)\n"
    error_message = "Got '${google_bigquery_table.silver_current_units["findings"].view[0].query}'."
  }
}

run "should_read_the_external_table_of_unit_manifests_for_the_view_unit_manifests" {
  command = plan

  assert {
    condition     = strcontains(google_bigquery_table.silver_current_unit_manifests.view[0].query, "FROM `arkad-dev-516509.silver.unit_manifests_all_units`")
    error_message = "Got '${google_bigquery_table.silver_current_unit_manifests.view[0].query}'."
  }
}

run "should_read_the_current_values_with_dimensions_of_standardized_facts_for_the_view_segments" {
  command = plan

  assert {
    condition     = "${google_bigquery_table.silver_segments.table_id}\n${google_bigquery_table.silver_segments.view[0].query}" == "segments\n-- One row per segment value of `standardized_facts` and per pair of its dimensions. The current\n-- row of a key follows `silver_layer.md`, \"`standardized_facts`\".\nWITH current_values AS (\n  SELECT *\n  FROM `arkad-dev-516509.silver.standardized_facts`\n  WHERE ARRAY_LENGTH(dimensions) > 0\n  QUALIFY ROW_NUMBER() OVER (\n    PARTITION BY entity_scheme, entity_id, concept, period_end, quarters, unit,\n      TO_JSON_STRING(dimensions), IF(quarters = 0, period_start, NULL)\n    ORDER BY computed_at DESC, loaded_at DESC\n  ) = 1\n)\nSELECT\n  entity_scheme, entity_id, concept, period_start, period_end, quarters,\n  pair.item.axis AS axis, pair.item.member AS member, dimensions,\n  unit, value, confidence, rule, restated, scope\nFROM current_values, UNNEST(dimensions) AS pair\nWHERE change != 'removed'\n"
    error_message = "Got '${google_bigquery_table.silver_segments.table_id}\n${google_bigquery_table.silver_segments.view[0].query}'."
  }
}

run "should_read_the_lines_from_revenue_to_earnings_per_share_for_the_view_income_statements" {
  command = plan

  assert {
    condition     = "${google_bigquery_table.silver_statements["income_statements"].table_id}\n${google_bigquery_table.silver_statements["income_statements"].view[0].query}" == "income_statements\n-- The income statement: one row per entity, fiscal year, and currency, with one column per\n-- consolidated line. A fiscal year ends on each `period_end` where `Revenue` or `NetIncome` has\n-- a value with `quarters` 4, unless a quarterly report of the entity and no annual report ends on\n-- that date. The current row of a key follows `silver_layer.md`, \"`standardized_facts`\".\nWITH current_values AS (\n  SELECT *\n  FROM `arkad-dev-516509.silver.standardized_facts`\n  WHERE ARRAY_LENGTH(dimensions) = 0 AND quarters IN (0, 4)\n  QUALIFY ROW_NUMBER() OVER (\n    PARTITION BY entity_scheme, entity_id, concept, period_end, quarters, unit,\n      IF(quarters = 0, period_start, NULL)\n    ORDER BY computed_at DESC, loaded_at DESC\n  ) = 1\n),\nconsolidated_values AS (\n  SELECT entity_scheme, entity_id, concept, period_start, period_end, quarters, unit, value, scope\n  FROM current_values\n  WHERE change != 'removed'\n),\nreport_ends AS (\n  SELECT entity_scheme, entity_id, period_of_report,\n    LOGICAL_OR(form IN ('10-Q', '10-Q/A', '10-QT', '10-QT/A')) AS has_quarterly_report,\n    LOGICAL_OR(form IN ('10-K', '10-K/A', '10-KT', '10-KT/A', '20-F', '20-F/A', '40-F', '40-F/A'))\n      AS has_annual_report\n  FROM `arkad-dev-516509.silver.filings`\n  GROUP BY entity_scheme, entity_id, period_of_report\n),\nfiscal_years AS (\n  SELECT DISTINCT flow.entity_scheme, flow.entity_id, flow.period_end AS fiscal_year_end,\n    flow.unit AS currency\n  FROM consolidated_values AS flow\n  LEFT JOIN report_ends\n    ON report_ends.entity_scheme = flow.entity_scheme\n    AND report_ends.entity_id = flow.entity_id\n    AND report_ends.period_of_report = flow.period_end\n  WHERE flow.concept IN ('Revenue', 'NetIncome') AND flow.quarters = 4\n    AND NOT (IFNULL(report_ends.has_quarterly_report, FALSE)\n      AND NOT IFNULL(report_ends.has_annual_report, FALSE))\n)\nSELECT\n  fiscal_years.entity_scheme, fiscal_years.entity_id, fiscal_year_end, currency,\n  MAX(IF(concept = 'Revenue' AND quarters = 4 AND unit = currency, value, NULL)) AS revenue,\n  MAX(IF(concept = 'CostOfRevenue' AND quarters = 4 AND unit = currency, value, NULL)) AS cost_of_revenue,\n  MAX(IF(concept = 'GrossProfit' AND quarters = 4 AND unit = currency, value, NULL)) AS gross_profit,\n  MAX(IF(concept = 'OperatingExpenses' AND quarters = 4 AND unit = currency, value, NULL)) AS operating_expenses,\n  MAX(IF(concept = 'SellingGeneralAdmin' AND quarters = 4 AND unit = currency, value, NULL)) AS selling_general_admin,\n  MAX(IF(concept = 'ResearchDevelopment' AND quarters = 4 AND unit = currency, value, NULL)) AS research_development,\n  MAX(IF(concept = 'OperatingIncome' AND quarters = 4 AND unit = currency, value, NULL)) AS operating_income,\n  MAX(IF(concept = 'InterestExpense' AND quarters = 4 AND unit = currency, value, NULL)) AS interest_expense,\n  MAX(IF(concept = 'PretaxIncome' AND quarters = 4 AND unit = currency, value, NULL)) AS pretax_income,\n  MAX(IF(concept = 'IncomeTaxExpense' AND quarters = 4 AND unit = currency, value, NULL)) AS income_tax_expense,\n  MAX(IF(concept = 'NetIncome' AND quarters = 4 AND unit = currency, value, NULL)) AS net_income,\n  MAX(IF(concept = 'NetIncomeAttributableToParent' AND quarters = 4 AND unit = currency, value, NULL)) AS net_income_attributable_to_parent,\n  MAX(IF(concept = 'NetIncomeAttributableToNoncontrollingInterest' AND quarters = 4 AND unit = currency, value, NULL)) AS net_income_attributable_to_noncontrolling_interest,\n  MAX(IF(concept = 'OtherComprehensiveIncome' AND quarters = 4 AND unit = currency, value, NULL)) AS other_comprehensive_income,\n  MAX(IF(concept = 'ComprehensiveIncome' AND quarters = 4 AND unit = currency, value, NULL)) AS comprehensive_income,\n  MAX(IF(concept = 'EarningsPerShareBasic' AND quarters = 4 AND unit = CONCAT(currency, '/shares'), value, NULL)) AS earnings_per_share_basic,\n  MAX(IF(concept = 'EarningsPerShareDiluted' AND quarters = 4 AND unit = CONCAT(currency, '/shares'), value, NULL)) AS earnings_per_share_diluted\nFROM fiscal_years\nLEFT JOIN consolidated_values\n  ON consolidated_values.entity_scheme = fiscal_years.entity_scheme\n  AND consolidated_values.entity_id = fiscal_years.entity_id\n  AND consolidated_values.period_end = fiscal_years.fiscal_year_end\nGROUP BY fiscal_years.entity_scheme, fiscal_years.entity_id, fiscal_year_end, currency\n"
    error_message = "Got '${google_bigquery_table.silver_statements["income_statements"].table_id}\n${google_bigquery_table.silver_statements["income_statements"].view[0].query}'."
  }
}

run "should_read_the_balances_at_the_fiscal_year_end_for_the_view_balance_sheets" {
  command = plan

  assert {
    condition     = "${google_bigquery_table.silver_statements["balance_sheets"].table_id}\n${google_bigquery_table.silver_statements["balance_sheets"].view[0].query}" == "balance_sheets\n-- The balance sheet: one row per entity, fiscal year, and currency, with one column per\n-- consolidated line. A fiscal year ends on each `period_end` where `Revenue` or `NetIncome` has\n-- a value with `quarters` 4, unless a quarterly report of the entity and no annual report ends on\n-- that date. The current row of a key follows `silver_layer.md`, \"`standardized_facts`\".\nWITH current_values AS (\n  SELECT *\n  FROM `arkad-dev-516509.silver.standardized_facts`\n  WHERE ARRAY_LENGTH(dimensions) = 0 AND quarters IN (0, 4)\n  QUALIFY ROW_NUMBER() OVER (\n    PARTITION BY entity_scheme, entity_id, concept, period_end, quarters, unit,\n      IF(quarters = 0, period_start, NULL)\n    ORDER BY computed_at DESC, loaded_at DESC\n  ) = 1\n),\nconsolidated_values AS (\n  SELECT entity_scheme, entity_id, concept, period_start, period_end, quarters, unit, value, scope\n  FROM current_values\n  WHERE change != 'removed'\n),\nreport_ends AS (\n  SELECT entity_scheme, entity_id, period_of_report,\n    LOGICAL_OR(form IN ('10-Q', '10-Q/A', '10-QT', '10-QT/A')) AS has_quarterly_report,\n    LOGICAL_OR(form IN ('10-K', '10-K/A', '10-KT', '10-KT/A', '20-F', '20-F/A', '40-F', '40-F/A'))\n      AS has_annual_report\n  FROM `arkad-dev-516509.silver.filings`\n  GROUP BY entity_scheme, entity_id, period_of_report\n),\nfiscal_years AS (\n  SELECT DISTINCT flow.entity_scheme, flow.entity_id, flow.period_end AS fiscal_year_end,\n    flow.unit AS currency\n  FROM consolidated_values AS flow\n  LEFT JOIN report_ends\n    ON report_ends.entity_scheme = flow.entity_scheme\n    AND report_ends.entity_id = flow.entity_id\n    AND report_ends.period_of_report = flow.period_end\n  WHERE flow.concept IN ('Revenue', 'NetIncome') AND flow.quarters = 4\n    AND NOT (IFNULL(report_ends.has_quarterly_report, FALSE)\n      AND NOT IFNULL(report_ends.has_annual_report, FALSE))\n)\nSELECT\n  fiscal_years.entity_scheme, fiscal_years.entity_id, fiscal_year_end, currency,\n  MAX(IF(concept = 'Assets' AND quarters = 0 AND period_start IS NULL AND unit = currency, value, NULL)) AS assets,\n  MAX(IF(concept = 'CurrentAssets' AND quarters = 0 AND period_start IS NULL AND unit = currency, value, NULL)) AS current_assets,\n  MAX(IF(concept = 'CashAndEquivalents' AND quarters = 0 AND period_start IS NULL AND unit = currency, value, NULL)) AS cash_and_equivalents,\n  MAX(IF(concept = 'ShortTermInvestments' AND quarters = 0 AND period_start IS NULL AND unit = currency, value, NULL)) AS short_term_investments,\n  MAX(IF(concept = 'AccountsReceivable' AND quarters = 0 AND period_start IS NULL AND unit = currency, value, NULL)) AS accounts_receivable,\n  MAX(IF(concept = 'Inventory' AND quarters = 0 AND period_start IS NULL AND unit = currency, value, NULL)) AS inventory,\n  MAX(IF(concept = 'NonCurrentAssets' AND quarters = 0 AND period_start IS NULL AND unit = currency, value, NULL)) AS non_current_assets,\n  MAX(IF(concept = 'PropertyPlantEquipment' AND quarters = 0 AND period_start IS NULL AND unit = currency, value, NULL)) AS property_plant_equipment,\n  MAX(IF(concept = 'Goodwill' AND quarters = 0 AND period_start IS NULL AND unit = currency, value, NULL)) AS goodwill,\n  MAX(IF(concept = 'IntangibleAssets' AND quarters = 0 AND period_start IS NULL AND unit = currency, value, NULL)) AS intangible_assets,\n  MAX(IF(concept = 'OperatingLeaseAssets' AND quarters = 0 AND period_start IS NULL AND unit = currency, value, NULL)) AS operating_lease_assets,\n  MAX(IF(concept = 'LiabilitiesAndEquity' AND quarters = 0 AND period_start IS NULL AND unit = currency, value, NULL)) AS liabilities_and_equity,\n  MAX(IF(concept = 'Liabilities' AND quarters = 0 AND period_start IS NULL AND unit = currency, value, NULL)) AS liabilities,\n  MAX(IF(concept = 'CurrentLiabilities' AND quarters = 0 AND period_start IS NULL AND unit = currency, value, NULL)) AS current_liabilities,\n  MAX(IF(concept = 'AccountsPayable' AND quarters = 0 AND period_start IS NULL AND unit = currency, value, NULL)) AS accounts_payable,\n  MAX(IF(concept = 'ShortTermDebt' AND quarters = 0 AND period_start IS NULL AND unit = currency, value, NULL)) AS short_term_debt,\n  MAX(IF(concept = 'AccruedLiabilities' AND quarters = 0 AND period_start IS NULL AND unit = currency, value, NULL)) AS accrued_liabilities,\n  MAX(IF(concept = 'DeferredRevenue' AND quarters = 0 AND period_start IS NULL AND unit = currency, value, NULL)) AS deferred_revenue,\n  MAX(IF(concept = 'OperatingLeaseLiabilitiesCurrent' AND quarters = 0 AND period_start IS NULL AND unit = currency, value, NULL)) AS operating_lease_liabilities_current,\n  MAX(IF(concept = 'NonCurrentLiabilities' AND quarters = 0 AND period_start IS NULL AND unit = currency, value, NULL)) AS non_current_liabilities,\n  MAX(IF(concept = 'LongTermDebt' AND quarters = 0 AND period_start IS NULL AND unit = currency, value, NULL)) AS long_term_debt,\n  MAX(IF(concept = 'OperatingLeaseLiabilitiesNonCurrent' AND quarters = 0 AND period_start IS NULL AND unit = currency, value, NULL)) AS operating_lease_liabilities_non_current,\n  MAX(IF(concept = 'DeferredTaxLiabilities' AND quarters = 0 AND period_start IS NULL AND unit = currency, value, NULL)) AS deferred_tax_liabilities,\n  MAX(IF(concept = 'TemporaryEquity' AND quarters = 0 AND period_start IS NULL AND unit = currency, value, NULL)) AS temporary_equity,\n  MAX(IF(concept = 'Equity' AND quarters = 0 AND period_start IS NULL AND unit = currency, value, NULL)) AS equity,\n  MAX(IF(concept = 'EquityAttributableToParent' AND quarters = 0 AND period_start IS NULL AND unit = currency, value, NULL)) AS equity_attributable_to_parent,\n  MAX(IF(concept = 'AdditionalPaidInCapital' AND quarters = 0 AND period_start IS NULL AND unit = currency, value, NULL)) AS additional_paid_in_capital,\n  MAX(IF(concept = 'RetainedEarnings' AND quarters = 0 AND period_start IS NULL AND unit = currency, value, NULL)) AS retained_earnings,\n  MAX(IF(concept = 'TreasuryStock' AND quarters = 0 AND period_start IS NULL AND unit = currency, value, NULL)) AS treasury_stock,\n  MAX(IF(concept = 'AccumulatedOtherComprehensiveIncome' AND quarters = 0 AND period_start IS NULL AND unit = currency, value, NULL)) AS accumulated_other_comprehensive_income,\n  MAX(IF(concept = 'NoncontrollingInterest' AND quarters = 0 AND period_start IS NULL AND unit = currency, value, NULL)) AS noncontrolling_interest\nFROM fiscal_years\nLEFT JOIN consolidated_values\n  ON consolidated_values.entity_scheme = fiscal_years.entity_scheme\n  AND consolidated_values.entity_id = fiscal_years.entity_id\n  AND consolidated_values.period_end = fiscal_years.fiscal_year_end\nGROUP BY fiscal_years.entity_scheme, fiscal_years.entity_id, fiscal_year_end, currency\n"
    error_message = "Got '${google_bigquery_table.silver_statements["balance_sheets"].table_id}\n${google_bigquery_table.silver_statements["balance_sheets"].view[0].query}'."
  }
}

run "should_read_the_flows_and_the_cash_at_the_fiscal_year_end_for_the_view_cash_flow_statements" {
  command = plan

  assert {
    condition     = "${google_bigquery_table.silver_statements["cash_flow_statements"].table_id}\n${google_bigquery_table.silver_statements["cash_flow_statements"].view[0].query}" == "cash_flow_statements\n-- The cash flow statement: one row per entity, fiscal year, and currency, with one column per\n-- consolidated line. A fiscal year ends on each `period_end` where `Revenue` or `NetIncome` has\n-- a value with `quarters` 4, unless a quarterly report of the entity and no annual report ends on\n-- that date. The current row of a key follows `silver_layer.md`, \"`standardized_facts`\".\nWITH current_values AS (\n  SELECT *\n  FROM `arkad-dev-516509.silver.standardized_facts`\n  WHERE ARRAY_LENGTH(dimensions) = 0 AND quarters IN (0, 4)\n  QUALIFY ROW_NUMBER() OVER (\n    PARTITION BY entity_scheme, entity_id, concept, period_end, quarters, unit,\n      IF(quarters = 0, period_start, NULL)\n    ORDER BY computed_at DESC, loaded_at DESC\n  ) = 1\n),\nconsolidated_values AS (\n  SELECT entity_scheme, entity_id, concept, period_start, period_end, quarters, unit, value, scope\n  FROM current_values\n  WHERE change != 'removed'\n),\nreport_ends AS (\n  SELECT entity_scheme, entity_id, period_of_report,\n    LOGICAL_OR(form IN ('10-Q', '10-Q/A', '10-QT', '10-QT/A')) AS has_quarterly_report,\n    LOGICAL_OR(form IN ('10-K', '10-K/A', '10-KT', '10-KT/A', '20-F', '20-F/A', '40-F', '40-F/A'))\n      AS has_annual_report\n  FROM `arkad-dev-516509.silver.filings`\n  GROUP BY entity_scheme, entity_id, period_of_report\n),\nfiscal_years AS (\n  SELECT DISTINCT flow.entity_scheme, flow.entity_id, flow.period_end AS fiscal_year_end,\n    flow.unit AS currency\n  FROM consolidated_values AS flow\n  LEFT JOIN report_ends\n    ON report_ends.entity_scheme = flow.entity_scheme\n    AND report_ends.entity_id = flow.entity_id\n    AND report_ends.period_of_report = flow.period_end\n  WHERE flow.concept IN ('Revenue', 'NetIncome') AND flow.quarters = 4\n    AND NOT (IFNULL(report_ends.has_quarterly_report, FALSE)\n      AND NOT IFNULL(report_ends.has_annual_report, FALSE))\n)\nSELECT\n  fiscal_years.entity_scheme, fiscal_years.entity_id, fiscal_year_end, currency,\n  MAX(IF(concept = 'NetIncome' AND quarters = 4 AND unit = currency, value, NULL)) AS net_income,\n  MAX(IF(concept = 'DepreciationAmortization' AND quarters = 4 AND unit = currency, value, NULL)) AS depreciation_amortization,\n  MAX(IF(concept = 'ShareBasedCompensation' AND quarters = 4 AND unit = currency, value, NULL)) AS share_based_compensation,\n  MAX(IF(concept = 'OperatingCashFlow' AND quarters = 4 AND unit = currency, value, NULL)) AS operating_cash_flow,\n  MAX(IF(concept = 'CapitalExpenditures' AND quarters = 4 AND unit = currency, value, NULL)) AS capital_expenditures,\n  MAX(IF(concept = 'Acquisitions' AND quarters = 4 AND unit = currency, value, NULL)) AS acquisitions,\n  MAX(IF(concept = 'InvestmentPurchases' AND quarters = 4 AND unit = currency, value, NULL)) AS investment_purchases,\n  MAX(IF(concept = 'InvestmentProceeds' AND quarters = 4 AND unit = currency, value, NULL)) AS investment_proceeds,\n  MAX(IF(concept = 'InvestingCashFlow' AND quarters = 4 AND unit = currency, value, NULL)) AS investing_cash_flow,\n  MAX(IF(concept = 'DividendsPaid' AND quarters = 4 AND unit = currency, value, NULL)) AS dividends_paid,\n  MAX(IF(concept = 'ShareRepurchases' AND quarters = 4 AND unit = currency, value, NULL)) AS share_repurchases,\n  MAX(IF(concept = 'ShareRepurchases' AND quarters = 4 AND unit = currency, scope, NULL)) AS share_repurchases_scope,\n  MAX(IF(concept = 'DebtIssued' AND quarters = 4 AND unit = currency, value, NULL)) AS debt_issued,\n  MAX(IF(concept = 'DebtRepaid' AND quarters = 4 AND unit = currency, value, NULL)) AS debt_repaid,\n  MAX(IF(concept = 'DebtChange' AND quarters = 4 AND unit = currency, value, NULL)) AS debt_change,\n  MAX(IF(concept = 'StockIssued' AND quarters = 4 AND unit = currency, value, NULL)) AS stock_issued,\n  MAX(IF(concept = 'FinancingCashFlow' AND quarters = 4 AND unit = currency, value, NULL)) AS financing_cash_flow,\n  MAX(IF(concept = 'ExchangeRateEffect' AND quarters = 4 AND unit = currency, value, NULL)) AS exchange_rate_effect,\n  MAX(IF(concept = 'ExchangeRateEffect' AND quarters = 4 AND unit = currency, scope, NULL)) AS exchange_rate_effect_scope,\n  MAX(IF(concept = 'NetChangeInCash' AND quarters = 4 AND unit = currency, value, NULL)) AS net_change_in_cash,\n  MAX(IF(concept = 'NetChangeInCash' AND quarters = 4 AND unit = currency, scope, NULL)) AS net_change_in_cash_scope,\n  MAX(IF(concept = 'CashAndRestrictedCash' AND quarters = 0 AND period_start IS NULL AND unit = currency, value, NULL)) AS cash_and_restricted_cash\nFROM fiscal_years\nLEFT JOIN consolidated_values\n  ON consolidated_values.entity_scheme = fiscal_years.entity_scheme\n  AND consolidated_values.entity_id = fiscal_years.entity_id\n  AND consolidated_values.period_end = fiscal_years.fiscal_year_end\nGROUP BY fiscal_years.entity_scheme, fiscal_years.entity_id, fiscal_year_end, currency\n"
    error_message = "Got '${google_bigquery_table.silver_statements["cash_flow_statements"].table_id}\n${google_bigquery_table.silver_statements["cash_flow_statements"].view[0].query}'."
  }
}

run "should_use_standard_sql_for_every_view" {
  command = plan

  assert {
    condition     = alltrue([for view in concat(values(google_bigquery_table.silver_current_units), [google_bigquery_table.silver_current_unit_manifests, google_bigquery_table.silver_segments], values(google_bigquery_table.silver_statements)) : view.view[0].use_legacy_sql == false])
    error_message = "A view uses legacy SQL."
  }
}

run "should_grant_the_bigquery_data_owner_role_for_deployer" {
  command = plan

  assert {
    condition     = contains(keys(google_project_iam_member.deployer), "roles/bigquery.dataOwner")
    error_message = "Got '${jsonencode(keys(google_project_iam_member.deployer))}'."
  }
}

run "should_grant_no_dataset_role_when_agent_members_is_empty" {
  command = plan

  assert {
    condition     = length(google_bigquery_dataset_iam_member.agent_silver_reader) == 0
    error_message = "Got ${length(google_bigquery_dataset_iam_member.agent_silver_reader)} bindings."
  }
}

run "should_grant_only_data_viewer_on_the_dataset_when_agent_members_has_one_member" {
  command = plan

  variables {
    agent_members = ["serviceAccount:arkad-dev-agent@arkad-dev-516509.iam.gserviceaccount.com"]
  }

  assert {
    condition     = jsonencode([for binding in google_bigquery_dataset_iam_member.agent_silver_reader : "${binding.dataset_id} ${binding.role} ${binding.member}"]) == jsonencode(["silver roles/bigquery.dataViewer serviceAccount:arkad-dev-agent@arkad-dev-516509.iam.gserviceaccount.com"])
    error_message = "Got '${jsonencode([for binding in google_bigquery_dataset_iam_member.agent_silver_reader : "${binding.dataset_id} ${binding.role} ${binding.member}"])}'."
  }
}
