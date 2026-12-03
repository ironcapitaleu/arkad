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

# The admin role of each kind of resource that the configuration manages.
resource "google_project_iam_member" "deployer" {
  for_each = toset([
    "roles/artifactregistry.admin",
    "roles/iam.serviceAccountAdmin",
    "roles/iam.workloadIdentityPoolAdmin",
    "roles/resourcemanager.projectIamAdmin",
    "roles/run.admin",
    "roles/storage.admin",
  ])

  project = var.project_id
  role    = each.value
  member  = google_service_account.deployer.member
}

# `deployer` sets each runtime account on the job that runs as it.
resource "google_service_account_iam_member" "deployer_runtime_user" {
  for_each = {
    extract-runtime   = google_service_account.extract_runtime.name
    transform-runtime = google_service_account.transform_runtime.name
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
