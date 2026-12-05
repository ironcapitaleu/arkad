resource "google_workflows_workflow" "data_path" {
  for_each = local.workflows

  name            = each.key
  region          = var.region
  service_account = lookup(local.workflow_accounts, each.key, google_service_account.workflow_runtime.email)
  source_contents = file("${path.module}/../workflows/${each.key}.yaml")
  user_env_vars   = each.value
}

resource "google_cloud_scheduler_job" "daily_run" {
  name      = "daily-run"
  region    = var.region
  schedule  = local.daily_run_schedule
  time_zone = "Etc/UTC"

  http_target {
    http_method = "POST"
    uri         = "https://workflowexecutions.googleapis.com/v1/projects/${var.project_id}/locations/${var.region}/workflows/${google_workflows_workflow.data_path["daily-run"].name}/executions"
    body        = base64encode("{}")

    oauth_token {
      service_account_email = google_service_account.scheduler_runtime.email
      scope                 = "https://www.googleapis.com/auth/cloud-platform"
    }
  }
}
