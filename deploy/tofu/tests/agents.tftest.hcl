# Checks the project roles of the members of `agent_members`. The mock provider needs no
# credentials: run `tofu init -backend=false` and `tofu test` in `deploy/tofu/`.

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

override_resource {
  target = google_project_iam_custom_role.bucket_lister
  values = {
    name = "projects/arkad-dev-516509/roles/bucketLister"
  }
}

override_resource {
  target = google_project_iam_custom_role.metric_reader
  values = {
    name = "projects/arkad-dev-516509/roles/metricReader"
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

run "should_grant_no_project_role_when_agent_members_is_empty" {
  command = plan

  assert {
    condition     = length(google_project_iam_member.agent_project) + length(google_project_iam_member.agent_bucket_lister) + length(google_project_iam_member.agent_metric_reader) == 0
    error_message = "Got ${length(google_project_iam_member.agent_project) + length(google_project_iam_member.agent_bucket_lister) + length(google_project_iam_member.agent_metric_reader)} bindings."
  }
}

run "should_grant_the_roles_to_run_and_read_the_jobs_and_the_workflows_and_to_query_when_agent_members_has_one_member" {
  command = plan

  variables {
    agent_members = ["serviceAccount:arkad-dev-agent@arkad-dev-516509.iam.gserviceaccount.com"]
  }

  assert {
    condition     = jsonencode(sort([for binding in google_project_iam_member.agent_project : "${binding.member} ${binding.role}"])) == jsonencode(["serviceAccount:arkad-dev-agent@arkad-dev-516509.iam.gserviceaccount.com roles/bigquery.jobUser", "serviceAccount:arkad-dev-agent@arkad-dev-516509.iam.gserviceaccount.com roles/logging.viewer", "serviceAccount:arkad-dev-agent@arkad-dev-516509.iam.gserviceaccount.com roles/run.jobsExecutorWithOverrides", "serviceAccount:arkad-dev-agent@arkad-dev-516509.iam.gserviceaccount.com roles/run.viewer", "serviceAccount:arkad-dev-agent@arkad-dev-516509.iam.gserviceaccount.com roles/workflows.invoker", "serviceAccount:arkad-dev-agent@arkad-dev-516509.iam.gserviceaccount.com roles/workflows.viewer"])
    error_message = "Got '${jsonencode([for binding in google_project_iam_member.agent_project : "${binding.member} ${binding.role}"])}'."
  }
}

run "should_grant_the_bucket_lister_role_when_agent_members_has_one_member" {
  command = plan

  variables {
    agent_members = ["serviceAccount:arkad-dev-agent@arkad-dev-516509.iam.gserviceaccount.com"]
  }

  assert {
    condition     = jsonencode([for binding in google_project_iam_member.agent_bucket_lister : "${binding.member} ${binding.role}"]) == jsonencode(["serviceAccount:arkad-dev-agent@arkad-dev-516509.iam.gserviceaccount.com projects/arkad-dev-516509/roles/bucketLister"])
    error_message = "Got '${jsonencode([for binding in google_project_iam_member.agent_bucket_lister : "${binding.member} ${binding.role}"])}'."
  }
}

run "should_grant_the_metric_reader_role_when_agent_members_has_one_member" {
  command = plan

  variables {
    agent_members = ["serviceAccount:arkad-dev-agent@arkad-dev-516509.iam.gserviceaccount.com"]
  }

  assert {
    condition     = jsonencode([for binding in google_project_iam_member.agent_metric_reader : "${binding.member} ${binding.role}"]) == jsonencode(["serviceAccount:arkad-dev-agent@arkad-dev-516509.iam.gserviceaccount.com projects/arkad-dev-516509/roles/metricReader"])
    error_message = "Got '${jsonencode([for binding in google_project_iam_member.agent_metric_reader : "${binding.member} ${binding.role}"])}'."
  }
}

run "should_grant_each_role_once_when_agent_members_repeats_a_member" {
  command = plan

  variables {
    agent_members = ["serviceAccount:arkad-dev-agent@arkad-dev-516509.iam.gserviceaccount.com", "serviceAccount:arkad-dev-agent@arkad-dev-516509.iam.gserviceaccount.com"]
  }

  assert {
    condition     = length(google_project_iam_member.agent_project) + length(google_project_iam_member.agent_bucket_lister) + length(google_project_iam_member.agent_metric_reader) == 8
    error_message = "Got ${length(google_project_iam_member.agent_project) + length(google_project_iam_member.agent_bucket_lister) + length(google_project_iam_member.agent_metric_reader)} bindings."
  }
}

run "should_hold_only_the_bucket_list_for_the_bucket_lister_role" {
  command = plan

  assert {
    condition     = jsonencode(google_project_iam_custom_role.bucket_lister.permissions) == jsonencode(["storage.buckets.list"])
    error_message = "Got '${jsonencode(google_project_iam_custom_role.bucket_lister.permissions)}'."
  }
}

run "should_hold_only_the_metric_reads_for_the_metric_reader_role" {
  command = plan

  assert {
    condition     = jsonencode(google_project_iam_custom_role.metric_reader.permissions) == jsonencode(["monitoring.metricDescriptors.list", "monitoring.timeSeries.list"])
    error_message = "Got '${jsonencode(google_project_iam_custom_role.metric_reader.permissions)}'."
  }
}
