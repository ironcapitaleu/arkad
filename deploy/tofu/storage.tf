resource "google_storage_bucket" "data" {
  for_each = local.data_buckets

  name                        = each.value
  location                    = var.region
  uniform_bucket_level_access = true
  public_access_prevention    = "enforced"
  force_destroy               = false

  # The raw store keeps one version per key. No data bucket keeps old versions.
  versioning {
    enabled = false
  }
}
