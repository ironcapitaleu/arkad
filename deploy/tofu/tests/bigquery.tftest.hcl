# Checks the BigQuery dataset `silver`, its external tables, its views, and the roles on it. The mock
# provider needs no credentials: run `tofu init -backend=false` and `tofu test` in `deploy/tofu/`.

mock_provider "google" {
  mock_resource "google_iam_workload_identity_pool" {
    defaults = {
      name = "projects/123/locations/global/workloadIdentityPools/github"
    }
  }

  mock_resource "google_service_account" {
    defaults = {
      name   = "projects/arkad-dev-516509/serviceAccounts/sa@arkad-dev-516509.iam.gserviceaccount.com"
      member = "serviceAccount:sa@arkad-dev-516509.iam.gserviceaccount.com"
    }
  }
}

variables {
  environment            = "development"
  project_id             = "arkad-dev-516509"
  region                 = "europe-west6"
  github_repository      = "ironcapitaleu/arkad"
  github_repository_id   = "851844471"
  planner_principal_set  = "attribute.repository/ironcapitaleu/arkad"
  deployer_principal_set = "attribute.ref/refs/heads/main"
  agent_members          = []
  sec_user_agent         = "Example Org ops@example.com"
  images = {
    backfill      = "europe-west6-docker.pkg.dev/arkad-dev-516509/arkad/backfill@sha256:1111111111111111111111111111111111111111111111111111111111111111"
    daily-filings = "europe-west6-docker.pkg.dev/arkad-dev-516509/arkad/daily-filings@sha256:2222222222222222222222222222222222222222222222222222222222222222"
    transform     = "europe-west6-docker.pkg.dev/arkad-dev-516509/arkad/transform@sha256:3333333333333333333333333333333333333333333333333333333333333333"
    series        = "europe-west6-docker.pkg.dev/arkad-dev-516509/arkad/series@sha256:4444444444444444444444444444444444444444444444444444444444444444"
    gold-export   = "europe-west6-docker.pkg.dev/arkad-dev-516509/arkad/gold-export@sha256:5555555555555555555555555555555555555555555555555555555555555555"
  }
}

run "should_place_the_dataset_in_the_region_for_silver" {
  command = plan

  assert {
    condition     = "${google_bigquery_dataset.silver.dataset_id} ${google_bigquery_dataset.silver.location}" == "silver europe-west6"
    error_message = "Got '${google_bigquery_dataset.silver.dataset_id} ${google_bigquery_dataset.silver.location}'."
  }
}

run "should_create_an_external_table_for_every_silver_dataset" {
  command = plan

  assert {
    condition     = jsonencode(sort(distinct([for table in google_bigquery_table.silver_all_units : table.external_data_configuration[0].hive_partitioning_options[0].source_uri_prefix]))) == jsonencode(["gs://arkad-dev-516509-datasets/as_is_facts/{source:STRING}/{unit_key:STRING}", "gs://arkad-dev-516509-datasets/candidates/{source:STRING}/{unit_key:STRING}", "gs://arkad-dev-516509-datasets/filings/{source:STRING}/{unit_key:STRING}", "gs://arkad-dev-516509-datasets/findings/{source:STRING}/{unit_key:STRING}", "gs://arkad-dev-516509-datasets/findings/{unit_key:STRING}", "gs://arkad-dev-516509-datasets/standardized_facts/{unit_key:STRING}", "gs://arkad-dev-516509-datasets/taxonomy_elements/{unit_key:STRING}", "gs://arkad-dev-516509-datasets/unit_manifests/{execution:STRING}"])
    error_message = "Got '${jsonencode([for table in google_bigquery_table.silver_all_units : table.external_data_configuration[0].hive_partitioning_options[0].source_uri_prefix])}'."
  }
}

run "should_split_the_files_by_the_source_folder_for_findings" {
  command = plan

  assert {
    condition     = jsonencode([for key in ["findings_all_units_by_source", "findings_all_units_of_series"] : google_bigquery_table.silver_all_units[key].external_data_configuration[0].source_uris]) == jsonencode([["gs://arkad-dev-516509-datasets/findings/source=*"], ["gs://arkad-dev-516509-datasets/findings/unit_key=*"]])
    error_message = "Got '${jsonencode([for key in ["findings_all_units_by_source", "findings_all_units_of_series"] : google_bigquery_table.silver_all_units[key].external_data_configuration[0].source_uris])}'."
  }
}

run "should_read_parquet_with_lists_and_big_decimals_for_every_external_table" {
  command = plan

  assert {
    condition     = alltrue([for table in google_bigquery_table.silver_all_units : table.external_data_configuration[0].source_format == "PARQUET" && table.external_data_configuration[0].autodetect == false && table.external_data_configuration[0].parquet_options[0].enable_list_inference && table.external_data_configuration[0].decimal_target_types == toset(["BIGNUMERIC"]) && table.external_data_configuration[0].hive_partitioning_options[0].mode == "CUSTOM"])
    error_message = "Got '${jsonencode([for table in google_bigquery_table.silver_all_units : [table.external_data_configuration[0].source_format, table.external_data_configuration[0].autodetect, table.external_data_configuration[0].decimal_target_types]])}'."
  }
}

# The writer checks in one schema snapshot per schema version of a dataset. A new column in the
# newest snapshot must reach `bigquery/`. The test compares the top-level column names, not the types.
run "should_name_the_columns_of_the_schema_snapshot_for_every_external_table" {
  command = plan

  assert {
    condition = alltrue([for dataset, row in {
      as_is_facts        = "as_is_fact_row"
      filings            = "filing_row"
      candidates         = "candidate_row"
      standardized_facts = "standardized_fact_row"
      findings           = "finding_row"
      taxonomy_elements  = "taxonomy_element_row"
      unit_manifests     = "unit_manifest_row"
      } : jsonencode([for field in jsondecode(file("${path.module}/bigquery/${dataset}.json")) : field.name]) == jsonencode(flatten(regexall("(?m)^([a-z0-9_]+):", file("${path.module}/../../sec/src/lib/datasets/implementations/${row}/schema_v${max([for snapshot in fileset("${path.module}/../../sec/src/lib/datasets/implementations/${row}", "schema_v*.txt") : tonumber(regex("[0-9]+", snapshot))]...)}.txt"))))
    ])
    error_message = "A file of `bigquery/` names other columns than the schema snapshot of its dataset."
  }
}

# The writer names each list element `item`, and BigQuery reads it as a field of each element. A
# list column without that field reads every value as NULL. The check covers the list columns of
# the top level and of the element of a list, such as `inputs.item.dimensions`. It does not reach a
# deeper list.
run "should_hold_one_field_named_item_for_every_list_column" {
  command = plan

  assert {
    condition = alltrue(flatten([for table in google_bigquery_table.silver_all_units : [
      for field in flatten([for column in jsondecode(table.external_data_configuration[0].schema) : concat([column], try(column.fields[0].fields, []))]) :
      length(try(field.fields, [])) == 1 && try(field.fields[0].name, "") == "item" if field.mode == "REPEATED"
    ]]))
    error_message = "Got '${jsonencode(flatten([for key, table in google_bigquery_table.silver_all_units : [
      for field in flatten([for column in jsondecode(table.external_data_configuration[0].schema) : concat([column], try(column.fields[0].fields, []))]) :
      "${key}.${field.name}: ${jsonencode([for inner in try(field.fields, []) : inner.name])}" if field.mode == "REPEATED"
    ]]))}'."
  }
}

# A column with the name of a folder key of its own path would clash with the column that the
# folder adds.
run "should_name_no_column_after_a_folder_key_for_every_external_table" {
  command = plan

  assert {
    condition     = alltrue([for table in google_bigquery_table.silver_all_units : length(setintersection([for field in jsondecode(table.external_data_configuration[0].schema) : field.name], flatten(regexall("\\{([a-z_]+):", table.external_data_configuration[0].hive_partitioning_options[0].source_uri_prefix)))) == 0])
    error_message = "Got '${jsonencode({ for key, table in google_bigquery_table.silver_all_units : key => setintersection([for field in jsondecode(table.external_data_configuration[0].schema) : field.name], flatten(regexall("\\{([a-z_]+):", table.external_data_configuration[0].hive_partitioning_options[0].source_uri_prefix))) })}'."
  }
}

run "should_create_a_view_for_every_silver_dataset" {
  command = plan

  assert {
    condition     = jsonencode(sort(concat(keys(google_bigquery_table.silver_current_units), [google_bigquery_table.silver_current_unit_manifests.table_id]))) == jsonencode(["as_is_facts", "candidates", "filings", "findings", "standardized_facts", "taxonomy_elements", "unit_manifests"])
    error_message = "Got '${jsonencode(concat(keys(google_bigquery_table.silver_current_units), [google_bigquery_table.silver_current_unit_manifests.table_id]))}'."
  }
}

run "should_read_only_the_files_of_the_current_units_for_the_view_filings" {
  command = plan

  assert {
    condition     = google_bigquery_table.silver_current_units["filings"].view[0].query == "-- The rows of `filings` in the files of its current units.\nSELECT *\nFROM `arkad-dev-516509.silver.filings_all_units`\nWHERE _FILE_NAME IN (\n  SELECT CONCAT('gs://arkad-dev-516509-datasets/', file.item.path)\n  FROM `arkad-dev-516509.silver.unit_manifests`, UNNEST(files) AS file\n  WHERE dataset = 'filings'\n)\n"
    error_message = "Got '${google_bigquery_table.silver_current_units["filings"].view[0].query}'."
  }
}

run "should_join_both_tables_with_a_null_source_for_series_rows_for_the_view_findings" {
  command = plan

  assert {
    condition     = google_bigquery_table.silver_current_units["findings"].view[0].query == "-- The rows of `findings` in the files of its current units.\nSELECT * EXCEPT (source, unit_key), source, unit_key\nFROM `arkad-dev-516509.silver.findings_all_units_by_source`\nWHERE _FILE_NAME IN (\n  SELECT CONCAT('gs://arkad-dev-516509-datasets/', file.item.path)\n  FROM `arkad-dev-516509.silver.unit_manifests`, UNNEST(files) AS file\n  WHERE dataset = 'findings'\n)\nUNION ALL\nSELECT * EXCEPT (unit_key), CAST(NULL AS STRING) AS source, unit_key\nFROM `arkad-dev-516509.silver.findings_all_units_of_series`\nWHERE _FILE_NAME IN (\n  SELECT CONCAT('gs://arkad-dev-516509-datasets/', file.item.path)\n  FROM `arkad-dev-516509.silver.unit_manifests`, UNNEST(files) AS file\n  WHERE dataset = 'findings'\n)\n"
    error_message = "Got '${google_bigquery_table.silver_current_units["findings"].view[0].query}'."
  }
}

run "should_read_the_external_table_of_unit_manifests_for_the_view_unit_manifests" {
  command = plan

  assert {
    condition     = strcontains(google_bigquery_table.silver_current_unit_manifests.view[0].query, "FROM `arkad-dev-516509.silver.unit_manifests_all_units`")
    error_message = "Got '${google_bigquery_table.silver_current_unit_manifests.view[0].query}'."
  }
}

run "should_read_the_current_values_with_dimensions_of_standardized_facts_for_the_view_segments" {
  command = plan

  assert {
    condition     = "${google_bigquery_table.silver_segments.table_id}\n${google_bigquery_table.silver_segments.view[0].query}" == "segments\n-- One row per segment value of `standardized_facts` and per pair of its dimensions. The current\n-- row of a key follows `silver_layer.md`, \"`standardized_facts`\".\nWITH current_values AS (\n  SELECT *\n  FROM `arkad-dev-516509.silver.standardized_facts`\n  WHERE ARRAY_LENGTH(dimensions) > 0\n  QUALIFY ROW_NUMBER() OVER (\n    PARTITION BY entity_scheme, entity_id, concept, period_end, quarters, unit,\n      TO_JSON_STRING(dimensions), IF(quarters = 0, period_start, NULL)\n    ORDER BY computed_at DESC, loaded_at DESC\n  ) = 1\n)\nSELECT\n  entity_scheme, entity_id, concept, period_start, period_end, quarters,\n  pair.item.axis AS axis, pair.item.member AS member, dimensions,\n  unit, value, confidence, rule, restated, scope\nFROM current_values, UNNEST(dimensions) AS pair\nWHERE change != 'removed'\n"
    error_message = "Got '${google_bigquery_table.silver_segments.table_id}\n${google_bigquery_table.silver_segments.view[0].query}'."
  }
}

run "should_use_standard_sql_for_every_view" {
  command = plan

  assert {
    condition     = alltrue([for view in concat(values(google_bigquery_table.silver_current_units), [google_bigquery_table.silver_current_unit_manifests, google_bigquery_table.silver_segments]) : view.view[0].use_legacy_sql == false])
    error_message = "A view uses legacy SQL."
  }
}

run "should_grant_the_bigquery_data_owner_role_for_deployer" {
  command = plan

  assert {
    condition     = contains(keys(google_project_iam_member.deployer), "roles/bigquery.dataOwner")
    error_message = "Got '${jsonencode(keys(google_project_iam_member.deployer))}'."
  }
}

run "should_grant_no_dataset_role_when_agent_members_is_empty" {
  command = plan

  assert {
    condition     = length(google_bigquery_dataset_iam_member.agent_silver_reader) == 0
    error_message = "Got ${length(google_bigquery_dataset_iam_member.agent_silver_reader)} bindings."
  }
}

run "should_grant_only_data_viewer_on_the_dataset_when_agent_members_has_one_member" {
  command = plan

  variables {
    agent_members = ["serviceAccount:arkad-dev-agent@arkad-dev-516509.iam.gserviceaccount.com"]
  }

  assert {
    condition     = jsonencode([for binding in google_bigquery_dataset_iam_member.agent_silver_reader : "${binding.dataset_id} ${binding.role} ${binding.member}"]) == jsonencode(["silver roles/bigquery.dataViewer serviceAccount:arkad-dev-agent@arkad-dev-516509.iam.gserviceaccount.com"])
    error_message = "Got '${jsonencode([for binding in google_bigquery_dataset_iam_member.agent_silver_reader : "${binding.dataset_id} ${binding.role} ${binding.member}"])}'."
  }
}
