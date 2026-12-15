locals {
  # The parts of the connection string of the pooler in transaction mode, which Supabase gives
  # with a placeholder in place of the password.
  pooler = regex(
    "^postgres(?:ql)?://(?P<user>[^:@/]+):[^@]*@(?P<address>[^/?]+)/(?P<database>[^?]+)$",
    data.supabase_pooler.this.url["transaction"],
  )
}

# The connection string of `api`, as `DATABASE_URL` reads it. The first apply writes the version,
# and so does each apply after a raise of `database_password_version`.
resource "google_secret_manager_secret" "database_url" {
  secret_id           = "api-database-url"
  deletion_protection = true

  replication {
    user_managed {
      replicas {
        location = var.region
      }
    }
  }
}

resource "google_secret_manager_secret_version" "database_url" {
  secret                 = google_secret_manager_secret.database_url.id
  secret_data_wo         = "postgresql://${local.pooler.user}:${ephemeral.random_password.database.result}@${local.pooler.address}/${local.pooler.database}?sslmode=require"
  secret_data_wo_version = local.database_password_version
}
