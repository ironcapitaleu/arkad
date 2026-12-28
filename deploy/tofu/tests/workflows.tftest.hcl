# Checks the workflows, their accounts and roles, and the schedule of the daily run. The mock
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

  mock_resource "google_project_iam_custom_role" {
    defaults = {
      name = "projects/arkad-dev-516509/roles/leaseDeleter"
    }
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
  target = google_service_account.gold_build
  values = {
    email  = "gold-build@arkad-dev-516509.iam.gserviceaccount.com"
    name   = "projects/arkad-dev-516509/serviceAccounts/gold-build@arkad-dev-516509.iam.gserviceaccount.com"
    member = "serviceAccount:gold-build@arkad-dev-516509.iam.gserviceaccount.com"
  }
}

override_resource {
  target = google_service_account.scheduler_runtime
  values = {
    email  = "scheduler-runtime@arkad-dev-516509.iam.gserviceaccount.com"
    name   = "projects/arkad-dev-516509/serviceAccounts/scheduler-runtime@arkad-dev-516509.iam.gserviceaccount.com"
    member = "serviceAccount:scheduler-runtime@arkad-dev-516509.iam.gserviceaccount.com"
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

run "should_deploy_one_workflow_for_every_file_of_deploy_workflows" {
  command = apply

  assert {
    condition     = jsonencode(sort([for workflow in google_workflows_workflow.data_path : workflow.name])) == jsonencode(sort([for file in fileset("${path.module}/../workflows", "*.yaml") : trimsuffix(file, ".yaml")]))
    error_message = "Got '${jsonencode([for workflow in google_workflows_workflow.data_path : workflow.name])}'."
  }
}

run "should_take_the_source_from_the_file_of_its_name_for_every_workflow" {
  command = apply

  assert {
    condition     = alltrue([for name, workflow in google_workflows_workflow.data_path : workflow.source_contents == file("${path.module}/../workflows/${name}.yaml")])
    error_message = "Got '${jsonencode([for name, workflow in google_workflows_workflow.data_path : name if workflow.source_contents != file("${path.module}/../workflows/${name}.yaml")])}'."
  }
}

run "should_place_every_workflow_in_the_region" {
  command = apply

  assert {
    condition     = alltrue([for workflow in google_workflows_workflow.data_path : workflow.region == "europe-west6"])
    error_message = "Got '${jsonencode([for workflow in google_workflows_workflow.data_path : workflow.region])}'."
  }
}

run "should_run_as_gold_build_for_gold_daily_and_as_workflow_runtime_for_every_other_workflow" {
  command = apply

  assert {
    condition     = jsonencode({ for name, workflow in google_workflows_workflow.data_path : name => workflow.service_account }) == jsonencode({ daily-run = "workflow-runtime@arkad-dev-516509.iam.gserviceaccount.com", gold-daily = "gold-build@arkad-dev-516509.iam.gserviceaccount.com", leased-job = "workflow-runtime@arkad-dev-516509.iam.gserviceaccount.com", silver-backfill = "workflow-runtime@arkad-dev-516509.iam.gserviceaccount.com", silver-daily = "workflow-runtime@arkad-dev-516509.iam.gserviceaccount.com" })
    error_message = "Got '${jsonencode({ for name, workflow in google_workflows_workflow.data_path : name => workflow.service_account })}'."
  }
}

run "should_set_the_control_bucket_for_leased_job_only" {
  command = apply

  assert {
    condition     = jsonencode({ for name, workflow in google_workflows_workflow.data_path : name => workflow.user_env_vars if length(coalesce(workflow.user_env_vars, {})) > 0 }) == jsonencode({ leased-job = { ARKAD_CONTROL_BUCKET = "arkad-dev-516509-control" } })
    error_message = "Got '${jsonencode({ for name, workflow in google_workflows_workflow.data_path : name => workflow.user_env_vars })}'."
  }
}

run "should_grant_exactly_the_log_run_and_invoker_roles_for_workflow_runtime" {
  command = apply

  assert {
    condition     = jsonencode(sort(keys(google_project_iam_member.workflow_runtime))) == jsonencode(["roles/logging.logWriter", "roles/run.jobsExecutorWithOverrides", "roles/workflows.invoker"])
    error_message = "Got '${jsonencode(keys(google_project_iam_member.workflow_runtime))}'."
  }
}

run "should_grant_only_object_viewer_on_the_control_bucket_for_workflow_runtime" {
  command = apply

  assert {
    condition     = jsonencode([for key, binding in google_project_iam_member.runtime_bucket : "${key} ${binding.role}" if binding.member == "serviceAccount:workflow-runtime@arkad-dev-516509.iam.gserviceaccount.com"]) == jsonencode(["workflow-runtime control roles/storage.objectViewer"])
    error_message = "Got '${jsonencode(keys(google_project_iam_member.runtime_bucket))}'."
  }
}

run "should_hold_only_the_object_delete_for_the_lease_deleter_role" {
  command = apply

  assert {
    condition     = jsonencode(google_project_iam_custom_role.lease_deleter.permissions) == jsonencode(["storage.objects.delete"])
    error_message = "Got '${jsonencode(google_project_iam_custom_role.lease_deleter.permissions)}'."
  }
}

run "should_hold_only_the_reads_of_a_job_an_execution_and_its_tasks_for_the_job_reader_role" {
  command = apply

  assert {
    condition     = jsonencode(google_project_iam_custom_role.job_reader.permissions) == jsonencode(["run.executions.get", "run.jobs.get", "run.tasks.list"])
    error_message = "Got '${jsonencode(google_project_iam_custom_role.job_reader.permissions)}'."
  }
}

run "should_grant_the_job_reader_role_for_workflow_runtime" {
  command = apply

  assert {
    condition     = "${google_project_iam_member.workflow_runtime_job_reader.role} ${google_project_iam_member.workflow_runtime_job_reader.member}" == "${google_project_iam_custom_role.job_reader.name} serviceAccount:workflow-runtime@arkad-dev-516509.iam.gserviceaccount.com"
    error_message = "Got '${google_project_iam_member.workflow_runtime_job_reader.role} ${google_project_iam_member.workflow_runtime_job_reader.member}'."
  }
}

run "should_limit_the_lease_delete_to_the_leases_of_the_control_bucket_for_workflow_runtime" {
  command = apply

  assert {
    condition     = google_project_iam_member.workflow_runtime_lease_deleter.condition[0].expression == "resource.name.startsWith(\"projects/_/buckets/arkad-dev-516509-control/objects/leases/\")"
    error_message = "Got '${google_project_iam_member.workflow_runtime_lease_deleter.condition[0].expression}'."
  }
}

run "should_start_daily_run_at_07_13_utc" {
  command = apply

  assert {
    condition     = "${google_cloud_scheduler_job.daily_run.schedule} ${google_cloud_scheduler_job.daily_run.time_zone}" == "13 7 * * * Etc/UTC"
    error_message = "Got '${"${google_cloud_scheduler_job.daily_run.schedule} ${google_cloud_scheduler_job.daily_run.time_zone}"}'."
  }
}

run "should_create_an_execution_of_daily_run_as_scheduler_runtime" {
  command = apply

  assert {
    condition     = "${google_cloud_scheduler_job.daily_run.http_target[0].http_method} ${google_cloud_scheduler_job.daily_run.http_target[0].uri} ${google_cloud_scheduler_job.daily_run.http_target[0].oauth_token[0].service_account_email}" == "POST https://workflowexecutions.googleapis.com/v1/projects/arkad-dev-516509/locations/europe-west6/workflows/daily-run/executions scheduler-runtime@arkad-dev-516509.iam.gserviceaccount.com"
    error_message = "Got '${"${google_cloud_scheduler_job.daily_run.http_target[0].http_method} ${google_cloud_scheduler_job.daily_run.http_target[0].uri} ${google_cloud_scheduler_job.daily_run.http_target[0].oauth_token[0].service_account_email}"}'."
  }
}

run "should_grant_only_the_workflows_invoker_role_for_scheduler_runtime" {
  command = apply

  assert {
    condition     = jsonencode(sort(concat([for binding in [google_project_iam_member.scheduler_runtime_invoker, google_project_iam_member.workflow_runtime_job_reader, google_project_iam_member.workflow_runtime_lease_deleter, google_project_iam_member.planner_viewer, google_project_iam_member.planner_state_reader, google_project_iam_member.deployer_state_writer] : binding.role if binding.member == "serviceAccount:scheduler-runtime@arkad-dev-516509.iam.gserviceaccount.com"], [for binding in concat(values(google_project_iam_member.workflow_runtime), values(google_project_iam_member.runtime_bucket), values(google_project_iam_member.agent_bucket), values(google_project_iam_member.deployer)) : binding.role if binding.member == "serviceAccount:scheduler-runtime@arkad-dev-516509.iam.gserviceaccount.com"]))) == jsonencode(["roles/workflows.invoker"])
    error_message = "Got '${jsonencode(sort(concat([for binding in [google_project_iam_member.scheduler_runtime_invoker, google_project_iam_member.workflow_runtime_job_reader, google_project_iam_member.workflow_runtime_lease_deleter, google_project_iam_member.planner_viewer, google_project_iam_member.planner_state_reader, google_project_iam_member.deployer_state_writer] : binding.role if binding.member == "serviceAccount:scheduler-runtime@arkad-dev-516509.iam.gserviceaccount.com"], [for binding in concat(values(google_project_iam_member.workflow_runtime), values(google_project_iam_member.runtime_bucket), values(google_project_iam_member.agent_bucket), values(google_project_iam_member.deployer)) : binding.role if binding.member == "serviceAccount:scheduler-runtime@arkad-dev-516509.iam.gserviceaccount.com"])))}'."
  }
}

run "should_grant_the_admin_roles_of_workflows_schedules_and_custom_roles_for_deployer" {
  command = plan

  assert {
    condition     = length(setintersection(keys(google_project_iam_member.deployer), ["roles/cloudscheduler.admin", "roles/iam.roleAdmin", "roles/workflows.admin"])) == 3
    error_message = "Got '${jsonencode(keys(google_project_iam_member.deployer))}'."
  }
}

run "should_grant_service_account_user_on_the_workflow_and_scheduler_accounts_for_deployer" {
  command = apply

  assert {
    condition     = jsonencode([for key in ["workflow-runtime", "scheduler-runtime"] : "${google_service_account_iam_member.deployer_runtime_user[key].service_account_id} ${google_service_account_iam_member.deployer_runtime_user[key].role} ${google_service_account_iam_member.deployer_runtime_user[key].member}"]) == jsonencode(["projects/arkad-dev-516509/serviceAccounts/workflow-runtime@arkad-dev-516509.iam.gserviceaccount.com roles/iam.serviceAccountUser serviceAccount:deployer@arkad-dev-516509.iam.gserviceaccount.com", "projects/arkad-dev-516509/serviceAccounts/scheduler-runtime@arkad-dev-516509.iam.gserviceaccount.com roles/iam.serviceAccountUser serviceAccount:deployer@arkad-dev-516509.iam.gserviceaccount.com"])
    error_message = "Got '${jsonencode(keys(google_service_account_iam_member.deployer_runtime_user))}'."
  }
}

# Cloud Workflows rejects a map literal inside `${}`, so a file that holds one fails the apply.
run "should_hold_no_map_inside_an_expression_for_every_workflow" {
  command = plan

  assert {
    condition     = length([for name, workflow in google_workflows_workflow.data_path : name if length(regexall("\\$\\{[^}\\n]*\\{", workflow.source_contents)) > 0]) == 0
    error_message = "Got '${jsonencode([for name, workflow in google_workflows_workflow.data_path : name if length(regexall("\\$\\{[^}\\n]*\\{", workflow.source_contents)) > 0])}'."
  }
}

# Cloud Workflows reserves the variable `env`, so a file that assigns it fails the apply. A file
# reads each variable it assigns, so the run looks for a read in an expression, or a parameter.
run "should_read_no_variable_named_env_for_every_workflow" {
  command = plan

  assert {
    condition     = length([for name, workflow in google_workflows_workflow.data_path : name if length(regexall("(\\$\\{([^}\\n]*[^.\\w])?env\\b|params: \\[[^]]*\\benv\\b)", workflow.source_contents)) > 0]) == 0
    error_message = "Got '${jsonencode([for name, workflow in google_workflows_workflow.data_path : name if length(regexall("(\\$\\{([^}\\n]*[^.\\w])?env\\b|params: \\[[^]]*\\benv\\b)", workflow.source_contents)) > 0])}'."
  }
}
