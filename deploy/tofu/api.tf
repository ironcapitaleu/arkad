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
