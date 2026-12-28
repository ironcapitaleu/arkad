# Checks the Cloud Run service `api`, its secret, and its roles. The mock provider needs no credentials: run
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
  target = google_service_account.api_runtime
  values = {
    email  = "api-runtime@arkad-dev-516509.iam.gserviceaccount.com"
    name   = "projects/arkad-dev-516509/serviceAccounts/api-runtime@arkad-dev-516509.iam.gserviceaccount.com"
    member = "serviceAccount:api-runtime@arkad-dev-516509.iam.gserviceaccount.com"
  }
}

override_resource {
  target = google_service_account.deployer
  values = {
    name   = "projects/arkad-dev-516509/serviceAccounts/deployer@arkad-dev-516509.iam.gserviceaccount.com"
    member = "serviceAccount:deployer@arkad-dev-516509.iam.gserviceaccount.com"
  }
}

override_resource {
  target = google_secret_manager_secret.api_database_url
  values = {
    id = "projects/arkad-dev-516509/secrets/api-database-url"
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

run "should_create_the_secret_in_the_region_with_deletion_protection_for_the_api_database_url" {
  command = plan

  assert {
    condition     = "${google_secret_manager_secret.api_database_url.secret_id} ${google_secret_manager_secret.api_database_url.replication[0].user_managed[0].replicas[0].location} ${google_secret_manager_secret.api_database_url.deletion_protection}" == "api-database-url europe-west6 true"
    error_message = "Got '${google_secret_manager_secret.api_database_url.secret_id} ${google_secret_manager_secret.api_database_url.replication[0].user_managed[0].replicas[0].location} ${google_secret_manager_secret.api_database_url.deletion_protection}'."
  }
}

run "should_name_the_service_api_in_the_region_with_public_ingress_for_api" {
  command = apply

  assert {
    condition     = jsonencode([google_cloud_run_v2_service.api.name, google_cloud_run_v2_service.api.location, google_cloud_run_v2_service.api.ingress]) == jsonencode(["api", "europe-west6", "INGRESS_TRAFFIC_ALL"])
    error_message = "Got '${jsonencode([google_cloud_run_v2_service.api.name, google_cloud_run_v2_service.api.location, google_cloud_run_v2_service.api.ingress])}'."
  }
}

run "should_allow_the_replace_of_a_failed_service_for_api" {
  command = plan

  assert {
    condition     = google_cloud_run_v2_service.api.deletion_protection == false
    error_message = "Got '${google_cloud_run_v2_service.api.deletion_protection}'."
  }
}

run "should_run_the_image_api_of_images_for_api" {
  command = apply

  assert {
    condition     = google_cloud_run_v2_service.api.template[0].containers[0].image == "europe-west6-docker.pkg.dev/arkad-dev-516509/arkad/api@sha256:6666666666666666666666666666666666666666666666666666666666666666"
    error_message = "Got '${google_cloud_run_v2_service.api.template[0].containers[0].image}'."
  }
}

run "should_run_as_api_runtime_for_api" {
  command = apply

  assert {
    condition     = google_cloud_run_v2_service.api.template[0].service_account == "api-runtime@arkad-dev-516509.iam.gserviceaccount.com"
    error_message = "Got '${google_cloud_run_v2_service.api.template[0].service_account}'."
  }
}

run "should_scale_from_zero_to_the_maximum_of_the_variable_for_api" {
  command = apply

  assert {
    condition     = jsonencode([google_cloud_run_v2_service.api.scaling[0].min_instance_count, google_cloud_run_v2_service.api.scaling[0].max_instance_count]) == jsonencode([0, 2])
    error_message = "Got '${jsonencode([google_cloud_run_v2_service.api.scaling[0].min_instance_count, google_cloud_run_v2_service.api.scaling[0].max_instance_count])}'."
  }
}

run "should_send_all_traffic_to_the_latest_revision_for_api" {
  command = plan

  assert {
    condition     = jsonencode([for traffic in google_cloud_run_v2_service.api.traffic : [traffic.type, traffic.percent]]) == jsonencode([["TRAFFIC_TARGET_ALLOCATION_TYPE_LATEST", 100]])
    error_message = "Got '${jsonencode(google_cloud_run_v2_service.api.traffic)}'."
  }
}

run "should_allocate_cpu_only_during_requests_for_api" {
  command = apply

  assert {
    condition     = jsonencode([google_cloud_run_v2_service.api.template[0].containers[0].resources[0].limits, google_cloud_run_v2_service.api.template[0].containers[0].resources[0].cpu_idle]) == jsonencode([{ cpu = "1", memory = "512Mi" }, true])
    error_message = "Got '${jsonencode([google_cloud_run_v2_service.api.template[0].containers[0].resources[0].limits, google_cloud_run_v2_service.api.template[0].containers[0].resources[0].cpu_idle])}'."
  }
}

run "should_set_the_plain_variables_for_api" {
  command = apply

  assert {
    condition     = jsonencode({ for env in google_cloud_run_v2_service.api.template[0].containers[0].env : env.name => env.value if env.name != "DATABASE_URL" }) == jsonencode({ API_KEY_ENVIRONMENT = "test", INTERNAL_DOCS_ENABLED = "true", PLAN_LIMITS = "{\"login\":{\"daily_limit\":40,\"minute_limit\":4},\"plans\":{\"free\":{},\"screener_pro\":{},\"api_developer\":{},\"api_business\":{}}}", SITE_URL = "https://arkadic.dev", SUPABASE_URL = "https://abcdefghijklmnopqrst.supabase.co" })
    error_message = "Got '${jsonencode({ for env in google_cloud_run_v2_service.api.template[0].containers[0].env : env.name => env.value if env.name != "DATABASE_URL" })}'."
  }
}

run "should_read_the_database_url_from_the_latest_version_of_the_secret_for_api" {
  command = apply

  assert {
    condition     = jsonencode([for env in google_cloud_run_v2_service.api.template[0].containers[0].env : env.value_source[0].secret_key_ref[0] if env.name == "DATABASE_URL"]) == jsonencode([{ secret = "api-database-url", version = "latest" }])
    error_message = "Got '${jsonencode([for env in google_cloud_run_v2_service.api.template[0].containers[0].env : env.value_source[0].secret_key_ref[0] if env.name == "DATABASE_URL"])}'."
  }
}

run "should_probe_health_each_second_for_30_seconds_at_the_start_of_an_instance_for_api" {
  command = apply

  assert {
    condition     = jsonencode([for probe in google_cloud_run_v2_service.api.template[0].containers[0].startup_probe : [probe.http_get[0].path, probe.period_seconds, probe.failure_threshold]]) == jsonencode([["/health", 1, 30]])
    error_message = "Got '${jsonencode(google_cloud_run_v2_service.api.template[0].containers[0].startup_probe)}'."
  }
}

run "should_grant_the_invoker_role_to_all_users_for_api" {
  command = apply

  assert {
    condition     = jsonencode([google_cloud_run_v2_service_iam_member.api_public_invoker.name, google_cloud_run_v2_service_iam_member.api_public_invoker.location, google_cloud_run_v2_service_iam_member.api_public_invoker.role, google_cloud_run_v2_service_iam_member.api_public_invoker.member]) == jsonencode(["api", "europe-west6", "roles/run.invoker", "allUsers"])
    error_message = "Got '${jsonencode([google_cloud_run_v2_service_iam_member.api_public_invoker.name, google_cloud_run_v2_service_iam_member.api_public_invoker.location, google_cloud_run_v2_service_iam_member.api_public_invoker.role, google_cloud_run_v2_service_iam_member.api_public_invoker.member])}'."
  }
}

run "should_grant_the_secret_accessor_role_on_the_api_database_url_for_api_runtime" {
  command = apply

  assert {
    condition     = jsonencode([google_secret_manager_secret_iam_member.api_runtime_api_database_url.secret_id, google_secret_manager_secret_iam_member.api_runtime_api_database_url.role, google_secret_manager_secret_iam_member.api_runtime_api_database_url.member]) == jsonencode(["projects/arkad-dev-516509/secrets/api-database-url", "roles/secretmanager.secretAccessor", "serviceAccount:api-runtime@arkad-dev-516509.iam.gserviceaccount.com"])
    error_message = "Got '${jsonencode([google_secret_manager_secret_iam_member.api_runtime_api_database_url.secret_id, google_secret_manager_secret_iam_member.api_runtime_api_database_url.role, google_secret_manager_secret_iam_member.api_runtime_api_database_url.member])}'."
  }
}

run "should_grant_service_account_user_on_api_runtime_for_deployer" {
  command = apply

  assert {
    condition     = jsonencode([google_service_account_iam_member.deployer_runtime_user["api-runtime"].service_account_id, google_service_account_iam_member.deployer_runtime_user["api-runtime"].role, google_service_account_iam_member.deployer_runtime_user["api-runtime"].member]) == jsonencode(["projects/arkad-dev-516509/serviceAccounts/api-runtime@arkad-dev-516509.iam.gserviceaccount.com", "roles/iam.serviceAccountUser", "serviceAccount:deployer@arkad-dev-516509.iam.gserviceaccount.com"])
    error_message = "Got '${jsonencode([google_service_account_iam_member.deployer_runtime_user["api-runtime"].service_account_id, google_service_account_iam_member.deployer_runtime_user["api-runtime"].role, google_service_account_iam_member.deployer_runtime_user["api-runtime"].member])}'."
  }
}

run "should_fail_when_supabase_project_ref_is_empty" {
  command = plan

  variables {
    supabase_project_ref = ""
  }

  expect_failures = [var.supabase_project_ref]
}

run "should_fail_when_supabase_project_ref_is_a_url" {
  command = plan

  variables {
    supabase_project_ref = "https://abcdefghijklmnopqrst.supabase.co"
  }

  expect_failures = [var.supabase_project_ref]
}

run "should_fail_when_plan_limits_is_empty" {
  command = plan

  variables {
    plan_limits = ""
  }

  expect_failures = [var.plan_limits]
}

run "should_fail_when_plan_limits_misses_a_plan" {
  command = plan

  variables {
    plan_limits = "{\"login\":{},\"plans\":{\"free\":{},\"screener_pro\":{},\"api_developer\":{}}}"
  }

  expect_failures = [var.plan_limits]
}

run "should_fail_when_plan_limits_misses_the_login_channel" {
  command = plan

  variables {
    plan_limits = "{\"plans\":{\"free\":{},\"screener_pro\":{},\"api_developer\":{},\"api_business\":{}}}"
  }

  expect_failures = [var.plan_limits]
}

run "should_fail_when_api_key_environment_is_empty" {
  command = plan

  variables {
    api_key_environment = ""
  }

  expect_failures = [var.api_key_environment]
}

run "should_fail_when_api_max_instances_is_zero" {
  command = plan

  variables {
    api_max_instances = 0
  }

  expect_failures = [var.api_max_instances]
}

run "should_fail_when_api_max_instances_is_above_20" {
  command = plan

  variables {
    api_max_instances = 21
  }

  expect_failures = [var.api_max_instances]
}

run "should_fail_when_api_max_instances_is_not_a_whole_number" {
  command = plan

  variables {
    api_max_instances = 1.5
  }

  expect_failures = [var.api_max_instances]
}

run "should_fail_when_site_url_is_empty" {
  command = plan

  variables {
    site_url = ""
  }

  expect_failures = [var.site_url]
}

run "should_fail_when_site_url_ends_with_a_slash" {
  command = plan

  variables {
    site_url = "https://arkadic.dev/"
  }

  expect_failures = [var.site_url]
}

run "should_set_the_public_address_when_api_public_url_has_a_value" {
  command = apply

  variables {
    api_public_url = "https://api.example.com"
  }

  assert {
    condition     = jsonencode([for env in google_cloud_run_v2_service.api.template[0].containers[0].env : env.value if env.name == "API_PUBLIC_URL"]) == jsonencode(["https://api.example.com"])
    error_message = "Got '${jsonencode([for env in google_cloud_run_v2_service.api.template[0].containers[0].env : env.value if env.name == "API_PUBLIC_URL"])}'."
  }
}

run "should_fail_when_api_public_url_has_a_path" {
  command = plan

  variables {
    api_public_url = "https://api.example.com/mcp"
  }

  expect_failures = [var.api_public_url]
}

run "should_fail_when_production_has_an_api_public_url" {
  command = plan

  variables {
    environment    = "production"
    api_public_url = "https://api.example.com"
  }

  expect_failures = [var.api_public_url]
}

run "should_fail_when_an_environment_other_than_development_has_an_api_public_url" {
  command = plan

  variables {
    environment    = "staging"
    api_public_url = "https://api.example.com"
  }

  expect_failures = [var.api_public_url]
}

run "should_set_no_public_address_when_api_public_url_is_empty_in_production" {
  command = plan

  variables {
    environment = "production"
  }

  assert {
    condition     = length([for env in google_cloud_run_v2_service.api.template[0].containers[0].env : env.name if env.name == "API_PUBLIC_URL"]) == 0
    error_message = "Got an environment variable 'API_PUBLIC_URL'."
  }
}
