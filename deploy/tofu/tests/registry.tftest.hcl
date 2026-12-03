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
    condition     = "${one([for policy in google_artifact_registry_repository.images.cleanup_policies : policy if policy.id == "keep-releases"]).action} ${one([for policy in google_artifact_registry_repository.images.cleanup_policies : policy if policy.id == "keep-releases"]).condition[0].tag_state} ${jsonencode(one([for policy in google_artifact_registry_repository.images.cleanup_policies : policy if policy.id == "keep-releases"]).condition[0].tag_prefixes)}" == "KEEP TAGGED [\"v\"]"
    error_message = "Got '${one([for policy in google_artifact_registry_repository.images.cleanup_policies : policy if policy.id == "keep-releases"]).action} ${one([for policy in google_artifact_registry_repository.images.cleanup_policies : policy if policy.id == "keep-releases"]).condition[0].tag_state} ${jsonencode(one([for policy in google_artifact_registry_repository.images.cleanup_policies : policy if policy.id == "keep-releases"]).condition[0].tag_prefixes)}'."
  }
}

run "should_keep_the_10_most_recent_versions_for_the_image_repository" {
  command = apply

  assert {
    condition     = "${one([for policy in google_artifact_registry_repository.images.cleanup_policies : policy if policy.id == "keep-most-recent"]).action} ${one([for policy in google_artifact_registry_repository.images.cleanup_policies : policy if policy.id == "keep-most-recent"]).most_recent_versions[0].keep_count}" == "KEEP 10"
    error_message = "Got '${one([for policy in google_artifact_registry_repository.images.cleanup_policies : policy if policy.id == "keep-most-recent"]).action} ${one([for policy in google_artifact_registry_repository.images.cleanup_policies : policy if policy.id == "keep-most-recent"]).most_recent_versions[0].keep_count}'."
  }
}

run "should_delete_every_version_after_30_days_for_the_image_repository" {
  command = apply

  assert {
    condition     = "${one([for policy in google_artifact_registry_repository.images.cleanup_policies : policy if policy.id == "delete-after-30-days"]).action} ${one([for policy in google_artifact_registry_repository.images.cleanup_policies : policy if policy.id == "delete-after-30-days"]).condition[0].tag_state} ${one([for policy in google_artifact_registry_repository.images.cleanup_policies : policy if policy.id == "delete-after-30-days"]).condition[0].older_than}" == "DELETE ANY 2592000s"
    error_message = "Got '${one([for policy in google_artifact_registry_repository.images.cleanup_policies : policy if policy.id == "delete-after-30-days"]).action} ${one([for policy in google_artifact_registry_repository.images.cleanup_policies : policy if policy.id == "delete-after-30-days"]).condition[0].tag_state} ${one([for policy in google_artifact_registry_repository.images.cleanup_policies : policy if policy.id == "delete-after-30-days"]).condition[0].older_than}'."
  }
}

run "should_grant_the_admin_role_of_the_registry_for_deployer" {
  command = apply

  assert {
    condition     = contains(keys(google_project_iam_member.deployer), "roles/artifactregistry.admin")
    error_message = "Got '${jsonencode(keys(google_project_iam_member.deployer))}'."
  }
}
