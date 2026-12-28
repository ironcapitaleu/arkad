locals {
  # `bootstrap.sh` creates this bucket. OpenTofu grants access to it and does not manage it.
  state_bucket = "${var.project_id}-tofu-state"

  # The buckets of the data path, by key. `storage.tf` creates them.
  data_buckets = {
    raw      = "${var.project_id}-raw"
    datasets = "${var.project_id}-datasets"
    control  = "${var.project_id}-control"
  }

  # The prefix of every principal set of the pool. A variable such as `planner_principal_set`
  # adds the attribute, such as `attribute.repository/ironcapitaleu/arkad`.
  principal_set_prefix = "principalSet://iam.googleapis.com/${google_iam_workload_identity_pool.github.name}"

  # The bucket of the releases of the gold files. `gold.tf` creates it, with public read.
  gold_files_bucket = "${var.project_id}-gold-files"

  # The bucket of the benchmarks. `storage.tf` creates it if `agent_members` has a member.
  benchmarks_bucket     = "${var.project_id}-benchmarks"
  has_benchmarks_bucket = length(var.agent_members) > 0

  # For each bucket, an IAM condition that limits a project role to the bucket and its objects.
  bucket_conditions = {
    for key, name in merge(local.data_buckets, { state = local.state_bucket, gold-files = local.gold_files_bucket, benchmarks = local.benchmarks_bucket }) :
    key => "resource.name == \"projects/_/buckets/${name}\" || resource.name.startsWith(\"projects/_/buckets/${name}/\")"
  }

  # The role of each runtime account on each data bucket, by `<account> <bucket>`.
  runtime_bucket_roles = merge({
    "extract-runtime raw"        = { member = google_service_account.extract_runtime.member, bucket = "raw", role = "roles/storage.objectUser" }
    "transform-runtime raw"      = { member = google_service_account.transform_runtime.member, bucket = "raw", role = "roles/storage.objectViewer" }
    "transform-runtime datasets" = { member = google_service_account.transform_runtime.member, bucket = "datasets", role = "roles/storage.objectUser" }
    "transform-runtime control"  = { member = google_service_account.transform_runtime.member, bucket = "control", role = "roles/storage.objectUser" }
    "workflow-runtime control"   = { member = google_service_account.workflow_runtime.member, bucket = "control", role = "roles/storage.objectViewer" }
    "gold-build datasets"        = { member = google_service_account.gold_build.member, bucket = "datasets", role = "roles/storage.objectViewer" }
    "gold-export gold-files"     = { member = google_service_account.gold_export.member, bucket = "gold-files", role = "roles/storage.objectAdmin" }
    }, local.has_benchmarks_bucket ? {
    "gold-export benchmarks" = { member = google_service_account.gold_export.member, bucket = "benchmarks", role = "roles/storage.objectUser" }
  } : {})

  # The workflows of `../workflows/`, by name, each with its environment variables.
  workflows = {
    daily-run       = {}
    gold-daily      = {}
    leased-job      = { ARKAD_CONTROL_BUCKET = local.data_buckets["control"] }
    silver-daily    = {}
    silver-backfill = {}
  }

  # The account of each workflow that does not run as `workflow-runtime`.
  workflow_accounts = {
    gold-daily = google_service_account.gold_build.email
  }

  # 07:13 UTC, the time of the daily run in `sec/design/pipeline/ingestion_paths.md`, "Deployment".
  daily_run_schedule = "13 7 * * *"

  # `roles/storage.objectAdmin` on every data bucket and on the bucket of the benchmarks for each entry of `agent_members`.
  agent_bucket_roles = {
    for pair in setproduct(toset(var.agent_members), concat(keys(local.data_buckets), ["benchmarks"])) :
    "${pair[0]} ${pair[1]}" => { member = pair[0], bucket = pair[1] }
  }

  # The predefined project roles of each entry of `agent_members`, by `<member> <role>`. With them,
  # an agent runs and reads the jobs and the workflows, reads their logs, and runs queries.
  agent_project_roles = {
    for pair in setproduct(toset(var.agent_members), [
      "roles/bigquery.jobUser",
      "roles/logging.viewer",
      "roles/run.jobsExecutorWithOverrides",
      "roles/run.viewer",
      "roles/workflows.invoker",
      "roles/workflows.viewer",
    ]) :
    "${pair[0]} ${pair[1]}" => { member = pair[0], role = pair[1] }
  }

  # The BigQuery dataset `silver`, as a view query names it.
  silver = "${var.project_id}.${google_bigquery_dataset.silver.dataset_id}"

  # The external tables of `bigquery.tf`, by table ID. `files` matches the files of the table below
  # the datasets bucket. `folder_keys` names the folders `<key>=<value>` that start each path, as
  # `sec/design/pipeline/silver_layer.md`, "Paths", lists them. `findings` has two tables, because
  # its series files have no `source=` folder.
  silver_tables = {
    as_is_facts_all_units        = { dataset = "as_is_facts", files = "as_is_facts/*", folder_keys = "{source:STRING}/{unit_key:STRING}" }
    filings_all_units            = { dataset = "filings", files = "filings/*", folder_keys = "{source:STRING}/{unit_key:STRING}" }
    candidates_all_units         = { dataset = "candidates", files = "candidates/*", folder_keys = "{source:STRING}/{unit_key:STRING}" }
    standardized_facts_all_units = { dataset = "standardized_facts", files = "standardized_facts/*", folder_keys = "{unit_key:STRING}" }
    findings_all_units_by_source = { dataset = "findings", files = "findings/source=*", folder_keys = "{source:STRING}/{unit_key:STRING}" }
    findings_all_units_of_series = { dataset = "findings", files = "findings/unit_key=*", folder_keys = "{unit_key:STRING}" }
    member_labels_all_units      = { dataset = "member_labels", files = "member_labels/*", folder_keys = "{source:STRING}/{unit_key:STRING}" }
    filing_templates_all_units   = { dataset = "filing_templates", files = "filing_templates/*", folder_keys = "{source:STRING}/{unit_key:STRING}" }
    taxonomy_elements_all_units  = { dataset = "taxonomy_elements", files = "taxonomy_elements/*", folder_keys = "{unit_key:STRING}" }
    segment_axes_all_units       = { dataset = "segment_axes", files = "segment_axes/*", folder_keys = "{unit_key:STRING}" }
    unit_manifests_all_units     = { dataset = "unit_manifests", files = "unit_manifests/*", folder_keys = "{execution:STRING}" }
  }

  # The query of the view `unit_manifests`.
  current_unit_manifests_query = templatefile("${path.module}/bigquery/unit_manifests.sql.tftpl", { silver = local.silver })

  # The tables that each view other than `unit_manifests` reads, with the columns it selects. `findings`
  # joins its two tables, so its series rows get a null `source`.
  silver_view_tables = {
    as_is_facts        = [{ id = "as_is_facts_all_units", columns = "*" }]
    filings            = [{ id = "filings_all_units", columns = "*" }]
    candidates         = [{ id = "candidates_all_units", columns = "*" }]
    standardized_facts = [{ id = "standardized_facts_all_units", columns = "*" }]
    findings = [
      { id = "findings_all_units_by_source", columns = "* EXCEPT (source, unit_key), source, unit_key" },
      { id = "findings_all_units_of_series", columns = "* EXCEPT (unit_key), CAST(NULL AS STRING) AS source, unit_key" },
    ]
    member_labels     = [{ id = "member_labels_all_units", columns = "*" }]
    filing_templates  = [{ id = "filing_templates_all_units", columns = "*" }]
    taxonomy_elements = [{ id = "taxonomy_elements_all_units", columns = "*" }]
    segment_axes      = [{ id = "segment_axes_all_units", columns = "*" }]
  }

  # The views other than `unit_manifests`, by view ID: the rows of the files of the current units.
  silver_views = {
    for name, tables in local.silver_view_tables : name => {
      description = "The rows of `${name}` in the files of its current units, as the view `unit_manifests` lists them"
      query = templatefile("${path.module}/bigquery/current_rows.sql.tftpl", {
        silver = local.silver
        bucket = local.data_buckets["datasets"]
        name   = name
        tables = tables
      })
    }
  }

  # The BigQuery dataset `gold`, as a procedure names it.
  gold = "${var.project_id}.${google_bigquery_dataset.gold.dataset_id}"

  # The tables of the dataset `gold`, by table ID, from the files of `bigquery/gold/`. Each file
  # holds `clustering`, `description`, and `schema`.
  gold_tables = {
    for file in fileset("${path.module}/bigquery/gold", "*.json") :
    trimsuffix(file, ".json") => jsondecode(file("${path.module}/bigquery/gold/${file}"))
  }

  # The SELECT of each file of `gold/sql/` but `refresh_mirror.sql`, by table ID, with the dataset
  # names filled in.
  gold_build_selects = {
    for file in fileset("${path.module}/../../gold/sql", "*.sql") :
    trimsuffix(file, ".sql") => templatefile("${path.module}/../../gold/sql/${file}", { gold = local.gold, silver = local.silver })
    if file != "refresh_mirror.sql"
  }

  # The staging tables whose silver dataset can hold no file, by table ID, with the external table
  # of that dataset. If the external table matches no file, the build procedure leaves the table
  # empty instead of failing.
  gold_optional_silver_tables = {
    mirror_filing_templates = "filing_templates_all_units"
    mirror_member_labels    = "member_labels_all_units"
    mirror_segment_axes     = "segment_axes_all_units"
  }

  # The staging tables whose SELECT names the current files of silver datasets, by table ID, with
  # those datasets. The build procedure sets the variables `current_unit_keys` and `current_paths`.
  gold_current_files_datasets = {
    mirror_filing_templates   = ["filing_templates"]
    mirror_member_labels      = ["member_labels"]
    mirror_not_reported       = ["findings"]
    mirror_standardized_facts = ["findings", "standardized_facts"]
  }

  # The statement views, by view ID, and their lines in the order of the statement. A line reads the
  # standard concept `concept` with `quarters` 4, or 0 for a balance. `per_share` reads the unit
  # `<currency>/shares`. `scope` adds the column `<column>_scope`. The placement of each concept
  # follows `xbrl/DESIGN.md`, "Placement of the Concepts".
  statement_views = {
    income_statements = {
      statement = "income statement"
      lines = [
        { column = "revenue", concept = "Revenue", quarters = 4, per_share = false, scope = false },
        { column = "cost_of_revenue", concept = "CostOfRevenue", quarters = 4, per_share = false, scope = false },
        { column = "gross_profit", concept = "GrossProfit", quarters = 4, per_share = false, scope = false },
        { column = "operating_expenses", concept = "OperatingExpenses", quarters = 4, per_share = false, scope = false },
        { column = "selling_general_admin", concept = "SellingGeneralAdmin", quarters = 4, per_share = false, scope = false },
        { column = "research_development", concept = "ResearchDevelopment", quarters = 4, per_share = false, scope = false },
        { column = "operating_income", concept = "OperatingIncome", quarters = 4, per_share = false, scope = false },
        { column = "interest_expense", concept = "InterestExpense", quarters = 4, per_share = false, scope = false },
        { column = "pretax_income", concept = "PretaxIncome", quarters = 4, per_share = false, scope = false },
        { column = "income_tax_expense", concept = "IncomeTaxExpense", quarters = 4, per_share = false, scope = false },
        { column = "net_income", concept = "NetIncome", quarters = 4, per_share = false, scope = false },
        { column = "net_income_attributable_to_parent", concept = "NetIncomeAttributableToParent", quarters = 4, per_share = false, scope = false },
        { column = "net_income_attributable_to_noncontrolling_interest", concept = "NetIncomeAttributableToNoncontrollingInterest", quarters = 4, per_share = false, scope = false },
        { column = "other_comprehensive_income", concept = "OtherComprehensiveIncome", quarters = 4, per_share = false, scope = false },
        { column = "comprehensive_income", concept = "ComprehensiveIncome", quarters = 4, per_share = false, scope = false },
        { column = "earnings_per_share_basic", concept = "EarningsPerShareBasic", quarters = 4, per_share = true, scope = false },
        { column = "earnings_per_share_diluted", concept = "EarningsPerShareDiluted", quarters = 4, per_share = true, scope = false },
      ]
    }
    balance_sheets = {
      statement = "balance sheet"
      lines = [
        { column = "assets", concept = "Assets", quarters = 0, per_share = false, scope = false },
        { column = "current_assets", concept = "CurrentAssets", quarters = 0, per_share = false, scope = false },
        { column = "cash_and_equivalents", concept = "CashAndEquivalents", quarters = 0, per_share = false, scope = false },
        { column = "short_term_investments", concept = "ShortTermInvestments", quarters = 0, per_share = false, scope = false },
        { column = "accounts_receivable", concept = "AccountsReceivable", quarters = 0, per_share = false, scope = false },
        { column = "inventory", concept = "Inventory", quarters = 0, per_share = false, scope = false },
        { column = "non_current_assets", concept = "NonCurrentAssets", quarters = 0, per_share = false, scope = false },
        { column = "property_plant_equipment", concept = "PropertyPlantEquipment", quarters = 0, per_share = false, scope = false },
        { column = "goodwill", concept = "Goodwill", quarters = 0, per_share = false, scope = false },
        { column = "intangible_assets", concept = "IntangibleAssets", quarters = 0, per_share = false, scope = false },
        { column = "operating_lease_assets", concept = "OperatingLeaseAssets", quarters = 0, per_share = false, scope = false },
        { column = "liabilities_and_equity", concept = "LiabilitiesAndEquity", quarters = 0, per_share = false, scope = false },
        { column = "liabilities", concept = "Liabilities", quarters = 0, per_share = false, scope = false },
        { column = "current_liabilities", concept = "CurrentLiabilities", quarters = 0, per_share = false, scope = false },
        { column = "accounts_payable", concept = "AccountsPayable", quarters = 0, per_share = false, scope = false },
        { column = "short_term_debt", concept = "ShortTermDebt", quarters = 0, per_share = false, scope = false },
        { column = "accrued_liabilities", concept = "AccruedLiabilities", quarters = 0, per_share = false, scope = false },
        { column = "deferred_revenue", concept = "DeferredRevenue", quarters = 0, per_share = false, scope = false },
        { column = "operating_lease_liabilities_current", concept = "OperatingLeaseLiabilitiesCurrent", quarters = 0, per_share = false, scope = false },
        { column = "non_current_liabilities", concept = "NonCurrentLiabilities", quarters = 0, per_share = false, scope = false },
        { column = "long_term_debt", concept = "LongTermDebt", quarters = 0, per_share = false, scope = false },
        { column = "operating_lease_liabilities_non_current", concept = "OperatingLeaseLiabilitiesNonCurrent", quarters = 0, per_share = false, scope = false },
        { column = "deferred_tax_liabilities", concept = "DeferredTaxLiabilities", quarters = 0, per_share = false, scope = false },
        { column = "temporary_equity", concept = "TemporaryEquity", quarters = 0, per_share = false, scope = false },
        { column = "equity", concept = "Equity", quarters = 0, per_share = false, scope = false },
        { column = "equity_attributable_to_parent", concept = "EquityAttributableToParent", quarters = 0, per_share = false, scope = false },
        { column = "additional_paid_in_capital", concept = "AdditionalPaidInCapital", quarters = 0, per_share = false, scope = false },
        { column = "retained_earnings", concept = "RetainedEarnings", quarters = 0, per_share = false, scope = false },
        { column = "treasury_stock", concept = "TreasuryStock", quarters = 0, per_share = false, scope = false },
        { column = "accumulated_other_comprehensive_income", concept = "AccumulatedOtherComprehensiveIncome", quarters = 0, per_share = false, scope = false },
        { column = "noncontrolling_interest", concept = "NoncontrollingInterest", quarters = 0, per_share = false, scope = false },
      ]
    }
    cash_flow_statements = {
      statement = "cash flow statement"
      lines = [
        { column = "net_income", concept = "NetIncome", quarters = 4, per_share = false, scope = false },
        { column = "depreciation_amortization", concept = "DepreciationAmortization", quarters = 4, per_share = false, scope = false },
        { column = "share_based_compensation", concept = "ShareBasedCompensation", quarters = 4, per_share = false, scope = false },
        { column = "operating_cash_flow", concept = "OperatingCashFlow", quarters = 4, per_share = false, scope = false },
        { column = "capital_expenditures", concept = "CapitalExpenditures", quarters = 4, per_share = false, scope = false },
        { column = "acquisitions", concept = "Acquisitions", quarters = 4, per_share = false, scope = false },
        { column = "investment_purchases", concept = "InvestmentPurchases", quarters = 4, per_share = false, scope = false },
        { column = "investment_proceeds", concept = "InvestmentProceeds", quarters = 4, per_share = false, scope = false },
        { column = "investing_cash_flow", concept = "InvestingCashFlow", quarters = 4, per_share = false, scope = false },
        { column = "dividends_paid", concept = "DividendsPaid", quarters = 4, per_share = false, scope = false },
        { column = "share_repurchases", concept = "ShareRepurchases", quarters = 4, per_share = false, scope = true },
        { column = "debt_issued", concept = "DebtIssued", quarters = 4, per_share = false, scope = false },
        { column = "debt_repaid", concept = "DebtRepaid", quarters = 4, per_share = false, scope = false },
        { column = "debt_change", concept = "DebtChange", quarters = 4, per_share = false, scope = false },
        { column = "stock_issued", concept = "StockIssued", quarters = 4, per_share = false, scope = false },
        { column = "financing_cash_flow", concept = "FinancingCashFlow", quarters = 4, per_share = false, scope = false },
        { column = "exchange_rate_effect", concept = "ExchangeRateEffect", quarters = 4, per_share = false, scope = true },
        { column = "net_change_in_cash", concept = "NetChangeInCash", quarters = 4, per_share = false, scope = true },
        { column = "cash_and_restricted_cash", concept = "CashAndRestrictedCash", quarters = 0, per_share = false, scope = false },
      ]
    }
  }

  # The path where a job that reads or writes the raw store mounts its bucket. The jobs set
  # `ARKAD_STORAGE_ROOT` to this path. The binaries also take `gs://bucket/prefix`.
  raw_mount_path = "/mnt/raw"

  # The variables of every job that reads or writes silver.
  silver_store_env = {
    ARKAD_DATASET_ROOT = "gs://${local.data_buckets["datasets"]}"
    ARKAD_CONTROL_ROOT = "gs://${local.data_buckets["control"]}"
  }

  # The account of each kind of job, by the `runtime` of the job.
  job_accounts = {
    extract     = google_service_account.extract_runtime.email
    transform   = google_service_account.transform_runtime.email
    gold-export = google_service_account.gold_export.email
  }

  # The Cloud Run jobs of the data path, by job name. `deploy/README.md`, "Cloud Run Jobs", lists
  # their terms. A job defines one task. The workflow `leased-job` sets the task count of each
  # worker step from the plan. `mounts_raw` says whether the binary reads or writes the raw store.
  etl_jobs = {
    backfill = {
      image      = "backfill", runtime = "extract", cpu = "2", memory = "8Gi", parallelism = 1, timeout = "43200s", attempts = 2
      mounts_raw = true
      env        = { ARKAD_STORAGE_ROOT = local.raw_mount_path, ARKAD_SEC_USER_AGENT = var.sec_user_agent }
    }
    daily-filings = {
      image      = "daily-filings", runtime = "extract", cpu = "1", memory = "1Gi", parallelism = 1, timeout = "1800s", attempts = 2
      mounts_raw = true
      env        = { ARKAD_STORAGE_ROOT = local.raw_mount_path, ARKAD_SEC_USER_AGENT = var.sec_user_agent }
    }
    transform-notes-plan = {
      image      = "transform", runtime = "transform", cpu = "1", memory = "512Mi", parallelism = 1, timeout = "600s", attempts = 1
      mounts_raw = true
      env        = merge(local.silver_store_env, { ARKAD_STORAGE_ROOT = local.raw_mount_path, ARKAD_JOB_KIND = "transform-notes", ARKAD_JOB_STEP = "plan" })
    }
    transform-notes-work = {
      image      = "transform", runtime = "transform", cpu = "2", memory = "4Gi", parallelism = 8, timeout = "3600s", attempts = 2
      mounts_raw = true
      env        = merge(local.silver_store_env, { ARKAD_STORAGE_ROOT = local.raw_mount_path, ARKAD_JOB_KIND = "transform-notes", ARKAD_JOB_STEP = "work" })
    }
    transform-daily-plan = {
      image      = "transform", runtime = "transform", cpu = "1", memory = "512Mi", parallelism = 1, timeout = "600s", attempts = 1
      mounts_raw = true
      env        = merge(local.silver_store_env, { ARKAD_STORAGE_ROOT = local.raw_mount_path, ARKAD_JOB_KIND = "transform-daily", ARKAD_JOB_STEP = "plan" })
    }
    transform-daily-work = {
      image      = "transform", runtime = "transform", cpu = "1", memory = "4Gi", parallelism = 4, timeout = "3600s", attempts = 2
      mounts_raw = true
      env        = merge(local.silver_store_env, { ARKAD_STORAGE_ROOT = local.raw_mount_path, ARKAD_JOB_KIND = "transform-daily", ARKAD_JOB_STEP = "work" })
    }
    series-plan = {
      image      = "series", runtime = "transform", cpu = "1", memory = "2Gi", parallelism = 1, timeout = "600s", attempts = 1
      mounts_raw = false
      env        = merge(local.silver_store_env, { ARKAD_JOB_STEP = "plan" })
    }
    series-work = {
      image      = "series", runtime = "transform", cpu = "2", memory = "8Gi", parallelism = 4, timeout = "1800s", attempts = 2
      mounts_raw = false
      env        = merge(local.silver_store_env, { ARKAD_JOB_STEP = "work" })
    }
    # The job reads `GOLD_BUILD_ID` from a run override, which `daily-run` sets. Without a bucket of the benchmarks, it
    # scores no release.
    gold-export = {
      image      = "gold-export", runtime = "gold-export", cpu = "1", memory = "2Gi", parallelism = 1, timeout = "1800s", attempts = 1
      mounts_raw = false
      env = merge(
        { ARKAD_FILES_TABLE = "${local.gold}.files", ARKAD_FILES_BUCKET = local.gold_files_bucket },
        local.has_benchmarks_bucket ? { ARKAD_BENCHMARKS_BUCKET = local.benchmarks_bucket } : {},
      )
    }
  }
}
