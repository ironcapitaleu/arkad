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
  }

  # `roles/storage.objectAdmin` on every data bucket for each entry of `agent_members`.
  agent_bucket_roles = {
    for pair in setproduct(toset(var.agent_members), keys(local.data_buckets)) :
    "${pair[0]} ${pair[1]}" => { member = pair[0], bucket = pair[1] }
  }
}
