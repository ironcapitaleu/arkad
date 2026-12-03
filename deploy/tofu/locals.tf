locals {
  # `bootstrap.sh` creates this bucket. OpenTofu grants access to it and does not manage it.
  state_bucket = "${var.project_id}-tofu-state"

  # The buckets of the data path, by key. `storage.tf` creates them.
  data_buckets = {
    raw      = "${var.project_id}-raw"
    datasets = "${var.project_id}-datasets"
    control  = "${var.project_id}-control"
  }

  # The prefix of every principal set of the pool. A variable such as `planner_principal_set`
  # adds the attribute, such as `attribute.repository/ironcapitaleu/arkad`.
  principal_set_prefix = "principalSet://iam.googleapis.com/${google_iam_workload_identity_pool.github.name}"

  # For each bucket, an IAM condition that limits a project role to the bucket and its objects.
  bucket_conditions = {
    for key, name in merge(local.data_buckets, { state = local.state_bucket }) :
    key => "resource.name == \"projects/_/buckets/${name}\" || resource.name.startsWith(\"projects/_/buckets/${name}/\")"
  }

  # The role of each runtime account on each data bucket, by `<account> <bucket>`.
  runtime_bucket_roles = {
    "extract-runtime raw"        = { member = google_service_account.extract_runtime.member, bucket = "raw", role = "roles/storage.objectUser" }
    "transform-runtime raw"      = { member = google_service_account.transform_runtime.member, bucket = "raw", role = "roles/storage.objectViewer" }
    "transform-runtime datasets" = { member = google_service_account.transform_runtime.member, bucket = "datasets", role = "roles/storage.objectUser" }
    "transform-runtime control"  = { member = google_service_account.transform_runtime.member, bucket = "control", role = "roles/storage.objectUser" }
    "workflow-runtime control"   = { member = google_service_account.workflow_runtime.member, bucket = "control", role = "roles/storage.objectViewer" }
  }

  # The workflows of `../workflows/`, by name, each with its environment variables.
  workflows = {
    daily-run       = {}
    leased-job      = { ARKAD_CONTROL_BUCKET = local.data_buckets["control"] }
    silver-daily    = {}
    silver-backfill = {}
  }

  # 07:13 UTC, the time of the daily run in `sec/design/pipeline/ingestion_paths.md`, "Deployment".
  daily_run_schedule = "13 7 * * *"

  # `roles/storage.objectAdmin` on every data bucket for each entry of `agent_members`.
  agent_bucket_roles = {
    for pair in setproduct(toset(var.agent_members), keys(local.data_buckets)) :
    "${pair[0]} ${pair[1]}" => { member = pair[0], bucket = pair[1] }
  }

  # The predefined project roles of each entry of `agent_members`, by `<member> <role>`. With them,
  # an agent runs and reads the jobs and the workflows, and reads their logs and metrics.
  agent_project_roles = {
    for pair in setproduct(toset(var.agent_members), [
      "roles/logging.viewer",
      "roles/monitoring.viewer",
      "roles/run.jobsExecutorWithOverrides",
      "roles/run.viewer",
      "roles/workflows.invoker",
      "roles/workflows.viewer",
    ]) :
    "${pair[0]} ${pair[1]}" => { member = pair[0], role = pair[1] }
  }

  # The path where a job that reads or writes the raw store mounts its bucket. The jobs set
  # `ARKAD_STORAGE_ROOT` to this path. The binaries also take `gs://bucket/prefix`.
  raw_mount_path = "/mnt/raw"

  # The variables of every job that reads or writes silver.
  silver_store_env = {
    ARKAD_DATASET_ROOT = "gs://${local.data_buckets["datasets"]}"
    ARKAD_CONTROL_ROOT = "gs://${local.data_buckets["control"]}"
  }

  # The Cloud Run jobs of the data path, by job name. `deploy/README.md`, "Cloud Run Jobs", lists
  # their terms. A job defines one task. The workflow `leased-job` sets the task count of each
  # worker step from the plan. `mounts_raw` says whether the binary reads or writes the raw store.
  etl_jobs = {
    backfill = {
      image      = "backfill", runtime = "extract", cpu = "2", memory = "8Gi", parallelism = 1, timeout = "43200s", attempts = 2
      mounts_raw = true
      env        = { ARKAD_STORAGE_ROOT = local.raw_mount_path, ARKAD_SEC_USER_AGENT = var.sec_user_agent }
    }
    daily-filings = {
      image      = "daily-filings", runtime = "extract", cpu = "1", memory = "1Gi", parallelism = 1, timeout = "1800s", attempts = 2
      mounts_raw = true
      env        = { ARKAD_STORAGE_ROOT = local.raw_mount_path, ARKAD_SEC_USER_AGENT = var.sec_user_agent }
    }
    transform-notes-plan = {
      image      = "transform", runtime = "transform", cpu = "1", memory = "512Mi", parallelism = 1, timeout = "600s", attempts = 1
      mounts_raw = true
      env        = merge(local.silver_store_env, { ARKAD_STORAGE_ROOT = local.raw_mount_path, ARKAD_JOB_KIND = "transform-notes", ARKAD_JOB_STEP = "plan" })
    }
    transform-notes-work = {
      image      = "transform", runtime = "transform", cpu = "1", memory = "2Gi", parallelism = 10, timeout = "3600s", attempts = 2
      mounts_raw = true
      env        = merge(local.silver_store_env, { ARKAD_STORAGE_ROOT = local.raw_mount_path, ARKAD_JOB_KIND = "transform-notes", ARKAD_JOB_STEP = "work" })
    }
    transform-daily-plan = {
      image      = "transform", runtime = "transform", cpu = "1", memory = "512Mi", parallelism = 1, timeout = "600s", attempts = 1
      mounts_raw = true
      env        = merge(local.silver_store_env, { ARKAD_STORAGE_ROOT = local.raw_mount_path, ARKAD_JOB_KIND = "transform-daily", ARKAD_JOB_STEP = "plan" })
    }
    transform-daily-work = {
      image      = "transform", runtime = "transform", cpu = "1", memory = "1Gi", parallelism = 4, timeout = "3600s", attempts = 2
      mounts_raw = true
      env        = merge(local.silver_store_env, { ARKAD_STORAGE_ROOT = local.raw_mount_path, ARKAD_JOB_KIND = "transform-daily", ARKAD_JOB_STEP = "work" })
    }
    series-plan = {
      image      = "series", runtime = "transform", cpu = "1", memory = "512Mi", parallelism = 1, timeout = "600s", attempts = 1
      mounts_raw = false
      env        = merge(local.silver_store_env, { ARKAD_JOB_STEP = "plan" })
    }
    series-work = {
      image      = "series", runtime = "transform", cpu = "1", memory = "4Gi", parallelism = 8, timeout = "1800s", attempts = 2
      mounts_raw = false
      env        = merge(local.silver_store_env, { ARKAD_JOB_STEP = "work" })
    }
  }
}
