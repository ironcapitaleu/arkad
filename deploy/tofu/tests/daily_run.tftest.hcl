# Checks the steps of the workflow `daily-run`: their order, the stop on a failed step, the run that
# goes on and then fails after a `daily-filings` that failed only on dates without a daily index, the arguments
# of `gold-daily` and `gold-export`, and the call of the deploy hook. A workflow cannot run outside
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

run "should_run_gold_daily_then_gold_export_then_the_deploy_hook_after_silver_daily_for_daily_run" {
  command = plan

  assert {
    condition     = jsonencode([for step in yamldecode(google_workflows_workflow.data_path["daily-run"].source_contents).main.steps : keys(step)[0]]) == jsonencode(["init", "daily_filings", "silver_daily", "gold_daily", "read_build_id", "check_build_id", "gold_export", "check_gold_export", "read_deploy_hook", "trim_deploy_hook", "check_deploy_hook", "call_deploy_hook", "check_missing_daily_index", "check_benchmark", "done"])
    error_message = "Got '${jsonencode([for step in yamldecode(google_workflows_workflow.data_path["daily-run"].source_contents).main.steps : keys(step)[0]])}'."
  }
}

# The connector raises when the execution of `daily-filings` fails, so only a `try` reaches the exit
# code (STA-814). On every code but 3, and on an error without an execution, the `except` raises the
# connector error again. A failed read of the tasks raises its own error.
run "should_raise_the_error_of_daily_filings_again_unless_its_task_exited_with_the_missing_daily_index_code_for_daily_run" {
  command = plan

  assert {
    condition     = jsonencode([for step in yamldecode(google_workflows_workflow.data_path["daily-run"].source_contents).main.steps : step.daily_filings if contains(keys(step), "daily_filings")][0].except) == jsonencode({ as = "error", steps = [{ check_failed_execution = { switch = [{ condition = "$${default(map.get(error, [\"operation\", \"metadata\", \"name\"]), \"\") == \"\"}", steps = [{ raise_connector_error = { raise = "$${error}" } }] }] } }, { list_daily_filings_tasks = { args = { auth = { type = "OAuth2" }, url = "$${\"https://run.googleapis.com/v2/projects/\" + project + \"/locations/\" + location + \"/jobs/daily-filings/executions/\" + error.operation.metadata.name + \"/tasks\"}" }, call = "http.get", result = "daily_filings_tasks" } }, { read_daily_filings_exit_code = { assign = [{ daily_filings_exit_code = "$${default(map.get(daily_filings_tasks.body.tasks[0], [\"lastAttemptResult\", \"exitCode\"]), -1)}" }] } }, { check_daily_filings_exit_code = { switch = [{ condition = "$${daily_filings_exit_code != 3}", steps = [{ raise_daily_filings_error = { raise = "$${error}" } }] }] } }, { keep_failed_execution = { assign = [{ execution = "$${error.operation}" }, { missing_daily_index = true }] } }] })
    error_message = "Got '${jsonencode([for step in yamldecode(google_workflows_workflow.data_path["daily-run"].source_contents).main.steps : step.daily_filings if contains(keys(step), "daily_filings")])}'."
  }
}

# `daily-filings` reads the last 4 days, and the connector waits up to its longest timeout.
run "should_run_daily_filings_with_the_override_arkad_from_for_daily_run" {
  command = plan

  assert {
    condition     = jsonencode([for step in yamldecode(google_workflows_workflow.data_path["daily-run"].source_contents).main.steps : step.daily_filings.try if contains(keys(step), "daily_filings")][0]) == jsonencode({ args = { body = { overrides = { containerOverrides = [{ env = [{ name = "ARKAD_FROM", value = "yesterday-3" }] }] } }, connector_params = { timeout = 31536000 }, location = "$${location}", name = "$${\"namespaces/\" + project + \"/jobs/daily-filings\"}" }, call = "googleapis.run.v1.namespaces.jobs.run", result = "execution" })
    error_message = "Got '${jsonencode([for step in yamldecode(google_workflows_workflow.data_path["daily-run"].source_contents).main.steps : step.daily_filings.try if contains(keys(step), "daily_filings")])}'."
  }
}

# The binary and the workflow must agree on the code. The run reads the constant from `main.rs`.
run "should_use_the_exit_code_of_daily_filings_for_a_missing_daily_index_for_daily_run" {
  command = plan

  assert {
    condition     = [for handler in [for step in yamldecode(google_workflows_workflow.data_path["daily-run"].source_contents).main.steps : step.daily_filings if contains(keys(step), "daily_filings")][0].except.steps : handler.check_daily_filings_exit_code.switch[0].condition if contains(keys(handler), "check_daily_filings_exit_code")][0] == "$${daily_filings_exit_code != ${regex("const MISSING_DAILY_INDEX_EXIT_CODE: u8 = (\\d+);", file("${path.module}/../../sec/src/bin/daily_filings/main.rs"))[0]}}"
    error_message = "The exit code of the workflow differs from MISSING_DAILY_INDEX_EXIT_CODE in sec/src/bin/daily_filings/main.rs."
  }
}

# A run that went on after a missing daily index fails once the hook call is done, so the gap stays
# in the list of failed executions.
run "should_fail_after_the_deploy_hook_when_daily_filings_failed_only_on_missing_daily_indexes_for_daily_run" {
  command = plan

  assert {
    condition     = jsonencode([merge([for step in yamldecode(google_workflows_workflow.data_path["daily-run"].source_contents).main.steps : step.init.assign if contains(keys(step), "init")][0]...).missing_daily_index, [for step in yamldecode(google_workflows_workflow.data_path["daily-run"].source_contents).main.steps : step.check_missing_daily_index.switch if contains(keys(step), "check_missing_daily_index")][0]]) == jsonencode([false, [{ condition = "$${missing_daily_index}", steps = [{ raise_missing_daily_index = { raise = { context = { benchmark_not_passed = "$${benchmark_not_passed}", deploy_hook_code = "$${deploy_hook.code}", execution = "$${execution.metadata.name}", exit_code = "$${daily_filings_exit_code}", gold_export = "$${export.metadata.name}", job = "daily-filings" }, event = "missing_daily_index", message = "The job daily-filings failed only on dates without a daily index, so the run built and deployed the other dates" } } }] }]])
    error_message = "Got '${jsonencode([for step in yamldecode(google_workflows_workflow.data_path["daily-run"].source_contents).main.steps : step.check_missing_daily_index if contains(keys(step), "check_missing_daily_index")])}'."
  }
}

# On every code but 3, the run cannot tell that the release is complete, so it fails before the
# deploy hook.
run "should_raise_the_error_of_gold_export_again_unless_its_task_exited_with_the_benchmark_code_for_daily_run" {
  command = plan

  assert {
    condition     = jsonencode([for step in yamldecode(google_workflows_workflow.data_path["daily-run"].source_contents).main.steps : step.gold_export if contains(keys(step), "gold_export")][0].except) == jsonencode({ as = "error", steps = [{ check_failed_export = { switch = [{ condition = "$${default(map.get(error, [\"operation\", \"metadata\", \"name\"]), \"\") == \"\"}", steps = [{ raise_export_connector_error = { raise = "$${error}" } }] }] } }, { list_gold_export_tasks = { args = { auth = { type = "OAuth2" }, url = "$${\"https://run.googleapis.com/v2/projects/\" + project + \"/locations/\" + location + \"/jobs/gold-export/executions/\" + error.operation.metadata.name + \"/tasks\"}" }, call = "http.get", result = "gold_export_tasks" } }, { read_gold_export_exit_code = { assign = [{ gold_export_exit_code = "$${default(map.get(gold_export_tasks.body.tasks[0], [\"lastAttemptResult\", \"exitCode\"]), -1)}" }] } }, { check_gold_export_exit_code = { switch = [{ condition = "$${gold_export_exit_code != 3}", steps = [{ raise_gold_export_error = { raise = "$${error}" } }] }] } }, { keep_failed_export = { assign = [{ export = "$${error.operation}" }, { benchmark_not_passed = true }] } }] })
    error_message = "Got '${jsonencode([for step in yamldecode(google_workflows_workflow.data_path["daily-run"].source_contents).main.steps : step.gold_export if contains(keys(step), "gold_export")][0].except)}'."
  }
}

# The binary and the workflow must agree on the code. The run reads the constant from `main.rs`.
run "should_use_the_exit_code_of_gold_export_for_a_benchmark_that_did_not_pass_for_daily_run" {
  command = plan

  assert {
    condition     = [for handler in [for step in yamldecode(google_workflows_workflow.data_path["daily-run"].source_contents).main.steps : step.gold_export if contains(keys(step), "gold_export")][0].except.steps : handler.check_gold_export_exit_code.switch[0].condition if contains(keys(handler), "check_gold_export_exit_code")][0] == "$${gold_export_exit_code != ${regex("const BENCHMARK_NOT_PASSED_EXIT_CODE: u8 = (\\d+);", file("${path.module}/../../gold/src/bin/gold_export/main.rs"))[0]}}"
    error_message = "The exit code of the workflow differs from BENCHMARK_NOT_PASSED_EXIT_CODE in gold/src/bin/gold_export/main.rs."
  }
}

# The site gets the release, and the failed execution shows that a required benchmark did not pass.
run "should_fail_after_the_deploy_hook_when_the_benchmark_did_not_pass_for_daily_run" {
  command = plan

  assert {
    condition     = jsonencode([merge([for step in yamldecode(google_workflows_workflow.data_path["daily-run"].source_contents).main.steps : step.init if contains(keys(step), "init")][0].assign...).benchmark_not_passed, [for step in yamldecode(google_workflows_workflow.data_path["daily-run"].source_contents).main.steps : step.check_benchmark if contains(keys(step), "check_benchmark")][0].switch]) == jsonencode([false, [{ condition = "$${benchmark_not_passed}", steps = [{ raise_benchmark_not_passed = { raise = { context = { daily_filings = "$${execution.metadata.name}", deploy_hook_code = "$${deploy_hook.code}", execution = "$${export.metadata.name}", exit_code = "$${gold_export_exit_code}", job = "gold-export" }, event = "benchmark_not_passed", message = "The run deployed the release, but the release did not pass a required benchmark, or the job did not read its answer key" } } }] }]])
    error_message = "Got '${jsonencode([merge([for step in yamldecode(google_workflows_workflow.data_path["daily-run"].source_contents).main.steps : step.init if contains(keys(step), "init")][0].assign...).benchmark_not_passed, [for step in yamldecode(google_workflows_workflow.data_path["daily-run"].source_contents).main.steps : step.check_benchmark if contains(keys(step), "check_benchmark")][0].switch])}'."
  }
}

# A step that catches an error and goes on would let a later step run after a failed step. Only
# `daily_filings` and `gold_export`, on code 3, and `call_deploy_hook`, which raises its own error,
# catch an error.
run "should_catch_an_error_only_in_the_two_jobs_and_in_the_call_of_the_deploy_hook_for_daily_run" {
  command = plan

  assert {
    condition     = jsonencode([for step in yamldecode(google_workflows_workflow.data_path["daily-run"].source_contents).main.steps : keys(step)[0] if can(values(step)[0].except)]) == jsonencode(["daily_filings", "gold_export", "call_deploy_hook"])
    error_message = "Got '${jsonencode([for step in yamldecode(google_workflows_workflow.data_path["daily-run"].source_contents).main.steps : keys(step)[0] if can(values(step)[0].except)])}'."
  }
}

# A retry of the hook call would start a second build.
run "should_retry_no_step_for_daily_run" {
  command = plan

  assert {
    condition     = length(regexall("(?m)^\\s*-?\\s*retry:", google_workflows_workflow.data_path["daily-run"].source_contents)) == 0
    error_message = "Got '${jsonencode(regexall("(?m)^\\s*-?\\s*retry:.*", google_workflows_workflow.data_path["daily-run"].source_contents))}'."
  }
}

run "should_pass_its_own_execution_id_as_parent_execution_to_gold_daily_for_daily_run" {
  command = plan

  assert {
    condition     = jsonencode([merge(yamldecode(google_workflows_workflow.data_path["daily-run"].source_contents).main.steps[0].init.assign...).execution_id, [for step in yamldecode(google_workflows_workflow.data_path["daily-run"].source_contents).main.steps : step.gold_daily.args if contains(keys(step), "gold_daily")][0]]) == jsonencode(["$${sys.get_env(\"GOOGLE_CLOUD_WORKFLOW_EXECUTION_ID\")}", { argument = { parent_execution = "$${execution_id}" }, connector_params = { timeout = 31536000 }, location = "$${location}", project_id = "$${project}", workflow_id = "gold-daily" }])
    error_message = "Got '${jsonencode([for step in yamldecode(google_workflows_workflow.data_path["daily-run"].source_contents).main.steps : step.gold_daily.args if contains(keys(step), "gold_daily")])}'."
  }
}

run "should_fail_when_gold_daily_returns_no_build_id_for_daily_run" {
  command = plan

  assert {
    condition     = jsonencode([for step in yamldecode(google_workflows_workflow.data_path["daily-run"].source_contents).main.steps : values(step)[0] if contains(keys(step), "read_build_id") || contains(keys(step), "check_build_id")]) == jsonencode([{ assign = [{ build_id = "$${map.get(gold, \"build_id\")}" }] }, { switch = [{ condition = "$${get_type(build_id) != \"string\" or build_id == \"\"}", steps = [{ raise_missing_build_id = { raise = { event = "missing_build_id", message = "The result of the workflow gold-daily holds no build_id" } } }] }] }])
    error_message = "Got '${jsonencode([for step in yamldecode(google_workflows_workflow.data_path["daily-run"].source_contents).main.steps : step if contains(keys(step), "read_build_id") || contains(keys(step), "check_build_id")])}'."
  }
}

run "should_run_gold_export_with_the_build_id_as_the_override_gold_build_id_for_daily_run" {
  command = plan

  assert {
    condition     = jsonencode([for step in yamldecode(google_workflows_workflow.data_path["daily-run"].source_contents).main.steps : step.gold_export.try.args if contains(keys(step), "gold_export")][0]) == jsonencode({ body = { overrides = { containerOverrides = [{ env = [{ name = "GOLD_BUILD_ID", value = "$${build_id}" }] }] } }, connector_params = { timeout = 31536000 }, location = "$${location}", name = "$${\"namespaces/\" + project + \"/jobs/gold-export\"}" })
    error_message = "Got '${jsonencode([for step in yamldecode(google_workflows_workflow.data_path["daily-run"].source_contents).main.steps : step.gold_export.try.args if contains(keys(step), "gold_export")])}'."
  }
}

# The connector raises when the execution fails. The check guards an execution that ends without a
# succeeded task.
run "should_fail_before_the_deploy_hook_when_gold_export_does_not_succeed_for_daily_run" {
  command = plan

  assert {
    condition     = jsonencode([for step in yamldecode(google_workflows_workflow.data_path["daily-run"].source_contents).main.steps : step.check_gold_export.switch if contains(keys(step), "check_gold_export")][0]) == jsonencode([{ condition = "$${not(benchmark_not_passed) and default(map.get(export, [\"status\", \"succeededCount\"]), 0) != 1}", steps = [{ raise_failed_gold_export = { raise = { context = { failed_tasks = "$${default(map.get(export, [\"status\", \"failedCount\"]), 0)}", job = "gold-export" }, event = "job_execution_failed", message = "The execution of the Cloud Run job gold-export did not succeed" } } }] }])
    error_message = "Got '${jsonencode([for step in yamldecode(google_workflows_workflow.data_path["daily-run"].source_contents).main.steps : step.check_gold_export if contains(keys(step), "check_gold_export")])}'."
  }
}

run "should_read_the_latest_version_of_the_secret_pages_deploy_hook_for_daily_run" {
  command = plan

  assert {
    condition     = jsonencode([for step in yamldecode(google_workflows_workflow.data_path["daily-run"].source_contents).main.steps : step.read_deploy_hook if contains(keys(step), "read_deploy_hook")][0]) == jsonencode({ args = { project_id = "$${project}", secret_id = google_secret_manager_secret.pages_deploy_hook.secret_id, version = "latest" }, call = "googleapis.secretmanager.v1.projects.secrets.versions.accessString", result = "deploy_hook_secret" })
    error_message = "Got '${jsonencode([for step in yamldecode(google_workflows_workflow.data_path["daily-run"].source_contents).main.steps : step.read_deploy_hook if contains(keys(step), "read_deploy_hook")])}'."
  }
}

run "should_remove_whitespace_at_the_end_of_the_secret_before_the_check_for_daily_run" {
  command = plan

  assert {
    condition     = jsonencode([for step in yamldecode(google_workflows_workflow.data_path["daily-run"].source_contents).main.steps : step.trim_deploy_hook if contains(keys(step), "trim_deploy_hook")][0]) == jsonencode({ assign = [{ deploy_hook_url = "$${text.replace_all_regex(deploy_hook_secret, \"\\\\s+$\", \"\")}" }] })
    error_message = "Got '${jsonencode([for step in yamldecode(google_workflows_workflow.data_path["daily-run"].source_contents).main.steps : step.trim_deploy_hook if contains(keys(step), "trim_deploy_hook")])}'."
  }
}

# `echo` adds a newline to a stored value. Workflows and `replace` both use RE2, so the run applies
# the pattern of `trim_deploy_hook`, then the pattern of `check_deploy_hook`, to such a value.
run "should_accept_a_secret_with_a_newline_at_the_end_for_daily_run" {
  command = plan

  assert {
    condition = can(regex(
      replace(regex("match_regex\\(deploy_hook_url, \"(.*)\"\\)", [for step in yamldecode(google_workflows_workflow.data_path["daily-run"].source_contents).main.steps : step.check_deploy_hook.switch[0].condition if contains(keys(step), "check_deploy_hook")][0])[0], "\\\\", "\\"),
      replace("https://api.cloudflare.com/client/v4/pages/webhooks/deploy_hooks/5d1afd45-8f14-4ebd-b9c2-557fb46f0a27\n", "/${replace(regex("replace_all_regex\\(deploy_hook_secret, \"(.*)\", \"\"\\)", [for step in yamldecode(google_workflows_workflow.data_path["daily-run"].source_contents).main.steps : step.trim_deploy_hook.assign[0].deploy_hook_url if contains(keys(step), "trim_deploy_hook")][0])[0], "\\\\", "\\")}/", "")
    ))
    error_message = "The check of the workflow rejects the URL after the trim."
  }
}

# The workflow evaluates the regular expression with RE2. The run checks it with the same anchors.
run "should_accept_only_a_url_of_a_pages_deploy_hook_of_the_cloudflare_api_for_daily_run" {
  command = plan

  assert {
    condition     = [for step in yamldecode(google_workflows_workflow.data_path["daily-run"].source_contents).main.steps : step.check_deploy_hook.switch[0].condition if contains(keys(step), "check_deploy_hook")][0] == "$${not(text.match_regex(deploy_hook_url, \"^https://api\\\\.cloudflare\\\\.com/client/v4/pages/webhooks/deploy_hooks/[A-Za-z0-9-]+$\"))}"
    error_message = "Got '${jsonencode([for step in yamldecode(google_workflows_workflow.data_path["daily-run"].source_contents).main.steps : step.check_deploy_hook if contains(keys(step), "check_deploy_hook")])}'."
  }
}

run "should_post_once_to_the_deploy_hook_and_raise_only_the_status_code_on_an_error_for_daily_run" {
  command = plan

  assert {
    condition     = jsonencode([for step in yamldecode(google_workflows_workflow.data_path["daily-run"].source_contents).main.steps : step.call_deploy_hook if contains(keys(step), "call_deploy_hook")][0]) == jsonencode({ except = { as = "error", steps = [{ raise_failed_deploy_hook = { raise = { context = { code = "$${default(map.get(error, \"code\"), 0)}" }, event = "deploy_hook_failed", message = "The call of the Pages deploy hook did not succeed" } } }] }, try = { args = { timeout = 60, url = "$${deploy_hook_url}" }, call = "http.post", result = "deploy_hook" } })
    error_message = "Got '${jsonencode([for step in yamldecode(google_workflows_workflow.data_path["daily-run"].source_contents).main.steps : step.call_deploy_hook if contains(keys(step), "call_deploy_hook")])}'."
  }
}

# The result of an execution is visible to each reader of the workflow, so it holds no URL of the hook.
run "should_return_the_results_of_the_steps_without_the_url_of_the_hook_for_daily_run" {
  command = plan

  assert {
    condition     = jsonencode([for step in yamldecode(google_workflows_workflow.data_path["daily-run"].source_contents).main.steps : step.done["return"] if contains(keys(step), "done")][0]) == jsonencode({ daily_filings = "$${execution.metadata.name}", deploy_hook_code = "$${deploy_hook.code}", gold = "$${gold}", gold_export = "$${export.metadata.name}", silver = "$${silver}" })
    error_message = "Got '${jsonencode([for step in yamldecode(google_workflows_workflow.data_path["daily-run"].source_contents).main.steps : step.done["return"] if contains(keys(step), "done")])}'."
  }
}
