resource "google_service_account" "planner" {
  account_id   = "planner"
  display_name = "planner"
  description  = "Runs `tofu plan -lock=false` for a pull request in ${var.environment}"
}

resource "google_service_account" "deployer" {
  account_id   = "deployer"
  display_name = "deployer"
  description  = "Runs `tofu plan` and `tofu apply` in ${var.environment}"
}

resource "google_service_account" "extract_runtime" {
  account_id   = "extract-runtime"
  display_name = "extract-runtime"
  description  = "Runs the extract jobs `backfill` and `daily-filings` in ${var.environment}"
}

resource "google_service_account" "transform_runtime" {
  account_id   = "transform-runtime"
  display_name = "transform-runtime"
  description  = "Runs the jobs `transform-*` and `series-*` in ${var.environment}"
}

resource "google_service_account" "workflow_runtime" {
  account_id   = "workflow-runtime"
  display_name = "workflow-runtime"
  description  = "Runs the workflows of `deploy/workflows/` but `gold-daily` in ${var.environment}"
}

resource "google_service_account" "scheduler_runtime" {
  account_id   = "scheduler-runtime"
  display_name = "scheduler-runtime"
  description  = "Starts the workflow `daily-run` from Cloud Scheduler in ${var.environment}"
}

resource "google_service_account" "gold_build" {
  account_id   = "gold-build"
  display_name = "gold-build"
  description  = "Runs the workflow `gold-daily` and its BigQuery procedures in ${var.environment}"
}

resource "google_service_account" "gold_export" {
  account_id   = "gold-export"
  display_name = "gold-export"
  description  = "Runs the job `gold-export`, which writes the gold files to their bucket in ${var.environment}"
}

resource "google_service_account" "api_runtime" {
  account_id   = "api-runtime"
  display_name = "api-runtime"
  description  = "Runs the service `api` in ${var.environment}"
}

resource "google_service_account_iam_member" "planner_workload_identity_user" {
  service_account_id = google_service_account.planner.name
  role               = "roles/iam.workloadIdentityUser"
  member             = "${local.principal_set_prefix}/${var.planner_principal_set}"
}

resource "google_service_account_iam_member" "deployer_workload_identity_user" {
  service_account_id = google_service_account.deployer.name
  role               = "roles/iam.workloadIdentityUser"
  member             = "${local.principal_set_prefix}/${var.deployer_principal_set}"
}

resource "google_project_iam_member" "planner_viewer" {
  project = var.project_id
  role    = "roles/viewer"
  member  = google_service_account.planner.member
}

# Every bucket role is a project role with a condition that names the bucket, because
# `roles/viewer` cannot read the IAM policy of a bucket. So `planner` can plan each binding.
resource "google_project_iam_member" "planner_state_reader" {
  project = var.project_id
  role    = "roles/storage.objectViewer"
  member  = google_service_account.planner.member

  condition {
    title      = "state-bucket-only"
    expression = local.bucket_conditions["state"]
  }
}

resource "google_project_iam_member" "deployer_state_writer" {
  project = var.project_id
  role    = "roles/storage.objectAdmin"
  member  = google_service_account.deployer.member

  condition {
    title      = "state-bucket-only"
    expression = local.bucket_conditions["state"]
  }
}

# The admin role of each kind of resource that the configuration manages. For BigQuery, `dataOwner`
# manages datasets, tables, and their access. `admin` also reads and cancels the jobs of every user,
# which the apply does not need.
resource "google_project_iam_member" "deployer" {
  for_each = toset([
    "roles/artifactregistry.admin",
    "roles/bigquery.dataOwner",
    "roles/cloudscheduler.admin",
    "roles/iam.roleAdmin",
    "roles/iam.serviceAccountAdmin",
    "roles/iam.workloadIdentityPoolAdmin",
    "roles/resourcemanager.projectIamAdmin",
    "roles/run.admin",
    "roles/secretmanager.admin",
    "roles/storage.admin",
    "roles/workflows.admin",
  ])

  project = var.project_id
  role    = each.value
  member  = google_service_account.deployer.member
}

# `deployer` sets each runtime account on the job, service, workflow, or scheduler job that
# runs as it.
resource "google_service_account_iam_member" "deployer_runtime_user" {
  for_each = {
    extract-runtime   = google_service_account.extract_runtime.name
    transform-runtime = google_service_account.transform_runtime.name
    workflow-runtime  = google_service_account.workflow_runtime.name
    scheduler-runtime = google_service_account.scheduler_runtime.name
    gold-build        = google_service_account.gold_build.name
    gold-export       = google_service_account.gold_export.name
    api-runtime       = google_service_account.api_runtime.name
  }

  service_account_id = each.value
  role               = "roles/iam.serviceAccountUser"
  member             = google_service_account.deployer.member
}

resource "google_project_iam_member" "runtime_bucket" {
  for_each = local.runtime_bucket_roles

  project = var.project_id
  role    = each.value.role
  member  = each.value.member

  condition {
    title      = "${each.value.bucket}-bucket-only"
    expression = local.bucket_conditions[each.value.bucket]
  }
}

resource "google_project_iam_member" "agent_bucket" {
  for_each = local.agent_bucket_roles

  project = var.project_id
  role    = "roles/storage.objectAdmin"
  member  = each.value.member

  condition {
    title      = "${each.value.bucket}-bucket-only"
    expression = local.bucket_conditions[each.value.bucket]
  }
}

resource "google_project_iam_member" "agent_project" {
  for_each = local.agent_project_roles

  project = var.project_id
  role    = each.value.role
  member  = each.value.member
}

# No predefined role lists the buckets without also reading the metadata of each bucket. So this
# role holds the list only.
resource "google_project_iam_custom_role" "bucket_lister" {
  role_id     = "bucketLister"
  title       = "Bucket lister"
  description = "Lists the buckets of the project"
  permissions = ["storage.buckets.list"]
}

resource "google_project_iam_member" "agent_bucket_lister" {
  for_each = toset(var.agent_members)

  project = var.project_id
  role    = google_project_iam_custom_role.bucket_lister.name
  member  = each.value
}

# The memory and CPU of the jobs are time series of Cloud Monitoring. `roles/monitoring.viewer`
# also reads the notification channels, with their emails and webhook URLs. So this role holds the
# reads of the time series and their descriptors only.
resource "google_project_iam_custom_role" "metric_reader" {
  role_id     = "metricReader"
  title       = "Metric reader"
  description = "Reads the time series and the metric descriptors of the project"
  permissions = ["monitoring.metricDescriptors.list", "monitoring.timeSeries.list"]
}

resource "google_project_iam_member" "agent_metric_reader" {
  for_each = toset(var.agent_members)

  project = var.project_id
  role    = google_project_iam_custom_role.metric_reader.name
  member  = each.value
}

# `workflow-runtime` reads and runs the jobs with overrides, starts `leased-job`, `silver-daily`,
# and `gold-daily`, and writes the log of `sys.log`.
resource "google_project_iam_member" "workflow_runtime" {
  for_each = toset([
    "roles/logging.logWriter",
    "roles/run.jobsExecutorWithOverrides",
    "roles/workflows.invoker",
  ])

  project = var.project_id
  role    = each.value
  member  = google_service_account.workflow_runtime.member
}

# No predefined role deletes objects without also writing them. So this role holds the delete only.
resource "google_project_iam_custom_role" "lease_deleter" {
  role_id     = "leaseDeleter"
  title       = "Lease deleter"
  description = "Deletes the lease of a job kind in the control bucket"
  permissions = ["storage.objects.delete"]
}

# `roles/run.jobsExecutorWithOverrides` starts a job but cannot read it. A workflow reads the job
# and waits for the end of its execution. `daily-run` lists the tasks of an execution to read the
# exit code of `daily-filings` and of `gold-export`. So this role holds the three reads only.
resource "google_project_iam_custom_role" "job_reader" {
  role_id     = "jobReader"
  title       = "Job reader"
  description = "Reads the Cloud Run jobs, their executions, and the tasks of the executions"
  permissions = ["run.executions.get", "run.jobs.get", "run.tasks.list"]
}

resource "google_project_iam_member" "workflow_runtime_job_reader" {
  project = var.project_id
  role    = google_project_iam_custom_role.job_reader.name
  member  = google_service_account.workflow_runtime.member
}

resource "google_project_iam_member" "workflow_runtime_lease_deleter" {
  project = var.project_id
  role    = google_project_iam_custom_role.lease_deleter.name
  member  = google_service_account.workflow_runtime.member

  condition {
    title      = "control-leases-only"
    expression = "resource.name.startsWith(\"projects/_/buckets/${local.data_buckets["control"]}/objects/leases/\")"
  }
}

resource "google_project_iam_member" "scheduler_runtime_invoker" {
  project = var.project_id
  role    = "roles/workflows.invoker"
  member  = google_service_account.scheduler_runtime.member
}

# `gold-build` runs the queries of the procedures. It lists the executions of `gold-daily` and
# `daily-run` to find a run that overlaps.
resource "google_project_iam_member" "gold_build" {
  for_each = toset([
    "roles/bigquery.jobUser",
    "roles/workflows.viewer",
  ])

  project = var.project_id
  role    = each.value
  member  = google_service_account.gold_build.member
}

# `gold-daily` loads the SEC file of tickers from the raw store, and reads nothing else there.
resource "google_project_iam_member" "gold_build_company_tickers" {
  project = var.project_id
  role    = "roles/storage.objectViewer"
  member  = google_service_account.gold_build.member

  condition {
    title      = "raw-company-tickers-only"
    expression = "resource.name.startsWith(\"projects/_/buckets/${local.data_buckets["raw"]}/objects/sec/company_tickers/\")"
  }
}

# The public read of the gold files is a bucket binding, and `roles/viewer` cannot read the policy
# of a bucket. So this role holds the read of a bucket policy only, for `planner`.
resource "google_project_iam_custom_role" "bucket_policy_reader" {
  role_id     = "bucketPolicyReader"
  title       = "Bucket policy reader"
  description = "Reads the IAM policy of a bucket"
  permissions = ["storage.buckets.getIamPolicy"]
}

resource "google_project_iam_member" "planner_gold_files_policy_reader" {
  project = var.project_id
  role    = google_project_iam_custom_role.bucket_policy_reader.name
  member  = google_service_account.planner.member

  condition {
    title      = "gold-files-bucket-only"
    expression = local.bucket_conditions["gold-files"]
  }
}
