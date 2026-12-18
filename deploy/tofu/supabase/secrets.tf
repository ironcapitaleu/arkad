locals {
  # The parts of the connection string of the pooler in transaction mode, which Supabase gives
  # with a placeholder in place of the password.
  pooler = regex(
    "^postgres(?:ql)?://(?P<user>[^:@/]+):[^@]*@(?P<address>[^/?]+)/(?P<database>[^?]+)(?:\\?.*)?$",
    data.supabase_pooler.this.url["transaction"],
  )
}

# The root of GCP in `deploy/tofu/` creates the secret without a value. A plan here fails until
# that root has applied.
data "google_secret_manager_secret" "api_database_url" {
  secret_id = "api-database-url"
}

# The connection string of `api`, as `DATABASE_URL` reads it. The first apply writes the version,
# and so does each apply after a raise of `database_password_version`.
resource "google_secret_manager_secret_version" "api_database_url" {
  secret                 = data.google_secret_manager_secret.api_database_url.id
  secret_data_wo         = "postgresql://${local.pooler.user}:${ephemeral.random_password.database.result}@${local.pooler.address}/${local.pooler.database}?sslmode=require"
  secret_data_wo_version = var.database_password_version

  # A new password replaces the version. The new version exists before the old one goes, so the
  # secret always has a version to read.
  lifecycle {
    create_before_destroy = true
  }
}
