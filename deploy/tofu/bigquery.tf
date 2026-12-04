resource "google_bigquery_dataset" "silver" {
  dataset_id                 = "silver"
  location                   = var.region
  description                = "The silver datasets of gs://${local.data_buckets["datasets"]}: one external table over every unit, and one view over the current units, per dataset"
  delete_contents_on_destroy = false

  # `deployer` creates the dataset with `roles/bigquery.dataOwner`, which the same apply grants.
  depends_on = [google_project_iam_member.deployer]
}

# Each table reads the files in GCS and stores nothing. The schema comes from `bigquery/`, because
# an empty bucket holds no file to detect a schema from.
resource "google_bigquery_table" "silver_all_units" {
  for_each = local.silver_tables

  dataset_id  = google_bigquery_dataset.silver.dataset_id
  table_id    = each.key
  description = "Every unit of `${each.value.dataset}` in GCS, the replaced units and the files of failed attempts included. Read the view `${each.value.dataset}` instead"

  # A table holds no data, so a rename or a delete loses nothing.
  deletion_protection = false

  external_data_configuration {
    autodetect           = false
    source_format        = "PARQUET"
    source_uris          = ["gs://${local.data_buckets["datasets"]}/${each.value.files}"]
    schema               = file("${path.module}/bigquery/${each.value.dataset}.json")
    decimal_target_types = ["BIGNUMERIC"]

    hive_partitioning_options {
      mode              = "CUSTOM"
      source_uri_prefix = "gs://${local.data_buckets["datasets"]}/${each.value.dataset}/${each.value.folder_keys}"
    }

    parquet_options {
      enable_list_inference = true
    }
  }
}

# The rows of the current units of `unit_manifests`. Each other view takes its files from it.
resource "google_bigquery_table" "silver_current_unit_manifests" {
  dataset_id  = google_bigquery_dataset.silver.dataset_id
  table_id    = "unit_manifests"
  description = "The rows of `unit_manifests` of the current units: per unit key the latest `written_at`, and for a series dataset the units of the newest base run that counts and of each later delta run that counts"

  # A view holds no data, so a rename or a delete loses nothing.
  deletion_protection = false

  view {
    query          = local.current_unit_manifests_query
    use_legacy_sql = false
  }

  depends_on = [google_bigquery_table.silver_all_units]
}

resource "google_bigquery_table" "silver_current_units" {
  for_each = local.silver_views

  dataset_id  = google_bigquery_dataset.silver.dataset_id
  table_id    = each.key
  description = each.value.description

  # A view holds no data, so a rename or a delete loses nothing.
  deletion_protection = false

  view {
    query          = each.value.query
    use_legacy_sql = false
  }

  depends_on = [google_bigquery_table.silver_all_units, google_bigquery_table.silver_current_unit_manifests]
}

# The segment values of `standardized_facts`, one row per pair of dimensions, so a query filters on
# an axis and a member.
resource "google_bigquery_table" "silver_segments" {
  dataset_id  = google_bigquery_dataset.silver.dataset_id
  table_id    = "segments"
  description = "One row per current segment value of `standardized_facts` and per pair of its dimensions: the entity, period, axis, member, and standard concept, with all dimensions of the value"

  # A view holds no data, so a rename or a delete loses nothing.
  deletion_protection = false

  view {
    query          = templatefile("${path.module}/bigquery/segments.sql.tftpl", { silver = local.silver })
    use_legacy_sql = false
  }

  depends_on = [google_bigquery_table.silver_current_units]
}

# The views `income_statements`, `balance_sheets`, and `cash_flow_statements`: one row per entity,
# fiscal year, and currency, with one column per line of the statement.
resource "google_bigquery_table" "silver_statements" {
  for_each = local.statement_views

  dataset_id  = google_bigquery_dataset.silver.dataset_id
  table_id    = each.key
  description = "One row per entity, fiscal year end, and currency: the current consolidated values of `standardized_facts` for the lines of the ${each.value.statement}"

  # A view holds no data, so a rename or a delete loses nothing.
  deletion_protection = false

  view {
    query          = templatefile("${path.module}/bigquery/statement.sql.tftpl", { silver = local.silver, statement = each.value.statement, lines = each.value.lines })
    use_legacy_sql = false
  }

  depends_on = [google_bigquery_table.silver_current_units]
}

resource "google_bigquery_dataset_iam_member" "agent_silver_reader" {
  for_each = toset(var.agent_members)

  dataset_id = google_bigquery_dataset.silver.dataset_id
  role       = "roles/bigquery.dataViewer"
  member     = each.value
}
