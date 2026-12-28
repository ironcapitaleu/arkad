# Checks the resources of the gold build: the dataset `gold`, its tables and procedures, the
# bucket of the gold files, the secret of the deploy hook, and the accounts `gold-build` and
# `gold-export`. The mock provider needs no credentials: run `tofu init -backend=false` and
# `tofu test` in `deploy/tofu/`.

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

  mock_resource "google_project_iam_custom_role" {
    defaults = {
      name = "projects/arkad-dev-516509/roles/bucketPolicyReader"
    }
  }

  mock_resource "google_secret_manager_secret" {
    defaults = {
      id = "projects/arkad-dev-516509/secrets/pages-deploy-hook"
    }
  }
}

override_resource {
  target = google_service_account.gold_build
  values = {
    email  = "gold-build@arkad-dev-516509.iam.gserviceaccount.com"
    name   = "projects/arkad-dev-516509/serviceAccounts/gold-build@arkad-dev-516509.iam.gserviceaccount.com"
    member = "serviceAccount:gold-build@arkad-dev-516509.iam.gserviceaccount.com"
  }
}

override_resource {
  target = google_service_account.gold_export
  values = {
    email  = "gold-export@arkad-dev-516509.iam.gserviceaccount.com"
    name   = "projects/arkad-dev-516509/serviceAccounts/gold-export@arkad-dev-516509.iam.gserviceaccount.com"
    member = "serviceAccount:gold-export@arkad-dev-516509.iam.gserviceaccount.com"
  }
}

override_resource {
  target = google_service_account.workflow_runtime
  values = {
    email  = "workflow-runtime@arkad-dev-516509.iam.gserviceaccount.com"
    name   = "projects/arkad-dev-516509/serviceAccounts/workflow-runtime@arkad-dev-516509.iam.gserviceaccount.com"
    member = "serviceAccount:workflow-runtime@arkad-dev-516509.iam.gserviceaccount.com"
  }
}

override_resource {
  target = google_service_account.planner
  values = {
    email  = "planner@arkad-dev-516509.iam.gserviceaccount.com"
    name   = "projects/arkad-dev-516509/serviceAccounts/planner@arkad-dev-516509.iam.gserviceaccount.com"
    member = "serviceAccount:planner@arkad-dev-516509.iam.gserviceaccount.com"
  }
}

override_resource {
  target = google_service_account.deployer
  values = {
    email  = "deployer@arkad-dev-516509.iam.gserviceaccount.com"
    name   = "projects/arkad-dev-516509/serviceAccounts/deployer@arkad-dev-516509.iam.gserviceaccount.com"
    member = "serviceAccount:deployer@arkad-dev-516509.iam.gserviceaccount.com"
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

run "should_place_the_dataset_in_the_region_of_silver_for_gold" {
  command = apply

  assert {
    condition     = "${google_bigquery_dataset.gold.dataset_id} ${google_bigquery_dataset.gold.location} ${google_bigquery_dataset.gold.delete_contents_on_destroy}" == "gold ${google_bigquery_dataset.silver.location} false"
    error_message = "Got '${google_bigquery_dataset.gold.dataset_id} ${google_bigquery_dataset.gold.location} ${google_bigquery_dataset.gold.delete_contents_on_destroy}'."
  }
}

run "should_create_one_table_for_every_schema_file_of_bigquery_gold" {
  command = apply

  assert {
    condition     = jsonencode(sort(keys(google_bigquery_table.gold))) == jsonencode(["build_lock", "build_runs", "built_units", "companies", "customers", "files", "filings", "line_facts", "metrics", "mirror_average_shares", "mirror_company_tickers", "mirror_customer_shares", "mirror_filed_amounts", "mirror_filing_templates", "mirror_filings", "mirror_member_labels", "mirror_not_reported", "mirror_segment_axes", "mirror_share_counts", "mirror_share_totals", "mirror_standardized_facts", "per_share_lines", "screener", "segments", "share_counts", "shares", "split_events", "statement_lines", "statement_periods", "tickers"])
    error_message = "Got '${jsonencode(sort(keys(google_bigquery_table.gold)))}'."
  }
}

run "should_take_the_columns_and_the_description_from_its_schema_file_for_every_table" {
  command = apply

  assert {
    condition     = alltrue([for name, table in google_bigquery_table.gold : jsonencode(jsondecode(table.schema)) == jsonencode(jsondecode(file("${path.module}/bigquery/gold/${name}.json")).schema) && table.description == jsondecode(file("${path.module}/bigquery/gold/${name}.json")).description])
    error_message = "Got '${jsonencode([for name, table in google_bigquery_table.gold : name if jsonencode(jsondecode(table.schema)) != jsonencode(jsondecode(file("${path.module}/bigquery/gold/${name}.json")).schema)])}'."
  }
}

run "should_cluster_by_the_columns_of_its_schema_file_for_every_table" {
  command = apply

  assert {
    condition     = jsonencode({ for name, table in google_bigquery_table.gold : name => coalesce(table.clustering, []) }) == jsonencode({ build_lock = [], build_runs = [], built_units = [], companies = ["cik"], customers = ["cik"], files = ["cik"], filings = ["cik"], line_facts = ["cik"], metrics = ["cik"], mirror_average_shares = ["cik"], mirror_company_tickers = [], mirror_customer_shares = ["cik"], mirror_filed_amounts = ["cik", "element"], mirror_filing_templates = ["cik"], mirror_filings = ["cik"], mirror_member_labels = ["cik"], mirror_not_reported = ["cik"], mirror_segment_axes = [], mirror_share_counts = ["concept", "cik"], mirror_share_totals = ["cik"], mirror_standardized_facts = ["concept", "cik"], per_share_lines = ["cik"], screener = ["cik"], segments = ["cik"], share_counts = ["cik"], shares = ["cik"], split_events = ["cik"], statement_lines = ["cik"], statement_periods = ["cik"], tickers = ["cik"] })
    error_message = "Got '${jsonencode({ for name, table in google_bigquery_table.gold : name => table.clustering })}'."
  }
}

run "should_place_every_table_in_the_dataset_gold_without_deletion_protection" {
  command = apply

  assert {
    condition     = alltrue([for table in google_bigquery_table.gold : table.dataset_id == "gold" && table.deletion_protection == false])
    error_message = "Got '${jsonencode({ for name, table in google_bigquery_table.gold : name => "${table.dataset_id} ${table.deletion_protection}" })}'."
  }
}

run "should_create_one_build_procedure_for_every_sql_file_but_refresh_mirror" {
  command = apply

  assert {
    condition     = jsonencode(sort([for routine in google_bigquery_routine.gold_build : routine.routine_id])) == jsonencode(["build_companies", "build_customers", "build_files", "build_filings", "build_line_facts", "build_metrics", "build_mirror_filing_templates", "build_mirror_filings", "build_mirror_member_labels", "build_mirror_not_reported", "build_mirror_segment_axes", "build_mirror_standardized_facts", "build_per_share_lines", "build_screener", "build_segments", "build_share_counts", "build_shares", "build_split_events", "build_statement_lines", "build_statement_periods", "build_tickers"])
    error_message = "Got '${jsonencode(sort([for routine in google_bigquery_routine.gold_build : routine.routine_id]))}'."
  }
}

run "should_make_a_sql_procedure_without_arguments_for_every_build_procedure" {
  command = apply

  assert {
    condition     = alltrue([for routine in google_bigquery_routine.gold_build : "${routine.dataset_id} ${routine.routine_type} ${routine.language} ${length(routine.arguments)}" == "gold PROCEDURE SQL 0"])
    error_message = "Got '${jsonencode({ for name, routine in google_bigquery_routine.gold_build : name => "${routine.dataset_id} ${routine.routine_type} ${routine.language} ${length(routine.arguments)}" })}'."
  }
}

run "should_wrap_the_select_of_its_file_in_truncate_and_insert_for_build_statement_periods" {
  command = apply

  assert {
    condition = google_bigquery_routine.gold_build["statement_periods"].definition_body == templatefile("${path.module}/bigquery/gold_build.sql.tftpl", {
      gold    = "arkad-dev-516509.gold"
      table   = "statement_periods"
      columns = "cik, block, period_end, has_revenue"
      select  = templatefile("${path.module}/../../gold/sql/statement_periods.sql", { gold = "arkad-dev-516509.gold", silver = "arkad-dev-516509.silver" })
      # `statement_periods` reads no silver table that can hold no file.
      optional_silver_table  = ""
      current_files_datasets = []
      silver                 = "arkad-dev-516509.silver"
    })
    error_message = "Got '${google_bigquery_routine.gold_build["statement_periods"].definition_body}'."
  }
}

run "should_drop_the_final_semicolon_of_the_select_when_the_select_ends_with_a_semicolon" {
  command = plan

  variables {
    build_select = "SELECT 1 AS a;\n"
  }

  assert {
    condition     = templatefile("${path.module}/bigquery/gold_build.sql.tftpl", { gold = "p.gold", table = "t", columns = "a", select = var.build_select, optional_silver_table = "", current_files_datasets = [], silver = "p.silver" }) == "-- Rebuilds `t` from the SELECT of `gold/sql/t.sql`.\nTRUNCATE TABLE `p.gold.t`;\nINSERT INTO `p.gold.t` (a)\nSELECT 1 AS a\n;\n"
    error_message = "Got '${templatefile("${path.module}/bigquery/gold_build.sql.tftpl", { gold = "p.gold", table = "t", columns = "a", select = var.build_select, optional_silver_table = "", current_files_datasets = [], silver = "p.silver" })}'."
  }
}

run "should_end_the_insert_after_the_comment_when_the_select_ends_with_a_comment" {
  command = plan

  variables {
    build_select = "SELECT 1 AS a\n-- note\n"
  }

  assert {
    condition     = templatefile("${path.module}/bigquery/gold_build.sql.tftpl", { gold = "p.gold", table = "t", columns = "a", select = var.build_select, optional_silver_table = "", current_files_datasets = [], silver = "p.silver" }) == "-- Rebuilds `t` from the SELECT of `gold/sql/t.sql`.\nTRUNCATE TABLE `p.gold.t`;\nINSERT INTO `p.gold.t` (a)\nSELECT 1 AS a\n-- note\n;\n"
    error_message = "Got '${templatefile("${path.module}/bigquery/gold_build.sql.tftpl", { gold = "p.gold", table = "t", columns = "a", select = var.build_select, optional_silver_table = "", current_files_datasets = [], silver = "p.silver" })}'."
  }
}

run "should_drop_the_semicolon_before_the_comment_when_the_select_ends_with_a_semicolon_and_a_comment" {
  command = plan

  variables {
    build_select = "SELECT 1 AS a; -- note\n"
  }

  assert {
    condition     = templatefile("${path.module}/bigquery/gold_build.sql.tftpl", { gold = "p.gold", table = "t", columns = "a", select = var.build_select, optional_silver_table = "", current_files_datasets = [], silver = "p.silver" }) == "-- Rebuilds `t` from the SELECT of `gold/sql/t.sql`.\nTRUNCATE TABLE `p.gold.t`;\nINSERT INTO `p.gold.t` (a)\nSELECT 1 AS a -- note\n;\n"
    error_message = "Got '${templatefile("${path.module}/bigquery/gold_build.sql.tftpl", { gold = "p.gold", table = "t", columns = "a", select = var.build_select, optional_silver_table = "", current_files_datasets = [], silver = "p.silver" })}'."
  }
}

run "should_raise_every_error_but_a_missing_file_of_the_optional_silver_table_when_the_table_has_one" {
  command = plan

  variables {
    build_select = "SELECT 1 AS a\n"
  }

  assert {
    condition     = templatefile("${path.module}/bigquery/gold_build.sql.tftpl", { gold = "p.gold", table = "t", columns = "a", select = var.build_select, optional_silver_table = "x_all_units", current_files_datasets = [], silver = "p.silver" }) == "-- Rebuilds `t` from the SELECT of `gold/sql/t.sql`.\nTRUNCATE TABLE `p.gold.t`;\n-- If the silver external table `x_all_units` matches no file, the table stays empty.\n-- Every other error fails the step.\nBEGIN\nINSERT INTO `p.gold.t` (a)\nSELECT 1 AS a\n;\nEXCEPTION WHEN ERROR THEN\n  IF STRPOS(@@error.message, '.x_all_units with file pattern') = 0\n    OR STRPOS(@@error.message, 'matched no files') = 0 THEN\n    RAISE USING MESSAGE = @@error.message;\n  END IF;\nEND;\n"
    error_message = "Got '${templatefile("${path.module}/bigquery/gold_build.sql.tftpl", { gold = "p.gold", table = "t", columns = "a", select = var.build_select, optional_silver_table = "x_all_units", current_files_datasets = [], silver = "p.silver" })}'."
  }
}

run "should_catch_a_missing_file_only_in_the_build_procedures_of_optional_silver_tables" {
  command = apply

  assert {
    condition     = jsonencode([for name, routine in google_bigquery_routine.gold_build : name if strcontains(routine.definition_body, "'.member_labels_all_units with file pattern'")]) == jsonencode(["mirror_member_labels"]) && jsonencode([for name, routine in google_bigquery_routine.gold_build : name if strcontains(routine.definition_body, "'.segment_axes_all_units with file pattern'")]) == jsonencode(["mirror_segment_axes"]) && jsonencode([for name, routine in google_bigquery_routine.gold_build : name if strcontains(routine.definition_body, "'.filing_templates_all_units with file pattern'")]) == jsonencode(["mirror_filing_templates"]) && length([for name, routine in google_bigquery_routine.gold_build : name if strcontains(routine.definition_body, "EXCEPTION WHEN ERROR")]) == 3
    error_message = "Got '${jsonencode({ for name, routine in google_bigquery_routine.gold_build : name => [strcontains(routine.definition_body, "'.member_labels_all_units with file pattern'"), strcontains(routine.definition_body, "'.segment_axes_all_units with file pattern'"), strcontains(routine.definition_body, "'.filing_templates_all_units with file pattern'")] if strcontains(routine.definition_body, "EXCEPTION WHEN ERROR") })}'."
  }
}

run "should_set_the_current_files_before_the_truncate_when_the_table_names_datasets" {
  command = plan

  variables {
    build_select = "SELECT 1 AS a\n"
  }

  assert {
    condition     = templatefile("${path.module}/bigquery/gold_build.sql.tftpl", { gold = "p.gold", table = "t", columns = "a", select = var.build_select, optional_silver_table = "", current_files_datasets = ["x", "y"], silver = "p.silver" }) == "-- Rebuilds `t` from the SELECT of `gold/sql/t.sql`.\n-- The unit keys and the files of the current units of x, y. In\n-- variables, they let BigQuery skip the files of replaced units. A view gives no such limit to a\n-- large query. One statement sets both, so both come from the same manifests.\nDECLARE current_unit_keys ARRAY<STRING>;\nDECLARE current_paths ARRAY<STRING>;\nSET (current_unit_keys, current_paths) = (\n  SELECT AS STRUCT ARRAY_AGG(DISTINCT unit_key), ARRAY_AGG(file.item.path)\n  FROM `p.silver.unit_manifests`, UNNEST(files) AS file\n  WHERE dataset IN ('x', 'y')\n);\nTRUNCATE TABLE `p.gold.t`;\nINSERT INTO `p.gold.t` (a)\nSELECT 1 AS a\n;\n"
    error_message = "Got '${templatefile("${path.module}/bigquery/gold_build.sql.tftpl", { gold = "p.gold", table = "t", columns = "a", select = var.build_select, optional_silver_table = "", current_files_datasets = ["x", "y"], silver = "p.silver" })}'."
  }
}

run "should_read_only_the_current_files_in_the_build_procedures_of_the_facts_the_labels_the_templates_and_the_not_reported_concepts" {
  command = apply

  assert {
    condition     = jsonencode([for name, routine in google_bigquery_routine.gold_build : name if strcontains(routine.definition_body, "DECLARE current_paths") && strcontains(routine.definition_body, "unit_key IN UNNEST(current_unit_keys)") && strcontains(routine.definition_body, "IN UNNEST(current_paths)")]) == jsonencode(["mirror_filing_templates", "mirror_member_labels", "mirror_not_reported", "mirror_standardized_facts"])
    error_message = "Got '${jsonencode({ for name, routine in google_bigquery_routine.gold_build : name => strcontains(routine.definition_body, "DECLARE current_paths") })}'."
  }
}

run "should_list_the_columns_of_its_schema_file_in_order_in_the_insert_for_every_build_procedure" {
  command = apply

  assert {
    condition     = alltrue([for name, routine in google_bigquery_routine.gold_build : strcontains(routine.definition_body, "\nINSERT INTO `arkad-dev-516509.gold.${name}` (${join(", ", [for field in jsondecode(file("${path.module}/bigquery/gold/${name}.json")).schema : field.name])})\n")])
    error_message = "Got '${jsonencode([for name, routine in google_bigquery_routine.gold_build : name if !strcontains(routine.definition_body, "\nINSERT INTO `arkad-dev-516509.gold.${name}` (${join(", ", [for field in jsondecode(file("${path.module}/bigquery/gold/${name}.json")).schema : field.name])})\n")])}'."
  }
}

run "should_empty_the_table_with_truncate_and_no_delete_or_transaction_for_every_build_procedure" {
  command = apply

  assert {
    condition     = alltrue([for name, routine in google_bigquery_routine.gold_build : strcontains(routine.definition_body, "\nTRUNCATE TABLE `arkad-dev-516509.gold.${name}`;\n") && length(regexall("(?i)\\b(DELETE|BEGIN TRANSACTION|COMMIT)\\b", routine.definition_body)) == 0])
    error_message = "Got '${jsonencode([for name, routine in google_bigquery_routine.gold_build : name if !strcontains(routine.definition_body, "\nTRUNCATE TABLE `arkad-dev-516509.gold.${name}`;\n")])}'."
  }
}

run "should_fill_in_the_full_dataset_names_for_every_build_procedure" {
  command = apply

  assert {
    condition     = length([for name, routine in google_bigquery_routine.gold_build : name if strcontains(routine.definition_body, "$${")]) == 0
    error_message = "Got '${jsonencode([for name, routine in google_bigquery_routine.gold_build : name if strcontains(routine.definition_body, "$${")])}'."
  }
}

run "should_take_mode_and_build_id_as_strings_for_refresh_mirror" {
  command = apply

  assert {
    condition     = jsonencode([for argument in google_bigquery_routine.gold_refresh_mirror.arguments : "${argument.name} ${argument.data_type}"]) == jsonencode(["mode {\"typeKind\":\"STRING\"}", "build_id {\"typeKind\":\"STRING\"}"])
    error_message = "Got '${jsonencode(google_bigquery_routine.gold_refresh_mirror.arguments)}'."
  }
}

run "should_take_the_body_from_the_script_refresh_mirror_sql_for_refresh_mirror" {
  command = apply

  assert {
    condition     = "${google_bigquery_routine.gold_refresh_mirror.dataset_id}.${google_bigquery_routine.gold_refresh_mirror.routine_id} ${google_bigquery_routine.gold_refresh_mirror.routine_type}\n${google_bigquery_routine.gold_refresh_mirror.definition_body}" == "gold.refresh_mirror PROCEDURE\n${templatefile("${path.module}/../../gold/sql/refresh_mirror.sql", { gold = "arkad-dev-516509.gold", silver = "arkad-dev-516509.silver" })}"
    error_message = "Got '${google_bigquery_routine.gold_refresh_mirror.definition_body}'."
  }
}

run "should_name_the_bucket_from_the_project_id_with_uniform_access_and_public_access_allowed_for_the_gold_files" {
  command = apply

  assert {
    condition     = "${google_storage_bucket.gold_files.name} ${google_storage_bucket.gold_files.location} ${google_storage_bucket.gold_files.uniform_bucket_level_access} ${google_storage_bucket.gold_files.public_access_prevention} ${google_storage_bucket.gold_files.force_destroy}" == "arkad-dev-516509-gold-files europe-west6 true inherited false"
    error_message = "Got '${google_storage_bucket.gold_files.name} ${google_storage_bucket.gold_files.location} ${google_storage_bucket.gold_files.uniform_bucket_level_access} ${google_storage_bucket.gold_files.public_access_prevention} ${google_storage_bucket.gold_files.force_destroy}'."
  }
}

run "should_delete_the_objects_under_releases_after_90_days_for_the_gold_files" {
  command = apply

  assert {
    condition     = jsonencode([for rule in google_storage_bucket.gold_files.lifecycle_rule : "${one(rule.action).type} ${one(rule.condition).age} ${jsonencode(one(rule.condition).matches_prefix)}"]) == jsonencode(["Delete 90 [\"releases/\"]"])
    error_message = "Got '${jsonencode(google_storage_bucket.gold_files.lifecycle_rule)}'."
  }
}

run "should_grant_object_viewer_to_all_users_for_the_gold_files" {
  command = apply

  assert {
    condition     = "${google_storage_bucket_iam_member.gold_files_public_reader.bucket} ${google_storage_bucket_iam_member.gold_files_public_reader.role} ${google_storage_bucket_iam_member.gold_files_public_reader.member}" == "arkad-dev-516509-gold-files roles/storage.objectViewer allUsers"
    error_message = "Got '${google_storage_bucket_iam_member.gold_files_public_reader.bucket} ${google_storage_bucket_iam_member.gold_files_public_reader.role} ${google_storage_bucket_iam_member.gold_files_public_reader.member}'."
  }
}

run "should_create_the_secret_in_the_region_with_deletion_protection_for_the_pages_deploy_hook" {
  command = apply

  assert {
    condition     = "${google_secret_manager_secret.pages_deploy_hook.secret_id} ${google_secret_manager_secret.pages_deploy_hook.replication[0].user_managed[0].replicas[0].location} ${google_secret_manager_secret.pages_deploy_hook.deletion_protection}" == "pages-deploy-hook europe-west6 true"
    error_message = "Got '${google_secret_manager_secret.pages_deploy_hook.secret_id} ${google_secret_manager_secret.pages_deploy_hook.deletion_protection}'."
  }
}

run "should_grant_the_secret_accessor_role_on_the_pages_deploy_hook_for_workflow_runtime" {
  command = apply

  assert {
    condition     = "${google_secret_manager_secret_iam_member.workflow_runtime_pages_deploy_hook.secret_id} ${google_secret_manager_secret_iam_member.workflow_runtime_pages_deploy_hook.role} ${google_secret_manager_secret_iam_member.workflow_runtime_pages_deploy_hook.member}" == "projects/arkad-dev-516509/secrets/pages-deploy-hook roles/secretmanager.secretAccessor serviceAccount:workflow-runtime@arkad-dev-516509.iam.gserviceaccount.com"
    error_message = "Got '${google_secret_manager_secret_iam_member.workflow_runtime_pages_deploy_hook.secret_id} ${google_secret_manager_secret_iam_member.workflow_runtime_pages_deploy_hook.role} ${google_secret_manager_secret_iam_member.workflow_runtime_pages_deploy_hook.member}'."
  }
}

# `daily-run` runs as `workflow-runtime`. It starts `gold-daily` and the job `gold-export` with these
# project roles.
run "should_grant_the_roles_to_start_gold_daily_and_run_gold_export_for_workflow_runtime" {
  command = apply

  assert {
    condition     = jsonencode(sort(setintersection(keys(google_project_iam_member.workflow_runtime), ["roles/run.jobsExecutorWithOverrides", "roles/workflows.invoker"]))) == jsonencode(["roles/run.jobsExecutorWithOverrides", "roles/workflows.invoker"])
    error_message = "Got '${jsonencode(keys(google_project_iam_member.workflow_runtime))}'."
  }
}

run "should_grant_data_editor_on_gold_and_data_viewer_on_silver_for_gold_build" {
  command = apply

  assert {
    condition     = jsonencode([for binding in [google_bigquery_dataset_iam_member.gold_build_gold_editor, google_bigquery_dataset_iam_member.gold_build_silver_reader] : "${binding.dataset_id} ${binding.role} ${binding.member}"]) == jsonencode(["gold roles/bigquery.dataEditor serviceAccount:gold-build@arkad-dev-516509.iam.gserviceaccount.com", "silver roles/bigquery.dataViewer serviceAccount:gold-build@arkad-dev-516509.iam.gserviceaccount.com"])
    error_message = "Got '${google_bigquery_dataset_iam_member.gold_build_gold_editor.dataset_id} ${google_bigquery_dataset_iam_member.gold_build_silver_reader.dataset_id}'."
  }
}

run "should_grant_exactly_the_job_user_and_workflows_viewer_roles_on_the_project_for_gold_build" {
  command = apply

  assert {
    condition     = jsonencode(sort([for binding in google_project_iam_member.gold_build : "${binding.role} ${binding.member}"])) == jsonencode(["roles/bigquery.jobUser serviceAccount:gold-build@arkad-dev-516509.iam.gserviceaccount.com", "roles/workflows.viewer serviceAccount:gold-build@arkad-dev-516509.iam.gserviceaccount.com"])
    error_message = "Got '${jsonencode(keys(google_project_iam_member.gold_build))}'."
  }
}

run "should_grant_only_object_viewer_on_the_dataset_bucket_for_gold_build" {
  command = apply

  assert {
    condition     = jsonencode({ for binding in google_project_iam_member.runtime_bucket : binding.condition[0].title => binding.role if binding.member == "serviceAccount:gold-build@arkad-dev-516509.iam.gserviceaccount.com" }) == jsonencode({ datasets-bucket-only = "roles/storage.objectViewer" })
    error_message = "Got '${jsonencode(keys(google_project_iam_member.runtime_bucket))}'."
  }
}

run "should_limit_the_raw_store_read_to_the_company_tickers_for_gold_build" {
  command = apply

  assert {
    condition     = "${google_project_iam_member.gold_build_company_tickers.role} ${google_project_iam_member.gold_build_company_tickers.member} ${google_project_iam_member.gold_build_company_tickers.condition[0].expression}" == "roles/storage.objectViewer serviceAccount:gold-build@arkad-dev-516509.iam.gserviceaccount.com resource.name.startsWith(\"projects/_/buckets/arkad-dev-516509-raw/objects/sec/company_tickers/\")"
    error_message = "Got '${google_project_iam_member.gold_build_company_tickers.condition[0].expression}'."
  }
}

run "should_grant_data_viewer_on_gold_for_gold_export" {
  command = apply

  assert {
    condition     = "${google_bigquery_dataset_iam_member.gold_export_gold_reader.dataset_id} ${google_bigquery_dataset_iam_member.gold_export_gold_reader.role} ${google_bigquery_dataset_iam_member.gold_export_gold_reader.member}" == "gold roles/bigquery.dataViewer serviceAccount:gold-export@arkad-dev-516509.iam.gserviceaccount.com"
    error_message = "Got '${google_bigquery_dataset_iam_member.gold_export_gold_reader.dataset_id} ${google_bigquery_dataset_iam_member.gold_export_gold_reader.role}'."
  }
}

run "should_grant_only_object_admin_on_the_bucket_of_the_gold_files_for_gold_export" {
  command = apply

  assert {
    condition     = jsonencode([for binding in google_project_iam_member.runtime_bucket : "${binding.role} ${binding.condition[0].expression}" if binding.member == "serviceAccount:gold-export@arkad-dev-516509.iam.gserviceaccount.com"]) == jsonencode(["roles/storage.objectAdmin resource.name == \"projects/_/buckets/arkad-dev-516509-gold-files\" || resource.name.startsWith(\"projects/_/buckets/arkad-dev-516509-gold-files/\")"])
    error_message = "Got '${jsonencode(keys(google_project_iam_member.runtime_bucket))}'."
  }
}

run "should_run_the_job_gold_export_as_gold_export_with_the_files_table_and_the_bucket" {
  command = apply

  assert {
    condition     = jsonencode({ service_account = google_cloud_run_v2_job.etl["gold-export"].template[0].template[0].service_account, env = { for env in google_cloud_run_v2_job.etl["gold-export"].template[0].template[0].containers[0].env : env.name => env.value } }) == jsonencode({ service_account = "gold-export@arkad-dev-516509.iam.gserviceaccount.com", env = { ARKAD_FILES_TABLE = "arkad-dev-516509.gold.files", ARKAD_FILES_BUCKET = "arkad-dev-516509-gold-files" } })
    error_message = "Got '${jsonencode(google_cloud_run_v2_job.etl["gold-export"].template[0].template[0].containers[0].env)}'."
  }
}

run "should_grant_service_account_user_on_gold_build_and_gold_export_for_deployer" {
  command = apply

  assert {
    condition     = jsonencode([for key in ["gold-build", "gold-export"] : "${google_service_account_iam_member.deployer_runtime_user[key].service_account_id} ${google_service_account_iam_member.deployer_runtime_user[key].role} ${google_service_account_iam_member.deployer_runtime_user[key].member}"]) == jsonencode(["projects/arkad-dev-516509/serviceAccounts/gold-build@arkad-dev-516509.iam.gserviceaccount.com roles/iam.serviceAccountUser serviceAccount:deployer@arkad-dev-516509.iam.gserviceaccount.com", "projects/arkad-dev-516509/serviceAccounts/gold-export@arkad-dev-516509.iam.gserviceaccount.com roles/iam.serviceAccountUser serviceAccount:deployer@arkad-dev-516509.iam.gserviceaccount.com"])
    error_message = "Got '${jsonencode(keys(google_service_account_iam_member.deployer_runtime_user))}'."
  }
}

run "should_grant_the_secret_manager_admin_role_for_deployer" {
  command = plan

  assert {
    condition     = contains(keys(google_project_iam_member.deployer), "roles/secretmanager.admin")
    error_message = "Got '${jsonencode(keys(google_project_iam_member.deployer))}'."
  }
}

run "should_hold_only_the_read_of_a_bucket_policy_for_the_bucket_policy_reader_role" {
  command = apply

  assert {
    condition     = jsonencode(google_project_iam_custom_role.bucket_policy_reader.permissions) == jsonencode(["storage.buckets.getIamPolicy"])
    error_message = "Got '${jsonencode(google_project_iam_custom_role.bucket_policy_reader.permissions)}'."
  }
}

run "should_limit_the_bucket_policy_reader_role_to_the_gold_files_for_planner" {
  command = apply

  assert {
    condition     = "${google_project_iam_member.planner_gold_files_policy_reader.role} ${google_project_iam_member.planner_gold_files_policy_reader.member} ${google_project_iam_member.planner_gold_files_policy_reader.condition[0].expression}" == "projects/arkad-dev-516509/roles/bucketPolicyReader serviceAccount:planner@arkad-dev-516509.iam.gserviceaccount.com resource.name == \"projects/_/buckets/arkad-dev-516509-gold-files\" || resource.name.startsWith(\"projects/_/buckets/arkad-dev-516509-gold-files/\")"
    error_message = "Got '${google_project_iam_member.planner_gold_files_policy_reader.role} ${google_project_iam_member.planner_gold_files_policy_reader.member} ${google_project_iam_member.planner_gold_files_policy_reader.condition[0].expression}'."
  }
}

run "should_grant_no_gold_role_when_agent_members_is_empty" {
  command = apply

  assert {
    condition     = length(google_bigquery_dataset_iam_member.agent_gold_reader) == 0
    error_message = "Got '${jsonencode(keys(google_bigquery_dataset_iam_member.agent_gold_reader))}'."
  }
}

run "should_grant_only_data_viewer_on_gold_when_agent_members_has_one_member" {
  command = apply

  variables {
    agent_members = ["serviceAccount:arkad-dev-agent@arkad-dev-516509.iam.gserviceaccount.com"]
  }

  assert {
    condition     = jsonencode([for binding in google_bigquery_dataset_iam_member.agent_gold_reader : "${binding.dataset_id} ${binding.role} ${binding.member}"]) == jsonencode(["gold roles/bigquery.dataViewer serviceAccount:arkad-dev-agent@arkad-dev-516509.iam.gserviceaccount.com"])
    error_message = "Got '${jsonencode(keys(google_bigquery_dataset_iam_member.agent_gold_reader))}'."
  }
}
