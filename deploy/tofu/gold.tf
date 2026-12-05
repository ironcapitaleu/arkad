# The resources of the gold build: the dataset `gold` with its tables, procedures, and view, the
# bucket of the gold files, and the secret of the Pages deploy hook. `gold/design/daily_build.md`
# describes them. The tables come from `bigquery/gold/` and the procedures from `gold/sql/`, so a
# new file there adds a resource without an edit of this file.

resource "google_bigquery_dataset" "gold" {
  dataset_id                 = "gold"
  location                   = google_bigquery_dataset.silver.location
  description                = "The gold tables that the workflow `gold-daily` builds from silver each day, and that the job `gold-export` writes to gs://${local.gold_files_bucket}"
  delete_contents_on_destroy = false

  # `deployer` creates the dataset with `roles/bigquery.dataOwner`, which the same apply grants.
  depends_on = [google_project_iam_member.deployer]
}

# No table has deletion protection, so a change of a schema file that replaces a table applies. A
# run of `gold-daily` with `full: true` writes the rows of a replaced table again.
resource "google_bigquery_table" "gold" {
  for_each = local.gold_tables

  dataset_id          = google_bigquery_dataset.gold.dataset_id
  table_id            = each.key
  description         = each.value.description
  schema              = jsonencode(each.value.schema)
  clustering          = length(each.value.clustering) > 0 ? each.value.clustering : null
  deletion_protection = false
}

resource "google_bigquery_routine" "gold_build" {
  for_each = local.gold_build_selects

  dataset_id   = google_bigquery_dataset.gold.dataset_id
  routine_id   = "build_${each.key}"
  routine_type = "PROCEDURE"
  language     = "SQL"
  description  = "Empties the table `${each.key}` and inserts the rows of the SELECT of `gold/sql/${each.key}.sql`"
  definition_body = templatefile("${path.module}/bigquery/gold_build.sql.tftpl", {
    gold    = local.gold
    table   = each.key
    columns = join(", ", try([for field in local.gold_tables[each.key].schema : field.name], []))
    # The template drops one final `;` of the SELECT, also before a final comment, and ends the
    # INSERT with its own `;`.
    select = each.value
  })

  lifecycle {
    precondition {
      condition     = contains(keys(local.gold_tables), each.key)
      error_message = "The file `gold/sql/${each.key}.sql` has no schema file `deploy/tofu/bigquery/gold/${each.key}.json`."
    }
  }

  depends_on = [google_bigquery_table.gold]
}

resource "google_bigquery_routine" "gold_refresh_mirror" {
  dataset_id      = google_bigquery_dataset.gold.dataset_id
  routine_id      = "refresh_mirror"
  routine_type    = "PROCEDURE"
  language        = "SQL"
  description     = "Copies the changed as-is units of silver into `mirror_as_is_facts`, and writes `built_units`, `build_lock`, and `build_runs`. `mode` is `daily` or `full`"
  definition_body = templatefile("${path.module}/../../gold/sql/refresh_mirror.sql", { gold = local.gold, silver = local.silver })

  arguments {
    name      = "mode"
    data_type = jsonencode({ typeKind = "STRING" })
  }

  arguments {
    name      = "build_id"
    data_type = jsonencode({ typeKind = "STRING" })
  }

  depends_on = [google_bigquery_table.gold]
}

resource "google_bigquery_table" "gold_segment_labels" {
  dataset_id  = google_bigquery_dataset.gold.dataset_id
  table_id    = "segment_labels"
  description = "One row per row of `gold/segment_labels.csv`: the label of a segment member. A null `cik` matches every company"

  # A view holds no data, so a rename or a delete loses nothing.
  deletion_protection = false

  view {
    query          = local.gold_segment_labels_query
    use_legacy_sql = false
  }
}

resource "google_bigquery_dataset_iam_member" "gold_build_gold_editor" {
  dataset_id = google_bigquery_dataset.gold.dataset_id
  role       = "roles/bigquery.dataEditor"
  member     = google_service_account.gold_build.member
}

resource "google_bigquery_dataset_iam_member" "gold_build_silver_reader" {
  dataset_id = google_bigquery_dataset.silver.dataset_id
  role       = "roles/bigquery.dataViewer"
  member     = google_service_account.gold_build.member
}

resource "google_bigquery_dataset_iam_member" "gold_export_gold_reader" {
  dataset_id = google_bigquery_dataset.gold.dataset_id
  role       = "roles/bigquery.dataViewer"
  member     = google_service_account.gold_export.member
}

resource "google_bigquery_dataset_iam_member" "agent_gold_reader" {
  for_each = toset(var.agent_members)

  dataset_id = google_bigquery_dataset.gold.dataset_id
  role       = "roles/bigquery.dataViewer"
  member     = each.value
}

# The releases of the gold files. The Pages build of the frontend downloads them without a login,
# so anyone can read the bucket.
resource "google_storage_bucket" "gold_files" {
  name                        = local.gold_files_bucket
  location                    = var.region
  uniform_bucket_level_access = true
  public_access_prevention    = "inherited"
  force_destroy               = false

  versioning {
    enabled = false
  }

  lifecycle_rule {
    condition {
      age            = 90
      matches_prefix = ["releases/"]
    }

    action {
      type = "Delete"
    }
  }
}

# A project role cannot name `allUsers`, so public read is the one bucket binding of the
# configuration. `planner` reads its policy with the custom role `bucketPolicyReader`.
resource "google_storage_bucket_iam_member" "gold_files_public_reader" {
  bucket = google_storage_bucket.gold_files.name
  role   = "roles/storage.objectViewer"
  member = "allUsers"
}

# A person stores the URL of the deploy hook of the Pages project as a version of this secret, as
# `deploy/README.md`, "Store the Deploy Hook", says. No OpenTofu state holds the URL. Deletion
# protection keeps the version a person added.
resource "google_secret_manager_secret" "pages_deploy_hook" {
  secret_id           = "pages-deploy-hook"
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

# `daily-run` runs as `workflow-runtime` and reads the URL before it calls the hook.
resource "google_secret_manager_secret_iam_member" "workflow_runtime_pages_deploy_hook" {
  secret_id = google_secret_manager_secret.pages_deploy_hook.id
  role      = "roles/secretmanager.secretAccessor"
  member    = google_service_account.workflow_runtime.member
}
