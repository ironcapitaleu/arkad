# Checks the data buckets, the bucket of the benchmarks, and the roles on them. The mock provider needs no credentials: run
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

override_resource {
  target = google_service_account.extract_runtime
  values = {
    name   = "projects/arkad-dev-516509/serviceAccounts/extract-runtime@arkad-dev-516509.iam.gserviceaccount.com"
    member = "serviceAccount:extract-runtime@arkad-dev-516509.iam.gserviceaccount.com"
  }
}

override_resource {
  target = google_service_account.transform_runtime
  values = {
    name   = "projects/arkad-dev-516509/serviceAccounts/transform-runtime@arkad-dev-516509.iam.gserviceaccount.com"
    member = "serviceAccount:transform-runtime@arkad-dev-516509.iam.gserviceaccount.com"
  }
}

override_resource {
  target = google_service_account.deployer
  values = {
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

run "should_name_the_buckets_from_the_project_id_for_every_data_bucket" {
  command = apply

  assert {
    condition     = jsonencode(output.buckets) == jsonencode({ control = "arkad-dev-516509-control", datasets = "arkad-dev-516509-datasets", raw = "arkad-dev-516509-raw" })
    error_message = "Got '${jsonencode(output.buckets)}'."
  }
}

run "should_place_every_data_bucket_in_the_region" {
  command = apply

  assert {
    condition     = alltrue([for bucket in google_storage_bucket.data : bucket.location == "europe-west6"])
    error_message = "Got '${jsonencode([for bucket in google_storage_bucket.data : bucket.location])}'."
  }
}

run "should_enforce_uniform_access_and_no_public_access_for_every_data_bucket" {
  command = apply

  assert {
    condition     = alltrue([for bucket in google_storage_bucket.data : bucket.uniform_bucket_level_access && bucket.public_access_prevention == "enforced"])
    error_message = "Got '${jsonencode([for bucket in google_storage_bucket.data : [bucket.uniform_bucket_level_access, bucket.public_access_prevention]])}'."
  }
}

run "should_turn_off_versioning_and_force_destroy_for_every_data_bucket" {
  command = apply

  assert {
    condition     = alltrue([for bucket in google_storage_bucket.data : bucket.versioning[0].enabled == false && bucket.force_destroy == false])
    error_message = "Got '${jsonencode([for bucket in google_storage_bucket.data : [bucket.versioning[0].enabled, bucket.force_destroy]])}'."
  }
}

run "should_grant_only_object_user_on_the_raw_store_for_extract_runtime" {
  command = apply

  assert {
    condition     = jsonencode({ for binding in google_project_iam_member.runtime_bucket : binding.condition[0].title => binding.role if binding.member == "serviceAccount:extract-runtime@arkad-dev-516509.iam.gserviceaccount.com" }) == jsonencode({ raw-bucket-only = "roles/storage.objectUser" })
    error_message = "Got '${jsonencode({ for binding in google_project_iam_member.runtime_bucket : binding.condition[0].title => binding.role if binding.member == "serviceAccount:extract-runtime@arkad-dev-516509.iam.gserviceaccount.com" })}'."
  }
}

run "should_grant_viewer_on_the_raw_store_and_user_on_the_others_for_transform_runtime" {
  command = apply

  assert {
    condition     = jsonencode({ for binding in google_project_iam_member.runtime_bucket : binding.condition[0].title => binding.role if binding.member == "serviceAccount:transform-runtime@arkad-dev-516509.iam.gserviceaccount.com" }) == jsonencode({ control-bucket-only = "roles/storage.objectUser", datasets-bucket-only = "roles/storage.objectUser", raw-bucket-only = "roles/storage.objectViewer" })
    error_message = "Got '${jsonencode({ for binding in google_project_iam_member.runtime_bucket : binding.condition[0].title => binding.role if binding.member == "serviceAccount:transform-runtime@arkad-dev-516509.iam.gserviceaccount.com" })}'."
  }
}

run "should_limit_the_role_to_the_raw_store_for_extract_runtime" {
  command = apply

  assert {
    condition     = google_project_iam_member.runtime_bucket["extract-runtime raw"].condition[0].expression == "resource.name == \"projects/_/buckets/arkad-dev-516509-raw\" || resource.name.startsWith(\"projects/_/buckets/arkad-dev-516509-raw/\")"
    error_message = "Got '${google_project_iam_member.runtime_bucket["extract-runtime raw"].condition[0].expression}'."
  }
}

run "should_grant_service_account_user_on_both_runtime_accounts_for_deployer" {
  command = apply

  assert {
    condition     = jsonencode([for key in ["extract-runtime", "transform-runtime"] : "${google_service_account_iam_member.deployer_runtime_user[key].service_account_id} ${google_service_account_iam_member.deployer_runtime_user[key].role} ${google_service_account_iam_member.deployer_runtime_user[key].member}"]) == jsonencode(["projects/arkad-dev-516509/serviceAccounts/extract-runtime@arkad-dev-516509.iam.gserviceaccount.com roles/iam.serviceAccountUser serviceAccount:deployer@arkad-dev-516509.iam.gserviceaccount.com", "projects/arkad-dev-516509/serviceAccounts/transform-runtime@arkad-dev-516509.iam.gserviceaccount.com roles/iam.serviceAccountUser serviceAccount:deployer@arkad-dev-516509.iam.gserviceaccount.com"])
    error_message = "Got '${jsonencode([for key in ["extract-runtime", "transform-runtime"] : "${google_service_account_iam_member.deployer_runtime_user[key].service_account_id} ${google_service_account_iam_member.deployer_runtime_user[key].role} ${google_service_account_iam_member.deployer_runtime_user[key].member}"])}'."
  }
}

run "should_grant_the_storage_admin_role_for_deployer" {
  command = plan

  assert {
    condition     = contains(keys(google_project_iam_member.deployer), "roles/storage.admin")
    error_message = "Got '${jsonencode(keys(google_project_iam_member.deployer))}'."
  }
}

run "should_grant_no_bucket_role_when_agent_members_is_empty" {
  command = plan

  assert {
    condition     = length(google_project_iam_member.agent_bucket) == 0
    error_message = "Got ${length(google_project_iam_member.agent_bucket)} bindings."
  }
}

run "should_grant_object_admin_on_every_data_bucket_and_the_benchmarks_when_agent_members_has_one_member" {
  command = plan

  variables {
    agent_members = ["serviceAccount:arkad-dev-agent@arkad-dev-516509.iam.gserviceaccount.com"]
  }

  assert {
    condition     = jsonencode(sort([for binding in google_project_iam_member.agent_bucket : "${binding.member} ${binding.role} ${binding.condition[0].title}"])) == jsonencode(["serviceAccount:arkad-dev-agent@arkad-dev-516509.iam.gserviceaccount.com roles/storage.objectAdmin benchmarks-bucket-only", "serviceAccount:arkad-dev-agent@arkad-dev-516509.iam.gserviceaccount.com roles/storage.objectAdmin control-bucket-only", "serviceAccount:arkad-dev-agent@arkad-dev-516509.iam.gserviceaccount.com roles/storage.objectAdmin datasets-bucket-only", "serviceAccount:arkad-dev-agent@arkad-dev-516509.iam.gserviceaccount.com roles/storage.objectAdmin raw-bucket-only"])
    error_message = "Got '${jsonencode([for binding in google_project_iam_member.agent_bucket : "${binding.member} ${binding.role} ${binding.condition[0].title}"])}'."
  }
}

run "should_grant_one_binding_per_bucket_when_agent_members_repeats_a_member" {
  command = plan

  variables {
    agent_members = ["serviceAccount:arkad-dev-agent@arkad-dev-516509.iam.gserviceaccount.com", "serviceAccount:arkad-dev-agent@arkad-dev-516509.iam.gserviceaccount.com"]
  }

  assert {
    condition     = length(google_project_iam_member.agent_bucket) == 4
    error_message = "Got ${length(google_project_iam_member.agent_bucket)} bindings."
  }
}

run "should_limit_the_role_to_the_benchmarks_bucket_for_an_agent_member" {
  command = plan

  variables {
    agent_members = ["serviceAccount:arkad-dev-agent@arkad-dev-516509.iam.gserviceaccount.com"]
  }

  assert {
    condition     = google_project_iam_member.agent_bucket["serviceAccount:arkad-dev-agent@arkad-dev-516509.iam.gserviceaccount.com benchmarks"].condition[0].expression == "resource.name == \"projects/_/buckets/arkad-dev-516509-benchmarks\" || resource.name.startsWith(\"projects/_/buckets/arkad-dev-516509-benchmarks/\")"
    error_message = "Got '${google_project_iam_member.agent_bucket["serviceAccount:arkad-dev-agent@arkad-dev-516509.iam.gserviceaccount.com benchmarks"].condition[0].expression}'."
  }
}

run "should_create_no_benchmarks_bucket_when_agent_members_is_empty" {
  command = plan

  assert {
    condition     = length(google_storage_bucket.benchmarks) == 0
    error_message = "Got ${length(google_storage_bucket.benchmarks)} buckets."
  }
}

run "should_create_a_private_bucket_with_versions_for_the_benchmarks" {
  command = plan

  variables {
    agent_members = ["serviceAccount:arkad-dev-agent@arkad-dev-516509.iam.gserviceaccount.com"]
  }

  assert {
    condition     = jsonencode([for bucket in google_storage_bucket.benchmarks : [bucket.name, bucket.location, bucket.public_access_prevention, bucket.uniform_bucket_level_access, bucket.versioning[0].enabled, bucket.force_destroy]]) == jsonencode([["arkad-dev-516509-benchmarks", "europe-west6", "enforced", true, true, false]])
    error_message = "Got '${jsonencode([for bucket in google_storage_bucket.benchmarks : [bucket.name, bucket.location, bucket.public_access_prevention, bucket.uniform_bucket_level_access, bucket.versioning[0].enabled, bucket.force_destroy]])}'."
  }
}

run "should_grant_no_role_on_the_benchmarks_for_gold_export_when_agent_members_is_empty" {
  command = apply

  assert {
    condition     = jsonencode({ for binding in google_project_iam_member.runtime_bucket : binding.condition[0].title => binding.role if binding.member == "serviceAccount:gold-export@arkad-dev-516509.iam.gserviceaccount.com" }) == jsonencode({ gold-files-bucket-only = "roles/storage.objectAdmin" })
    error_message = "Got '${jsonencode({ for binding in google_project_iam_member.runtime_bucket : binding.condition[0].title => binding.role if binding.member == "serviceAccount:gold-export@arkad-dev-516509.iam.gserviceaccount.com" })}'."
  }
}

run "should_grant_object_user_on_the_benchmarks_for_gold_export_when_agent_members_has_a_member" {
  command = apply

  variables {
    agent_members = ["serviceAccount:arkad-dev-agent@arkad-dev-516509.iam.gserviceaccount.com"]
  }

  assert {
    condition     = jsonencode({ for binding in google_project_iam_member.runtime_bucket : binding.condition[0].title => binding.role if binding.member == "serviceAccount:gold-export@arkad-dev-516509.iam.gserviceaccount.com" }) == jsonencode({ benchmarks-bucket-only = "roles/storage.objectUser", gold-files-bucket-only = "roles/storage.objectAdmin" })
    error_message = "Got '${jsonencode({ for binding in google_project_iam_member.runtime_bucket : binding.condition[0].title => binding.role if binding.member == "serviceAccount:gold-export@arkad-dev-516509.iam.gserviceaccount.com" })}'."
  }
}

run "should_fail_when_an_agent_member_is_not_a_service_account" {
  command = plan

  variables {
    agent_members = ["user:someone@example.com"]
  }

  expect_failures = [var.agent_members]
}
