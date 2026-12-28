# Checks the steps of the workflow `gold-daily`: their order, the stop on the first failure, the
# mode of `refresh_mirror`, and the `maximumBytesBilled` of each job. A workflow cannot run outside
# GCP, so each run reads the decoded YAML of the workflow. The mock provider needs no credentials:
# run `tofu init -backend=false` and `tofu test` in `deploy/tofu/`.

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
      email  = "sa@arkad-dev-516509.iam.gserviceaccount.com"
    }
  }

  mock_resource "google_project_iam_custom_role" {
    defaults = {
      name = "projects/arkad-dev-516509/roles/leaseDeleter"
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

run "should_run_the_steps_of_main_in_the_daily_order_for_gold_daily" {
  command = plan

  assert {
    condition     = jsonencode([for step in yamldecode(google_workflows_workflow.data_path["gold-daily"].source_contents).main.steps : keys(step)[0]]) == jsonencode(["init", "default_input", "read_full", "check_full", "choose_mode", "check_concurrent_runs", "load_company_tickers", "keep_load_result", "keep_load", "build_mirror_standardized_facts", "keep_mirror_standardized_facts", "build_mirror_filings", "keep_mirror_filings", "refresh_mirror", "keep_refresh_mirror", "build_mirror_member_labels", "keep_mirror_member_labels", "build_mirror_segment_axes", "keep_mirror_segment_axes", "build_mirror_filing_templates", "keep_mirror_filing_templates", "build_mirror_not_reported", "keep_mirror_not_reported", "build_output_tables", "done"])
    error_message = "Got '${jsonencode([for step in yamldecode(google_workflows_workflow.data_path["gold-daily"].source_contents).main.steps : keys(step)[0]])}'."
  }
}

run "should_build_the_output_tables_in_the_daily_order_for_gold_daily" {
  command = plan

  assert {
    condition     = jsonencode(merge(yamldecode(google_workflows_workflow.data_path["gold-daily"].source_contents).main.steps[0].init.assign...).output_tables) == jsonencode(["tickers", "companies", "filings", "statement_periods", "statement_lines", "split_events", "shares", "per_share_lines", "metrics", "screener", "segments", "share_counts", "line_facts", "customers", "files"])
    error_message = "Got '${jsonencode(merge(yamldecode(google_workflows_workflow.data_path["gold-daily"].source_contents).main.steps[0].init.assign...).output_tables)}'."
  }
}

run "should_call_the_build_procedure_of_each_output_table_in_the_loop_for_gold_daily" {
  command = plan

  assert {
    condition     = jsonencode(yamldecode(google_workflows_workflow.data_path["gold-daily"].source_contents).main.steps[23].build_output_tables["for"]) == jsonencode({ in = "$${output_tables}", steps = [{ build_table = { args = { build_id = "$${build_id}", location = "$${location}", max_bytes_billed = "$${table_max_bytes_billed}", project = "$${project}", statement = "$${\"CALL `\" + gold + \".build_\" + table + \"`()\"}", step = "$${\"build_\" + table}" }, call = "call_procedure", result = "step_result" } }, { keep_table = { assign = [{ results = "$${list.concat(results, [step_result])}" }] } }], value = "table" })
    error_message = "Got '${jsonencode(yamldecode(google_workflows_workflow.data_path["gold-daily"].source_contents).main.steps[23].build_output_tables["for"])}'."
  }
}

run "should_call_only_a_procedure_that_opentofu_creates_for_gold_daily" {
  command = plan

  assert {
    condition     = jsonencode(sort(concat([for match in regexall("CALL `\" \\+ gold \\+ \"\\.(\\w+)`", google_workflows_workflow.data_path["gold-daily"].source_contents) : match[0]], [for table in merge(yamldecode(google_workflows_workflow.data_path["gold-daily"].source_contents).main.steps[0].init.assign...).output_tables : "build_${table}"]))) == jsonencode(sort(concat([for routine in google_bigquery_routine.gold_build : routine.routine_id], [google_bigquery_routine.gold_refresh_mirror.routine_id])))
    error_message = "The workflow calls '${jsonencode(sort(concat([for match in regexall("CALL `\" \\+ gold \\+ \"\\.(\\w+)`", google_workflows_workflow.data_path["gold-daily"].source_contents) : match[0]], [for table in merge(yamldecode(google_workflows_workflow.data_path["gold-daily"].source_contents).main.steps[0].init.assign...).output_tables : "build_${table}"])))}'. OpenTofu creates '${jsonencode(sort(concat([for routine in google_bigquery_routine.gold_build : routine.routine_id], [google_bigquery_routine.gold_refresh_mirror.routine_id])))}'."
  }
}

# A step that catches no error ends the run at the first failed step, so no later step runs.
run "should_catch_no_error_for_gold_daily" {
  command = plan

  assert {
    condition     = length(regexall("(?m)^\\s*-?\\s*(try|except|retry):", google_workflows_workflow.data_path["gold-daily"].source_contents)) == 0
    error_message = "Got '${jsonencode(regexall("(?m)^\\s*-?\\s*(try|except|retry):.*$", google_workflows_workflow.data_path["gold-daily"].source_contents))}'."
  }
}

# The workflow holds two BigQuery calls: the load job and the query job of `call_procedure`.
run "should_check_the_error_of_every_bigquery_job_for_gold_daily" {
  command = plan

  assert {
    condition     = jsonencode([length(regexall("call: googleapis\\.bigquery\\.v2\\.jobs\\.insert\\n(?:.*\\n)*?\\s*result: job\\n\\s*- \\w+:\\n\\s*call: job_result\\n", google_workflows_workflow.data_path["gold-daily"].source_contents)), length(regexall("call: googleapis\\.bigquery\\.v2\\.", google_workflows_workflow.data_path["gold-daily"].source_contents))]) == jsonencode([2, 2])
    error_message = "Got '${jsonencode([length(regexall("call: googleapis\\.bigquery\\.v2\\.jobs\\.insert\\n(?:.*\\n)*?\\s*result: job\\n\\s*- \\w+:\\n\\s*call: job_result\\n", google_workflows_workflow.data_path["gold-daily"].source_contents)), length(regexall("call: googleapis\\.bigquery\\.v2\\.", google_workflows_workflow.data_path["gold-daily"].source_contents))])}' as the jobs with a check and all BigQuery calls."
  }
}

run "should_raise_when_the_job_holds_an_error_result_for_gold_daily" {
  command = plan

  assert {
    condition     = jsonencode(yamldecode(google_workflows_workflow.data_path["gold-daily"].source_contents).job_result.steps[0].check_error.switch) == jsonencode([{ condition = "$${map.get(job, [\"status\", \"errorResult\"]) != null}", steps = [{ raise_failed_job = { raise = { event = "bigquery_job_failed", message = "$${\"The BigQuery job of the step \" + step + \" failed. \" + json.encode_to_string(job.status.errorResult)}" } } }] }])
    error_message = "Got '${jsonencode(yamldecode(google_workflows_workflow.data_path["gold-daily"].source_contents).job_result.steps[0].check_error.switch)}'."
  }
}

run "should_call_refresh_mirror_in_mode_full_only_when_full_is_true_for_gold_daily" {
  command = plan

  assert {
    condition     = jsonencode(yamldecode(google_workflows_workflow.data_path["gold-daily"].source_contents).main.steps[4].choose_mode.switch) == jsonencode([{ condition = "$${full}", steps = [{ full_mode = { assign = [{ mode = "full" }, { refresh_max_bytes_billed = "$${full_max_bytes_billed}" }] } }] }, { condition = true, steps = [{ daily_mode = { assign = [{ mode = "daily" }, { refresh_max_bytes_billed = "$${staging_max_bytes_billed}" }] } }] }])
    error_message = "Got '${jsonencode(yamldecode(google_workflows_workflow.data_path["gold-daily"].source_contents).main.steps[4].choose_mode.switch)}'."
  }
}

run "should_fail_when_full_is_not_a_boolean_for_gold_daily" {
  command = plan

  assert {
    condition     = jsonencode([for step in yamldecode(google_workflows_workflow.data_path["gold-daily"].source_contents).main.steps : step if contains(keys(step), "read_full") || contains(keys(step), "check_full")]) == jsonencode([{ read_full = { assign = [{ full = "$${default(map.get(input, \"full\"), false)}" }, { parent_execution = "$${map.get(input, \"parent_execution\")}" }] } }, { check_full = { switch = [{ condition = "$${get_type(full) != \"boolean\"}", steps = [{ raise_invalid_full = { raise = { event = "invalid_full_argument", message = "$${\"The argument full is \" + json.encode_to_string(full) + \", not true or false\"}" } } }] }] } }])
    error_message = "Got '${jsonencode([for step in yamldecode(google_workflows_workflow.data_path["gold-daily"].source_contents).main.steps : step if contains(keys(step), "read_full") || contains(keys(step), "check_full")])}'."
  }
}

run "should_set_20_gb_for_staging_140_gb_for_full_and_10_gb_for_a_table_for_gold_daily" {
  command = plan

  assert {
    condition     = jsonencode([for name in ["staging_max_bytes_billed", "full_max_bytes_billed", "table_max_bytes_billed"] : merge(yamldecode(google_workflows_workflow.data_path["gold-daily"].source_contents).main.steps[0].init.assign...)[name]]) == jsonencode(["20000000000", "140000000000", "10000000000"])
    error_message = "Got '${jsonencode([for name in ["staging_max_bytes_billed", "full_max_bytes_billed", "table_max_bytes_billed"] : merge(yamldecode(google_workflows_workflow.data_path["gold-daily"].source_contents).main.steps[0].init.assign...)[name]])}'."
  }
}

run "should_cap_each_staging_step_with_its_limit_for_gold_daily" {
  command = plan

  assert {
    condition     = jsonencode({ for step in yamldecode(google_workflows_workflow.data_path["gold-daily"].source_contents).main.steps : keys(step)[0] => [values(step)[0].args.statement, values(step)[0].args.max_bytes_billed] if try(values(step)[0].call, "") == "call_procedure" }) == jsonencode({ build_mirror_filing_templates = ["$${\"CALL `\" + gold + \".build_mirror_filing_templates`()\"}", "$${staging_max_bytes_billed}"], build_mirror_filings = ["$${\"CALL `\" + gold + \".build_mirror_filings`()\"}", "$${staging_max_bytes_billed}"], build_mirror_member_labels = ["$${\"CALL `\" + gold + \".build_mirror_member_labels`()\"}", "$${staging_max_bytes_billed}"], build_mirror_not_reported = ["$${\"CALL `\" + gold + \".build_mirror_not_reported`()\"}", "$${staging_max_bytes_billed}"], build_mirror_segment_axes = ["$${\"CALL `\" + gold + \".build_mirror_segment_axes`()\"}", "$${staging_max_bytes_billed}"], build_mirror_standardized_facts = ["$${\"CALL `\" + gold + \".build_mirror_standardized_facts`()\"}", "$${staging_max_bytes_billed}"], refresh_mirror = ["$${\"CALL `\" + gold + \".refresh_mirror`('\" + mode + \"', '\" + build_id + \"')\"}", "$${refresh_max_bytes_billed}"] })
    error_message = "Got '${jsonencode({ for step in yamldecode(google_workflows_workflow.data_path["gold-daily"].source_contents).main.steps : keys(step)[0] => [values(step)[0].args.statement, values(step)[0].args.max_bytes_billed] if try(values(step)[0].call, "") == "call_procedure" })}'."
  }
}

run "should_pass_the_limit_and_the_statement_to_the_query_job_for_gold_daily" {
  command = plan

  assert {
    condition     = jsonencode(yamldecode(google_workflows_workflow.data_path["gold-daily"].source_contents).call_procedure.steps[0].insert.args.body.configuration) == jsonencode({ labels = { gold_build_id = "$${build_id}", gold_step = "$${step}" }, query = { maximumBytesBilled = "$${max_bytes_billed}", query = "$${statement}", useLegacySql = false } })
    error_message = "Got '${jsonencode(yamldecode(google_workflows_workflow.data_path["gold-daily"].source_contents).call_procedure.steps[0].insert.args.body.configuration)}'."
  }
}

run "should_skip_its_own_execution_and_its_parent_in_the_check_of_concurrent_runs_for_gold_daily" {
  command = plan

  assert {
    condition     = jsonencode(yamldecode(google_workflows_workflow.data_path["gold-daily"].source_contents).main.steps[5].check_concurrent_runs.args.skipped) == jsonencode(["$${build_id}", "$${parent_execution}"])
    error_message = "Got '${jsonencode(yamldecode(google_workflows_workflow.data_path["gold-daily"].source_contents).main.steps[5].check_concurrent_runs.args.skipped)}'."
  }
}

run "should_list_the_active_executions_of_gold_daily_and_daily_run_for_gold_daily" {
  command = plan

  assert {
    condition     = jsonencode([yamldecode(google_workflows_workflow.data_path["gold-daily"].source_contents).check_concurrent_runs.steps[1].list_workflows["for"]["in"], yamldecode(google_workflows_workflow.data_path["gold-daily"].source_contents).check_concurrent_runs.steps[1].list_workflows["for"].steps[0].list_active.args.filter]) == jsonencode([["gold-daily", "daily-run"], "state=\"ACTIVE\""])
    error_message = "Got '${jsonencode(yamldecode(google_workflows_workflow.data_path["gold-daily"].source_contents).check_concurrent_runs.steps[1].list_workflows["for"])}'."
  }
}

run "should_replace_mirror_company_tickers_with_the_raw_tickers_file_for_gold_daily" {
  command = plan

  assert {
    condition     = jsonencode([merge(yamldecode(google_workflows_workflow.data_path["gold-daily"].source_contents).main.steps[0].init.assign...).tickers_uri, yamldecode(google_workflows_workflow.data_path["gold-daily"].source_contents).main.steps[6].load_company_tickers.args.body.configuration.load]) == jsonencode(["$${\"gs://\" + project + \"-raw/sec/company_tickers/latest.json\"}", { createDisposition = "CREATE_NEVER", destinationTable = { datasetId = "gold", projectId = "$${project}", tableId = "mirror_company_tickers" }, encoding = "UTF-8", fieldDelimiter = "\t", quote = "", schema = { fields = [{ mode = "NULLABLE", name = "body", type = "STRING" }] }, sourceFormat = "CSV", sourceUris = ["$${tickers_uri}"], writeDisposition = "WRITE_TRUNCATE" }])
    error_message = "Got '${jsonencode(yamldecode(google_workflows_workflow.data_path["gold-daily"].source_contents).main.steps[6].load_company_tickers.args.body.configuration.load)}'."
  }
}

run "should_return_the_build_id_the_mode_and_the_bytes_billed_of_each_step_for_gold_daily" {
  command = plan

  assert {
    condition     = jsonencode([yamldecode(google_workflows_workflow.data_path["gold-daily"].source_contents).main.steps[24].done["return"], yamldecode(google_workflows_workflow.data_path["gold-daily"].source_contents).job_result.steps[1].done["return"]]) == jsonencode([{ build_id = "$${build_id}", mode = "$${mode}", steps = "$${results}" }, { bytes_billed = "$${int(default(map.get(job, [\"statistics\", \"query\", \"totalBytesBilled\"]), \"0\"))}", job_id = "$${job.jobReference.jobId}", step = "$${step}" }])
    error_message = "Got '${jsonencode([yamldecode(google_workflows_workflow.data_path["gold-daily"].source_contents).main.steps[24].done["return"], yamldecode(google_workflows_workflow.data_path["gold-daily"].source_contents).job_result.steps[1].done["return"]])}'."
  }
}

run "should_use_the_execution_id_as_the_build_id_for_gold_daily" {
  command = plan

  assert {
    condition     = merge(yamldecode(google_workflows_workflow.data_path["gold-daily"].source_contents).main.steps[0].init.assign...).build_id == "$${sys.get_env(\"GOOGLE_CLOUD_WORKFLOW_EXECUTION_ID\")}"
    error_message = "Got '${merge(yamldecode(google_workflows_workflow.data_path["gold-daily"].source_contents).main.steps[0].init.assign...).build_id}'."
  }
}

# A run with no argument gets `input == null`. `map.get` fails on null, so the run must replace it.
run "should_replace_a_null_input_with_an_empty_map_for_gold_daily" {
  command = plan

  assert {
    condition     = jsonencode(yamldecode(google_workflows_workflow.data_path["gold-daily"].source_contents).main.steps[1].default_input.switch) == jsonencode([{ condition = "$${input == null}", steps = [{ empty_input = { assign = [{ input = {} }] } }] }])
    error_message = "Got '${jsonencode(yamldecode(google_workflows_workflow.data_path["gold-daily"].source_contents).main.steps[1].default_input.switch)}'."
  }
}
