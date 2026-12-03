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

# The state bucket gets its bindings on the project, with a condition, because `roles/viewer`
# cannot read the IAM policy of a bucket. So `planner` can plan this binding.
resource "google_project_iam_member" "planner_state_reader" {
  project = var.project_id
  role    = "roles/storage.objectViewer"
  member  = google_service_account.planner.member

  condition {
    title      = "state-bucket-only"
    expression = local.state_bucket_condition
  }
}

resource "google_project_iam_member" "deployer_state_writer" {
  project = var.project_id
  role    = "roles/storage.objectAdmin"
  member  = google_service_account.deployer.member

  condition {
    title      = "state-bucket-only"
    expression = local.state_bucket_condition
  }
}

# The admin role of each kind of resource that the configuration manages.
resource "google_project_iam_member" "deployer" {
  for_each = toset([
    "roles/iam.serviceAccountAdmin",
    "roles/iam.workloadIdentityPoolAdmin",
    "roles/resourcemanager.projectIamAdmin",
  ])

  project = var.project_id
  role    = each.value
  member  = google_service_account.deployer.member
}
