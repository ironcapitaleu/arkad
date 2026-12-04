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

  # The bucket of the releases of the gold files. `gold.tf` creates it, with public read.
  gold_files_bucket = "${var.project_id}-gold-files"

  # For each bucket, an IAM condition that limits a project role to the bucket and its objects.
  bucket_conditions = {
    for key, name in merge(local.data_buckets, { state = local.state_bucket, gold-files = local.gold_files_bucket }) :
    key => "resource.name == \"projects/_/buckets/${name}\" || resource.name.startsWith(\"projects/_/buckets/${name}/\")"
  }

  # The role of each runtime account on each data bucket, by `<account> <bucket>`.
  runtime_bucket_roles = {
    "extract-runtime raw"        = { member = google_service_account.extract_runtime.member, bucket = "raw", role = "roles/storage.objectUser" }
    "transform-runtime raw"      = { member = google_service_account.transform_runtime.member, bucket = "raw", role = "roles/storage.objectViewer" }
    "transform-runtime datasets" = { member = google_service_account.transform_runtime.member, bucket = "datasets", role = "roles/storage.objectUser" }
    "transform-runtime control"  = { member = google_service_account.transform_runtime.member, bucket = "control", role = "roles/storage.objectUser" }
    "workflow-runtime control"   = { member = google_service_account.workflow_runtime.member, bucket = "control", role = "roles/storage.objectViewer" }
    "gold-build datasets"        = { member = google_service_account.gold_build.member, bucket = "datasets", role = "roles/storage.objectViewer" }
    "gold-export gold-files"     = { member = google_service_account.gold_export.member, bucket = "gold-files", role = "roles/storage.objectAdmin" }
  }

  # The workflows of `../workflows/`, by name, each with its environment variables.
  workflows = {
    daily-run       = {}
    gold-daily      = {}
    leased-job      = { ARKAD_CONTROL_BUCKET = local.data_buckets["control"] }
    silver-daily    = {}
    silver-backfill = {}
  }

  # The account of each workflow that does not run as `workflow-runtime`.
  workflow_accounts = {
    gold-daily = google_service_account.gold_build.email
  }

  # 07:13 UTC, the time of the daily run in `sec/design/pipeline/ingestion_paths.md`, "Deployment".
  daily_run_schedule = "13 7 * * *"

  # `roles/storage.objectAdmin` on every data bucket for each entry of `agent_members`.
  agent_bucket_roles = {
    for pair in setproduct(toset(var.agent_members), keys(local.data_buckets)) :
    "${pair[0]} ${pair[1]}" => { member = pair[0], bucket = pair[1] }
  }

  # The predefined project roles of each entry of `agent_members`, by `<member> <role>`. With them,
  # an agent runs and reads the jobs and the workflows, reads their logs, and runs queries.
  agent_project_roles = {
    for pair in setproduct(toset(var.agent_members), [
      "roles/bigquery.jobUser",
      "roles/logging.viewer",
      "roles/run.jobsExecutorWithOverrides",
      "roles/run.viewer",
      "roles/workflows.invoker",
      "roles/workflows.viewer",
    ]) :
    "${pair[0]} ${pair[1]}" => { member = pair[0], role = pair[1] }
  }

  # The BigQuery dataset `silver`, as a view query names it.
  silver = "${var.project_id}.${google_bigquery_dataset.silver.dataset_id}"

  # The external tables of `bigquery.tf`, by table ID. `files` matches the files of the table below
  # the datasets bucket. `folder_keys` names the folders `<key>=<value>` that start each path, as
  # `sec/design/pipeline/silver_layer.md`, "Paths", lists them. `findings` has two tables, because
  # its series files have no `source=` folder.
  silver_tables = {
    as_is_facts_all_units        = { dataset = "as_is_facts", files = "as_is_facts/*", folder_keys = "{source:STRING}/{unit_key:STRING}" }
    filings_all_units            = { dataset = "filings", files = "filings/*", folder_keys = "{source:STRING}/{unit_key:STRING}" }
    candidates_all_units         = { dataset = "candidates", files = "candidates/*", folder_keys = "{source:STRING}/{unit_key:STRING}" }
    standardized_facts_all_units = { dataset = "standardized_facts", files = "standardized_facts/*", folder_keys = "{unit_key:STRING}" }
    findings_all_units_by_source = { dataset = "findings", files = "findings/source=*", folder_keys = "{source:STRING}/{unit_key:STRING}" }
    findings_all_units_of_series = { dataset = "findings", files = "findings/unit_key=*", folder_keys = "{unit_key:STRING}" }
    taxonomy_elements_all_units  = { dataset = "taxonomy_elements", files = "taxonomy_elements/*", folder_keys = "{unit_key:STRING}" }
    unit_manifests_all_units     = { dataset = "unit_manifests", files = "unit_manifests/*", folder_keys = "{execution:STRING}" }
  }

  # The query of the view `unit_manifests`.
  current_unit_manifests_query = templatefile("${path.module}/bigquery/unit_manifests.sql.tftpl", { silver = local.silver })

  # The tables that each view other than `unit_manifests` reads, with the columns it selects. `findings`
  # joins its two tables, so its series rows get a null `source`.
  silver_view_tables = {
    as_is_facts        = [{ id = "as_is_facts_all_units", columns = "*" }]
    filings            = [{ id = "filings_all_units", columns = "*" }]
    candidates         = [{ id = "candidates_all_units", columns = "*" }]
    standardized_facts = [{ id = "standardized_facts_all_units", columns = "*" }]
    findings = [
      { id = "findings_all_units_by_source", columns = "* EXCEPT (source, unit_key), source, unit_key" },
      { id = "findings_all_units_of_series", columns = "* EXCEPT (unit_key), CAST(NULL AS STRING) AS source, unit_key" },
    ]
    taxonomy_elements = [{ id = "taxonomy_elements_all_units", columns = "*" }]
  }

  # The views other than `unit_manifests`, by view ID: the rows of the files of the current units.
  silver_views = {
    for name, tables in local.silver_view_tables : name => {
      description = "The rows of `${name}` in the files of its current units, as the view `unit_manifests` lists them"
      query = templatefile("${path.module}/bigquery/current_rows.sql.tftpl", {
        silver = local.silver
        bucket = local.data_buckets["datasets"]
        name   = name
        tables = tables
      })
    }
  }

  # The BigQuery dataset `gold`, as a procedure names it.
  gold = "${var.project_id}.${google_bigquery_dataset.gold.dataset_id}"

  # The tables of the dataset `gold`, by table ID, from the files of `bigquery/gold/`. Each file
  # holds `clustering`, `description`, and `schema`.
  gold_tables = {
    for file in fileset("${path.module}/bigquery/gold", "*.json") :
    trimsuffix(file, ".json") => jsondecode(file("${path.module}/bigquery/gold/${file}"))
  }

  # The SELECT of each file of `gold/sql/` but `refresh_mirror.sql`, by table ID, with the dataset
  # names filled in.
  gold_build_selects = {
    for file in fileset("${path.module}/../../gold/sql", "*.sql") :
    trimsuffix(file, ".sql") => templatefile("${path.module}/../../gold/sql/${file}", { gold = local.gold, silver = local.silver })
    if file != "refresh_mirror.sql"
  }

  # The query of the view `gold.segment_labels`, from the rows of `gold/segment_labels.csv`.
  gold_segment_labels_query = templatefile("${path.module}/bigquery/gold_segment_labels.sql.tftpl", {
    rows = csvdecode(file("${path.module}/../../gold/segment_labels.csv"))
  })

  # The path where a job that reads or writes the raw store mounts its bucket. The jobs set
  # `ARKAD_STORAGE_ROOT` to this path. The binaries also take `gs://bucket/prefix`.
  raw_mount_path = "/mnt/raw"

  # The variables of every job that reads or writes silver.
  silver_store_env = {
    ARKAD_DATASET_ROOT = "gs://${local.data_buckets["datasets"]}"
    ARKAD_CONTROL_ROOT = "gs://${local.data_buckets["control"]}"
  }

  # The account of each kind of job, by the `runtime` of the job.
  job_accounts = {
    extract     = google_service_account.extract_runtime.email
    transform   = google_service_account.transform_runtime.email
    gold-export = google_service_account.gold_export.email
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
      image      = "transform", runtime = "transform", cpu = "2", memory = "8Gi", parallelism = 4, timeout = "3600s", attempts = 2
      mounts_raw = true
      env        = merge(local.silver_store_env, { ARKAD_STORAGE_ROOT = local.raw_mount_path, ARKAD_JOB_KIND = "transform-notes", ARKAD_JOB_STEP = "work" })
    }
    transform-daily-plan = {
      image      = "transform", runtime = "transform", cpu = "1", memory = "512Mi", parallelism = 1, timeout = "600s", attempts = 1
      mounts_raw = true
      env        = merge(local.silver_store_env, { ARKAD_STORAGE_ROOT = local.raw_mount_path, ARKAD_JOB_KIND = "transform-daily", ARKAD_JOB_STEP = "plan" })
    }
    transform-daily-work = {
      image      = "transform", runtime = "transform", cpu = "1", memory = "4Gi", parallelism = 4, timeout = "3600s", attempts = 2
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
    # `daily-run` sets `GOLD_BUILD_ID` as an override of each run.
    gold-export = {
      image      = "gold-export", runtime = "gold-export", cpu = "1", memory = "2Gi", parallelism = 1, timeout = "1800s", attempts = 1
      mounts_raw = false
      env        = { ARKAD_GOLD_DATASET = local.gold, ARKAD_GOLD_FILES_BUCKET = local.gold_files_bucket }
    }
  }
}
