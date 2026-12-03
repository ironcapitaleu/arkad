output "workload_identity_provider" {
  description = "The full name of the provider of Workload Identity Federation, for the GitHub environment."
  value       = google_iam_workload_identity_pool_provider.github.name
}

output "planner_email" {
  description = "The email of `planner`, for the GitHub environment."
  value       = google_service_account.planner.email
}

output "deployer_email" {
  description = "The email of `deployer`, for the GitHub environment."
  value       = google_service_account.deployer.email
}
