# Checks the image repository and the role of `deployer` on it. The mock provider needs no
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

run "should_build_the_path_from_region_and_project_for_the_image_repository" {
  command = apply

  assert {
    condition     = output.image_repository == "europe-west6-docker.pkg.dev/arkad-dev-516509/arkad"
    error_message = "Got '${output.image_repository}'."
  }
}

run "should_make_every_tag_immutable_for_the_image_repository" {
  command = apply

  assert {
    condition     = google_artifact_registry_repository.images.docker_config[0].immutable_tags == true
    error_message = "Got '${google_artifact_registry_repository.images.docker_config[0].immutable_tags}'."
  }
}

run "should_keep_every_tag_starting_with_v_for_the_image_repository" {
  command = apply

  assert {
    condition     = [for policy in google_artifact_registry_repository.images.cleanup_policies : "${policy.action} ${policy.condition[0].tag_state} ${jsonencode(policy.condition[0].tag_prefixes)}" if policy.id == "keep-releases"] == ["KEEP TAGGED [\"v\"]"]
    error_message = "Got '${jsonencode([for policy in google_artifact_registry_repository.images.cleanup_policies : "${policy.action} ${policy.condition[0].tag_state} ${jsonencode(policy.condition[0].tag_prefixes)}" if policy.id == "keep-releases"])}'."
  }
}

run "should_keep_the_10_most_recent_versions_for_the_image_repository" {
  command = apply

  assert {
    condition     = [for policy in google_artifact_registry_repository.images.cleanup_policies : "${policy.action} ${policy.most_recent_versions[0].keep_count}" if policy.id == "keep-most-recent"] == ["KEEP 10"]
    error_message = "Got '${jsonencode([for policy in google_artifact_registry_repository.images.cleanup_policies : "${policy.action} ${policy.most_recent_versions[0].keep_count}" if policy.id == "keep-most-recent"])}'."
  }
}

run "should_delete_every_version_after_30_days_for_the_image_repository" {
  command = apply

  assert {
    condition     = [for policy in google_artifact_registry_repository.images.cleanup_policies : "${policy.action} ${policy.condition[0].tag_state} ${policy.condition[0].older_than}" if policy.id == "delete-after-30-days"] == ["DELETE ANY 2592000s"]
    error_message = "Got '${jsonencode([for policy in google_artifact_registry_repository.images.cleanup_policies : "${policy.action} ${policy.condition[0].tag_state} ${policy.condition[0].older_than}" if policy.id == "delete-after-30-days"])}'."
  }
}

run "should_grant_the_admin_role_of_the_registry_for_deployer" {
  command = apply

  assert {
    condition     = contains(keys(google_project_iam_member.deployer), "roles/artifactregistry.admin")
    error_message = "Got '${jsonencode(keys(google_project_iam_member.deployer))}'."
  }
}

run "should_return_the_variable_images_for_the_output_images" {
  command = apply

  assert {
    condition     = output.images == tomap(var.images)
    error_message = "Got '${jsonencode(output.images)}'."
  }
}
