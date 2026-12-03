resource "google_cloud_run_v2_job" "etl" {
  for_each = local.etl_jobs

  name     = each.key
  location = var.region

  template {
    task_count  = 1
    parallelism = each.value.parallelism

    template {
      service_account = each.value.runtime == "extract" ? google_service_account.extract_runtime.email : google_service_account.transform_runtime.email
      timeout         = each.value.timeout
      # Cloud Run counts the retries of a task, not its attempts.
      max_retries = each.value.attempts - 1
      # A Cloud Storage volume needs the second generation.
      execution_environment = "EXECUTION_ENVIRONMENT_GEN2"

      containers {
        image = var.images[each.value.image]

        resources {
          limits = {
            cpu    = each.value.cpu
            memory = each.value.memory
          }
        }

        dynamic "env" {
          for_each = each.value.env

          content {
            name  = env.key
            value = env.value
          }
        }

        dynamic "volume_mounts" {
          for_each = each.value.mounts_raw ? ["raw"] : []

          content {
            name       = volume_mounts.value
            mount_path = local.raw_mount_path
          }
        }
      }

      dynamic "volumes" {
        for_each = each.value.mounts_raw ? ["raw"] : []

        content {
          name = volumes.value

          gcs {
            bucket = google_storage_bucket.data["raw"].name
            # `transform-runtime` can only read the raw store.
            read_only = each.value.runtime == "transform"
          }
        }
      }
    }
  }
}
