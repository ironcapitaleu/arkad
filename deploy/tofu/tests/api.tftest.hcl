# Checks the secret of `api`. The mock provider needs no credentials: run
# `tofu init -backend=false` and `tofu test` in `deploy/tofu/`.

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
}


run "should_create_the_secret_in_the_region_with_deletion_protection_for_the_api_database_url" {
  command = plan

  assert {
    condition     = "${google_secret_manager_secret.api_database_url.secret_id} ${google_secret_manager_secret.api_database_url.replication[0].user_managed[0].replicas[0].location} ${google_secret_manager_secret.api_database_url.deletion_protection}" == "api-database-url europe-west6 true"
    error_message = "Got '${google_secret_manager_secret.api_database_url.secret_id} ${google_secret_manager_secret.api_database_url.replication[0].user_managed[0].replicas[0].location} ${google_secret_manager_secret.api_database_url.deletion_protection}'."
  }
}
