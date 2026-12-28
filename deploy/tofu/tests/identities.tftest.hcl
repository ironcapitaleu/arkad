# Checks the names that the configuration builds and the validations of the variables. The mock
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

run "should_build_the_principal_set_from_the_pool_name_for_deployer" {
  command = apply

  assert {
    condition     = google_service_account_iam_member.deployer_workload_identity_user.member == "principalSet://iam.googleapis.com/projects/123/locations/global/workloadIdentityPools/github/attribute.ref/refs/heads/main"
    error_message = "Got '${google_service_account_iam_member.deployer_workload_identity_user.member}'."
  }
}

run "should_limit_the_state_roles_to_the_state_bucket_for_planner" {
  command = apply

  assert {
    condition     = google_project_iam_member.planner_state_reader.condition[0].expression == "resource.name == \"projects/_/buckets/arkad-dev-516509-tofu-state\" || resource.name.startsWith(\"projects/_/buckets/arkad-dev-516509-tofu-state/\")"
    error_message = "Got '${google_project_iam_member.planner_state_reader.condition[0].expression}'."
  }
}

run "should_check_name_and_id_for_the_provider" {
  command = apply

  assert {
    condition     = google_iam_workload_identity_pool_provider.github.attribute_condition == "assertion.repository == \"ironcapitaleu/arkad\" && assertion.repository_id == \"851844471\""
    error_message = "Got '${google_iam_workload_identity_pool_provider.github.attribute_condition}'."
  }
}

run "should_fail_when_planner_principal_set_is_empty" {
  command = plan

  variables {
    planner_principal_set = ""
  }

  expect_failures = [var.planner_principal_set]
}

run "should_fail_when_deployer_principal_set_is_a_full_uri" {
  command = plan

  variables {
    deployer_principal_set = "principalSet://iam.googleapis.com/projects/123/locations/global/workloadIdentityPools/github/attribute.ref/refs/heads/main"
  }

  expect_failures = [var.deployer_principal_set]
}

run "should_fail_when_github_repository_is_empty" {
  command = plan

  variables {
    github_repository = ""
  }

  expect_failures = [var.github_repository]
}

run "should_fail_when_github_repository_id_is_not_digits" {
  command = plan

  variables {
    github_repository_id = "ironcapitaleu/arkad"
  }

  expect_failures = [var.github_repository_id]
}

run "should_map_the_ref_only_for_push_and_workflow_dispatch_for_the_provider" {
  command = apply

  assert {
    condition     = google_iam_workload_identity_pool_provider.github.attribute_mapping["attribute.ref"] == "assertion.event_name in [\"push\", \"workflow_dispatch\"] ? assertion.ref : \"\""
    error_message = "Got '${google_iam_workload_identity_pool_provider.github.attribute_mapping["attribute.ref"]}'."
  }
}
