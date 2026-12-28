# The connection string of `api` to the Supabase project of the environment. `deploy/tofu/supabase/`
# writes each version, in the apply that sets the database password. No OpenTofu state holds the
# value. Deletion protection keeps the versions of that root.
resource "google_secret_manager_secret" "api_database_url" {
  secret_id           = "api-database-url"
  deletion_protection = true

  replication {
    user_managed {
      replicas {
        location = var.region
      }
    }
  }

  # `deployer` creates the secret with `roles/secretmanager.admin`, which the same apply grants.
  depends_on = [google_project_iam_member.deployer]
}

# `api` runs as `api-runtime` and reads the connection string at the start of an instance.
resource "google_secret_manager_secret_iam_member" "api_runtime_api_database_url" {
  secret_id = google_secret_manager_secret.api_database_url.id
  role      = "roles/secretmanager.secretAccessor"
  member    = google_service_account.api_runtime.member
}

resource "google_cloud_run_v2_service" "api" {
  name     = "api"
  location = var.region
  ingress  = "INGRESS_TRAFFIC_ALL"

  # The service holds no data. If its first revision does not start, OpenTofu marks the service as
  # tainted, and the next apply replaces it. Deletion protection stops that replace.
  deletion_protection = false

  # The limits hold for the service, not for one revision. So during a deploy, the old and the new
  # revision share the instances, and with them the connections to the database.
  scaling {
    min_instance_count = 0
    max_instance_count = var.api_max_instances
  }

  # A person can send the traffic to an older revision by hand. Without this block, each later deploy
  # keeps that choice, and its new revision gets no traffic.
  traffic {
    type    = "TRAFFIC_TARGET_ALLOCATION_TYPE_LATEST"
    percent = 100
  }

  template {
    service_account = google_service_account.api_runtime.email

    containers {
      image = var.images["api"]

      resources {
        limits = {
          cpu    = "1"
          memory = "512Mi"
        }
        # An instance gets CPU only while it starts or handles a request. The provider turns this
        # off if `resources` is set without it.
        cpu_idle = true
      }

      env {
        name  = "SUPABASE_URL"
        value = "https://${var.supabase_project_ref}.supabase.co"
      }

      env {
        name  = "SITE_URL"
        value = var.site_url
      }

      # Without the variable, `/mcp` accepts API keys only.
      dynamic "env" {
        for_each = var.api_public_url == "" ? [] : [var.api_public_url]

        content {
          name  = "API_PUBLIC_URL"
          value = env.value
        }
      }

      env {
        name  = "PLAN_LIMITS"
        value = var.plan_limits
      }

      env {
        name  = "API_KEY_ENVIRONMENT"
        value = var.api_key_environment
      }

      env {
        name  = "INTERNAL_DOCS_ENABLED"
        value = tostring(var.api_internal_docs_enabled)
      }

      # `deploy/tofu/supabase/` writes the versions, so this root knows no version number.
      env {
        name = "DATABASE_URL"

        value_source {
          secret_key_ref {
            secret  = google_secret_manager_secret.api_database_url.secret_id
            version = "latest"
          }
        }
      }

      # `api` listens only after it fetched the public keys of Supabase, which can take 5 seconds.
      startup_probe {
        period_seconds    = 1
        timeout_seconds   = 1
        failure_threshold = 30

        http_get {
          path = "/health"
        }
      }
    }
  }

  # Cloud Run checks both roles when it creates the service. A new role can take some minutes to
  # take effect, so the first apply can still fail. The next apply then succeeds.
  depends_on = [
    google_secret_manager_secret_iam_member.api_runtime_api_database_url,
    google_service_account_iam_member.deployer_runtime_user,
  ]
}

# Anyone can call the `run.app` address. `api` itself checks the login token or the API key.
resource "google_cloud_run_v2_service_iam_member" "api_public_invoker" {
  name     = google_cloud_run_v2_service.api.name
  location = google_cloud_run_v2_service.api.location
  role     = "roles/run.invoker"
  member   = "allUsers"

  # A replaced service loses its bindings, and only its `uid` shows the replace.
  lifecycle {
    replace_triggered_by = [google_cloud_run_v2_service.api.uid]
  }
}
