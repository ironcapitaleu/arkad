resource "google_iam_workload_identity_pool" "github" {
  workload_identity_pool_id = "github"
  display_name              = "GitHub Actions"
  description               = "GitHub Actions of the environment ${var.environment}"
}

resource "google_iam_workload_identity_pool_provider" "github" {
  workload_identity_pool_id          = google_iam_workload_identity_pool.github.workload_identity_pool_id
  workload_identity_pool_provider_id = "github"
  display_name                       = "GitHub"
  description                        = "Accepts tokens of the repository ${var.github_repository} only"

  attribute_mapping = {
    "google.subject"       = "assertion.sub"
    "attribute.repository" = "assertion.repository"
    # Only a push or a manual run keeps its ref. A comment, a schedule, or another trigger on
    # `main` also carries `refs/heads/main`, so it gets an empty ref.
    "attribute.ref" = "assertion.event_name in [\"push\", \"workflow_dispatch\"] ? assertion.ref : \"\""
    # A job without a GitHub environment has no `environment` claim.
    "attribute.environment" = "has(assertion.environment) ? assertion.environment : \"\""
  }

  # A check on the name alone accepts a new repository under a freed name.
  attribute_condition = "assertion.repository == \"${var.github_repository}\" && assertion.repository_id == \"${var.github_repository_id}\""

  oidc {
    issuer_uri = "https://token.actions.githubusercontent.com"
  }
}
