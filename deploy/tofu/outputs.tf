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

output "buckets" {
  description = "The name of each data bucket, by key: `raw`, `datasets`, and `control`."
  value       = { for key, bucket in google_storage_bucket.data : key => bucket.name }
}

output "extract_runtime_email" {
  description = "The email of `extract-runtime`, the account of the extract jobs."
  value       = google_service_account.extract_runtime.email
}

output "transform_runtime_email" {
  description = "The email of `transform-runtime`, the account of the jobs `transform-*` and `series-*`."
  value       = google_service_account.transform_runtime.email
}

output "image_repository" {
  description = "The path of the image repository, such as `europe-west6-docker.pkg.dev/<project_id>/arkad`, for the GitHub environment."
  value       = "${google_artifact_registry_repository.images.location}-docker.pkg.dev/${var.project_id}/${google_artifact_registry_repository.images.repository_id}"
}

output "images" {
  description = "The image of each binary, by image name, as the last apply stored it."
  value       = var.images
}

output "api_url" {
  description = "The `run.app` address of the service `api`."
  value       = google_cloud_run_v2_service.api.uri
}
