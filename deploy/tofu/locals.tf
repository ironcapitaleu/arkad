locals {
  # `bootstrap.sh` creates this bucket. OpenTofu grants access to it and does not manage it.
  state_bucket = "${var.project_id}-tofu-state"

  # The prefix of every principal set of the pool. A variable such as `planner_principal_set`
  # adds the attribute, such as `attribute.repository/ironcapitaleu/arkad`.
  principal_set_prefix = "principalSet://iam.googleapis.com/${google_iam_workload_identity_pool.github.name}"

  # An IAM condition that limits a project role to the state bucket and its objects.
  state_bucket_condition = "resource.name == \"projects/_/buckets/${local.state_bucket}\" || resource.name.startsWith(\"projects/_/buckets/${local.state_bucket}/\")"
}
