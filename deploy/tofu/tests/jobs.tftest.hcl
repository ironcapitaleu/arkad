# Checks the Cloud Run jobs of the data path and the validations of `images`. The mock provider
# needs no credentials: run `tofu init -backend=false` and `tofu test` in `deploy/tofu/`.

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
    email  = "extract-runtime@arkad-dev-516509.iam.gserviceaccount.com"
    name   = "projects/arkad-dev-516509/serviceAccounts/extract-runtime@arkad-dev-516509.iam.gserviceaccount.com"
    member = "serviceAccount:extract-runtime@arkad-dev-516509.iam.gserviceaccount.com"
  }
}

override_resource {
  target = google_service_account.gold_export
  values = {
    email  = "gold-export@arkad-dev-516509.iam.gserviceaccount.com"
    name   = "projects/arkad-dev-516509/serviceAccounts/gold-export@arkad-dev-516509.iam.gserviceaccount.com"
    member = "serviceAccount:gold-export@arkad-dev-516509.iam.gserviceaccount.com"
  }
}

override_resource {
  target = google_service_account.transform_runtime
  values = {
    email  = "transform-runtime@arkad-dev-516509.iam.gserviceaccount.com"
    name   = "projects/arkad-dev-516509/serviceAccounts/transform-runtime@arkad-dev-516509.iam.gserviceaccount.com"
    member = "serviceAccount:transform-runtime@arkad-dev-516509.iam.gserviceaccount.com"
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

run "should_place_every_job_in_the_region" {
  command = apply

  assert {
    condition     = alltrue([for job in google_cloud_run_v2_job.etl : job.location == "europe-west6"])
    error_message = "Got '${jsonencode({ for name, job in google_cloud_run_v2_job.etl : name => job.location })}'."
  }
}

run "should_set_the_memory_and_cpu_of_job_kinds_for_every_job" {
  command = apply

  assert {
    condition     = jsonencode({ for name, job in google_cloud_run_v2_job.etl : name => job.template[0].template[0].containers[0].resources[0].limits }) == jsonencode({ backfill = { cpu = "2", memory = "8Gi" }, daily-filings = { cpu = "1", memory = "1Gi" }, gold-export = { cpu = "1", memory = "2Gi" }, series-plan = { cpu = "1", memory = "2Gi" }, series-work = { cpu = "2", memory = "8Gi" }, transform-daily-plan = { cpu = "1", memory = "512Mi" }, transform-daily-work = { cpu = "1", memory = "4Gi" }, transform-notes-plan = { cpu = "1", memory = "512Mi" }, transform-notes-work = { cpu = "2", memory = "4Gi" } })
    error_message = "Got '${jsonencode({ for name, job in google_cloud_run_v2_job.etl : name => job.template[0].template[0].containers[0].resources[0].limits })}'."
  }
}

run "should_set_the_parallel_tasks_of_job_kinds_for_every_job" {
  command = apply

  assert {
    condition     = jsonencode({ for name, job in google_cloud_run_v2_job.etl : name => job.template[0].parallelism }) == jsonencode({ backfill = 1, daily-filings = 1, gold-export = 1, series-plan = 1, series-work = 4, transform-daily-plan = 1, transform-daily-work = 4, transform-notes-plan = 1, transform-notes-work = 8 })
    error_message = "Got '${jsonencode({ for name, job in google_cloud_run_v2_job.etl : name => job.template[0].parallelism })}'."
  }
}

run "should_run_one_task_for_every_job" {
  command = apply

  assert {
    condition     = alltrue([for job in google_cloud_run_v2_job.etl : job.template[0].task_count == 1])
    error_message = "Got '${jsonencode({ for name, job in google_cloud_run_v2_job.etl : name => job.template[0].task_count })}'."
  }
}

run "should_set_the_task_timeout_of_job_kinds_for_every_job" {
  command = apply

  assert {
    condition     = jsonencode({ for name, job in google_cloud_run_v2_job.etl : name => job.template[0].template[0].timeout }) == jsonencode({ backfill = "43200s", daily-filings = "1800s", gold-export = "1800s", series-plan = "600s", series-work = "1800s", transform-daily-plan = "600s", transform-daily-work = "3600s", transform-notes-plan = "600s", transform-notes-work = "3600s" })
    error_message = "Got '${jsonencode({ for name, job in google_cloud_run_v2_job.etl : name => job.template[0].template[0].timeout })}'."
  }
}

run "should_set_the_retries_to_the_attempts_minus_one_for_every_job" {
  command = apply

  assert {
    condition     = jsonencode({ for name, job in google_cloud_run_v2_job.etl : name => job.template[0].template[0].max_retries }) == jsonencode({ backfill = 1, daily-filings = 1, gold-export = 0, series-plan = 0, series-work = 1, transform-daily-plan = 0, transform-daily-work = 1, transform-notes-plan = 0, transform-notes-work = 1 })
    error_message = "Got '${jsonencode({ for name, job in google_cloud_run_v2_job.etl : name => job.template[0].template[0].max_retries })}'."
  }
}

run "should_run_as_the_runtime_account_of_its_path_for_every_job" {
  command = apply

  assert {
    condition     = jsonencode({ for name, job in google_cloud_run_v2_job.etl : name => job.template[0].template[0].service_account }) == jsonencode({ backfill = "extract-runtime@arkad-dev-516509.iam.gserviceaccount.com", daily-filings = "extract-runtime@arkad-dev-516509.iam.gserviceaccount.com", gold-export = "gold-export@arkad-dev-516509.iam.gserviceaccount.com", series-plan = "transform-runtime@arkad-dev-516509.iam.gserviceaccount.com", series-work = "transform-runtime@arkad-dev-516509.iam.gserviceaccount.com", transform-daily-plan = "transform-runtime@arkad-dev-516509.iam.gserviceaccount.com", transform-daily-work = "transform-runtime@arkad-dev-516509.iam.gserviceaccount.com", transform-notes-plan = "transform-runtime@arkad-dev-516509.iam.gserviceaccount.com", transform-notes-work = "transform-runtime@arkad-dev-516509.iam.gserviceaccount.com" })
    error_message = "Got '${jsonencode({ for name, job in google_cloud_run_v2_job.etl : name => job.template[0].template[0].service_account })}'."
  }
}

run "should_pin_the_image_of_its_binary_by_digest_for_every_job" {
  command = apply

  assert {
    condition     = jsonencode({ for name, job in google_cloud_run_v2_job.etl : name => job.template[0].template[0].containers[0].image }) == jsonencode({ backfill = "europe-west6-docker.pkg.dev/arkad-dev-516509/arkad/backfill@sha256:1111111111111111111111111111111111111111111111111111111111111111", daily-filings = "europe-west6-docker.pkg.dev/arkad-dev-516509/arkad/daily-filings@sha256:2222222222222222222222222222222222222222222222222222222222222222", gold-export = "europe-west6-docker.pkg.dev/arkad-dev-516509/arkad/gold-export@sha256:5555555555555555555555555555555555555555555555555555555555555555", series-plan = "europe-west6-docker.pkg.dev/arkad-dev-516509/arkad/series@sha256:4444444444444444444444444444444444444444444444444444444444444444", series-work = "europe-west6-docker.pkg.dev/arkad-dev-516509/arkad/series@sha256:4444444444444444444444444444444444444444444444444444444444444444", transform-daily-plan = "europe-west6-docker.pkg.dev/arkad-dev-516509/arkad/transform@sha256:3333333333333333333333333333333333333333333333333333333333333333", transform-daily-work = "europe-west6-docker.pkg.dev/arkad-dev-516509/arkad/transform@sha256:3333333333333333333333333333333333333333333333333333333333333333", transform-notes-plan = "europe-west6-docker.pkg.dev/arkad-dev-516509/arkad/transform@sha256:3333333333333333333333333333333333333333333333333333333333333333", transform-notes-work = "europe-west6-docker.pkg.dev/arkad-dev-516509/arkad/transform@sha256:3333333333333333333333333333333333333333333333333333333333333333" })
    error_message = "Got '${jsonencode({ for name, job in google_cloud_run_v2_job.etl : name => job.template[0].template[0].containers[0].image })}'."
  }
}

run "should_set_the_raw_store_path_and_the_user_agent_for_the_extract_jobs" {
  command = apply

  assert {
    condition     = jsonencode({ for name in ["backfill", "daily-filings"] : name => [for env in google_cloud_run_v2_job.etl[name].template[0].template[0].containers[0].env : "${env.name}=${env.value}"] }) == jsonencode({ backfill = ["ARKAD_SEC_USER_AGENT=Example Org ops@example.com", "ARKAD_STORAGE_ROOT=/mnt/raw"], daily-filings = ["ARKAD_SEC_USER_AGENT=Example Org ops@example.com", "ARKAD_STORAGE_ROOT=/mnt/raw"] })
    error_message = "Got '${jsonencode({ for name in ["backfill", "daily-filings"] : name => google_cloud_run_v2_job.etl[name].template[0].template[0].containers[0].env })}'."
  }
}

run "should_set_exactly_the_stores_the_job_kind_and_the_step_for_transform_notes_plan" {
  command = apply

  assert {
    condition     = jsonencode({ for env in google_cloud_run_v2_job.etl["transform-notes-plan"].template[0].template[0].containers[0].env : env.name => env.value }) == jsonencode({ ARKAD_CONTROL_ROOT = "gs://arkad-dev-516509-control", ARKAD_DATASET_ROOT = "gs://arkad-dev-516509-datasets", ARKAD_JOB_KIND = "transform-notes", ARKAD_JOB_STEP = "plan", ARKAD_STORAGE_ROOT = "/mnt/raw" })
    error_message = "Got '${jsonencode(google_cloud_run_v2_job.etl["transform-notes-plan"].template[0].template[0].containers[0].env)}'."
  }
}

run "should_set_the_job_kind_and_the_step_for_every_transform_job" {
  command = apply

  assert {
    condition     = jsonencode({ for name, job in google_cloud_run_v2_job.etl : name => [for env in job.template[0].template[0].containers[0].env : "${env.name}=${env.value}" if contains(["ARKAD_JOB_KIND", "ARKAD_JOB_STEP"], env.name)] if startswith(name, "transform-") }) == jsonencode({ transform-daily-plan = ["ARKAD_JOB_KIND=transform-daily", "ARKAD_JOB_STEP=plan"], transform-daily-work = ["ARKAD_JOB_KIND=transform-daily", "ARKAD_JOB_STEP=work"], transform-notes-plan = ["ARKAD_JOB_KIND=transform-notes", "ARKAD_JOB_STEP=plan"], transform-notes-work = ["ARKAD_JOB_KIND=transform-notes", "ARKAD_JOB_STEP=work"] })
    error_message = "Got '${jsonencode({ for name, job in google_cloud_run_v2_job.etl : name => job.template[0].template[0].containers[0].env if startswith(name, "transform-") })}'."
  }
}

run "should_set_the_silver_stores_and_the_step_without_a_raw_store_or_a_job_kind_for_the_series_jobs" {
  command = apply

  assert {
    condition     = jsonencode({ for name in ["series-plan", "series-work"] : name => [for env in google_cloud_run_v2_job.etl[name].template[0].template[0].containers[0].env : "${env.name}=${env.value}"] }) == jsonencode({ series-plan = ["ARKAD_CONTROL_ROOT=gs://arkad-dev-516509-control", "ARKAD_DATASET_ROOT=gs://arkad-dev-516509-datasets", "ARKAD_JOB_STEP=plan"], series-work = ["ARKAD_CONTROL_ROOT=gs://arkad-dev-516509-control", "ARKAD_DATASET_ROOT=gs://arkad-dev-516509-datasets", "ARKAD_JOB_STEP=work"] })
    error_message = "Got '${jsonencode({ for name in ["series-plan", "series-work"] : name => google_cloud_run_v2_job.etl[name].template[0].template[0].containers[0].env })}'."
  }
}

run "should_name_no_bucket_of_the_benchmarks_for_gold_export_when_agent_members_is_empty" {
  command = apply

  assert {
    condition     = jsonencode({ for env in google_cloud_run_v2_job.etl["gold-export"].template[0].template[0].containers[0].env : env.name => env.value }) == jsonencode({ ARKAD_FILES_BUCKET = "arkad-dev-516509-gold-files", ARKAD_FILES_TABLE = "arkad-dev-516509.gold.files" })
    error_message = "Got '${jsonencode({ for env in google_cloud_run_v2_job.etl["gold-export"].template[0].template[0].containers[0].env : env.name => env.value })}'."
  }
}

run "should_name_the_bucket_of_the_benchmarks_for_gold_export_when_agent_members_has_a_member" {
  command = apply

  variables {
    agent_members = ["serviceAccount:arkad-dev-agent@arkad-dev-516509.iam.gserviceaccount.com"]
  }

  assert {
    condition     = jsonencode({ for env in google_cloud_run_v2_job.etl["gold-export"].template[0].template[0].containers[0].env : env.name => env.value }) == jsonencode({ ARKAD_BENCHMARKS_BUCKET = "arkad-dev-516509-benchmarks", ARKAD_FILES_BUCKET = "arkad-dev-516509-gold-files", ARKAD_FILES_TABLE = "arkad-dev-516509.gold.files" })
    error_message = "Got '${jsonencode({ for env in google_cloud_run_v2_job.etl["gold-export"].template[0].template[0].containers[0].env : env.name => env.value })}'."
  }
}

run "should_mount_the_raw_store_bucket_at_mnt_raw_when_the_binary_reads_or_writes_the_raw_store" {
  command = apply

  assert {
    condition     = jsonencode({ for name, job in google_cloud_run_v2_job.etl : name => [for mount in job.template[0].template[0].containers[0].volume_mounts : mount.mount_path] }) == jsonencode({ backfill = ["/mnt/raw"], daily-filings = ["/mnt/raw"], gold-export = [], series-plan = [], series-work = [], transform-daily-plan = ["/mnt/raw"], transform-daily-work = ["/mnt/raw"], transform-notes-plan = ["/mnt/raw"], transform-notes-work = ["/mnt/raw"] })
    error_message = "Got '${jsonencode({ for name, job in google_cloud_run_v2_job.etl : name => job.template[0].template[0].containers[0].volume_mounts })}'."
  }
}

run "should_mount_the_raw_store_read_only_when_the_job_runs_as_transform_runtime" {
  command = apply

  assert {
    condition     = jsonencode({ for name, job in google_cloud_run_v2_job.etl : name => [for volume in job.template[0].template[0].volumes : "${volume.gcs[0].bucket} ${volume.gcs[0].read_only}"] }) == jsonencode({ backfill = ["arkad-dev-516509-raw false"], daily-filings = ["arkad-dev-516509-raw false"], gold-export = [], series-plan = [], series-work = [], transform-daily-plan = ["arkad-dev-516509-raw true"], transform-daily-work = ["arkad-dev-516509-raw true"], transform-notes-plan = ["arkad-dev-516509-raw true"], transform-notes-work = ["arkad-dev-516509-raw true"] })
    error_message = "Got '${jsonencode({ for name, job in google_cloud_run_v2_job.etl : name => job.template[0].template[0].volumes })}'."
  }
}

run "should_use_the_second_generation_for_every_job" {
  command = apply

  assert {
    condition     = alltrue([for job in google_cloud_run_v2_job.etl : job.template[0].template[0].execution_environment == "EXECUTION_ENVIRONMENT_GEN2"])
    error_message = "Got '${jsonencode({ for name, job in google_cloud_run_v2_job.etl : name => job.template[0].template[0].execution_environment })}'."
  }
}

run "should_grant_the_run_admin_role_for_deployer" {
  command = plan

  assert {
    condition     = contains(keys(google_project_iam_member.deployer), "roles/run.admin")
    error_message = "Got '${jsonencode(keys(google_project_iam_member.deployer))}'."
  }
}

run "should_fail_when_images_lacks_a_binary" {
  command = plan

  variables {
    images = {
      backfill      = "europe-west6-docker.pkg.dev/arkad-dev-516509/arkad/backfill@sha256:1111111111111111111111111111111111111111111111111111111111111111"
      daily-filings = "europe-west6-docker.pkg.dev/arkad-dev-516509/arkad/daily-filings@sha256:2222222222222222222222222222222222222222222222222222222222222222"
      transform     = "europe-west6-docker.pkg.dev/arkad-dev-516509/arkad/transform@sha256:3333333333333333333333333333333333333333333333333333333333333333"
    }
  }

  expect_failures = [var.images]
}

run "should_fail_when_an_image_has_a_tag_instead_of_a_digest" {
  command = plan

  variables {
    images = {
      backfill      = "europe-west6-docker.pkg.dev/arkad-dev-516509/arkad/backfill@sha256:1111111111111111111111111111111111111111111111111111111111111111"
      daily-filings = "europe-west6-docker.pkg.dev/arkad-dev-516509/arkad/daily-filings@sha256:2222222222222222222222222222222222222222222222222222222222222222"
      transform     = "europe-west6-docker.pkg.dev/arkad-dev-516509/arkad/transform:latest"
      series        = "europe-west6-docker.pkg.dev/arkad-dev-516509/arkad/series@sha256:4444444444444444444444444444444444444444444444444444444444444444"
      gold-export   = "europe-west6-docker.pkg.dev/arkad-dev-516509/arkad/gold-export@sha256:5555555555555555555555555555555555555555555555555555555555555555"
      api           = "europe-west6-docker.pkg.dev/arkad-dev-516509/arkad/api@sha256:6666666666666666666666666666666666666666666666666666666666666666"
    }
  }

  expect_failures = [var.images]
}

run "should_fail_when_an_image_names_another_binary_than_its_key" {
  command = plan

  variables {
    images = {
      backfill      = "europe-west6-docker.pkg.dev/arkad-dev-516509/arkad/backfill@sha256:1111111111111111111111111111111111111111111111111111111111111111"
      daily-filings = "europe-west6-docker.pkg.dev/arkad-dev-516509/arkad/daily-filings@sha256:2222222222222222222222222222222222222222222222222222222222222222"
      transform     = "europe-west6-docker.pkg.dev/arkad-dev-516509/arkad/series@sha256:4444444444444444444444444444444444444444444444444444444444444444"
      series        = "europe-west6-docker.pkg.dev/arkad-dev-516509/arkad/series@sha256:4444444444444444444444444444444444444444444444444444444444444444"
      gold-export   = "europe-west6-docker.pkg.dev/arkad-dev-516509/arkad/gold-export@sha256:5555555555555555555555555555555555555555555555555555555555555555"
      api           = "europe-west6-docker.pkg.dev/arkad-dev-516509/arkad/api@sha256:6666666666666666666666666666666666666666666666666666666666666666"
    }
  }

  expect_failures = [var.images]
}

run "should_fail_when_sec_user_agent_has_no_email" {
  command = plan

  variables {
    sec_user_agent = "Example Org"
  }

  expect_failures = [var.sec_user_agent]
}

run "should_fail_when_sec_user_agent_has_a_blank_company_name" {
  command = plan

  variables {
    sec_user_agent = "  ops@example.com"
  }

  expect_failures = [var.sec_user_agent]
}

run "should_fail_when_sec_user_agent_is_the_placeholder_of_the_binaries" {
  command = plan

  variables {
    sec_user_agent = "Test Company contact@test.com"
  }

  expect_failures = [var.sec_user_agent]
}
