locals {
  # Raise the number to set a new database password. The project and the secret then both take
  # the new password in one apply.
  database_password_version = 1
}

# A new value on each run. Only a create or a raised `database_password_version` sends it, so the
# value of the last such apply stays in use. No state and no plan holds it.
ephemeral "random_password" "database" {
  length = 40
  # Letters and digits need no escape in the connection string.
  special = false
}

# The project of the environment. `supabase/config.toml` holds its settings, and `supabase config
# push` writes them, so this configuration sets none.
resource "supabase_project" "this" {
  organization_id = var.organization_id
  name            = "arkad-${var.environment}"
  region          = var.supabase_region
  instance_size   = var.instance_size

  database_password_wo         = ephemeral.random_password.database.result
  database_password_wo_version = local.database_password_version

  # The project holds the database.
  lifecycle {
    prevent_destroy = true
  }
}

# The shared pooler of the project, which `api` uses in transaction mode.
data "supabase_pooler" "this" {
  project_ref = supabase_project.this.id
}
