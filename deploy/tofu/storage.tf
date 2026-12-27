resource "google_storage_bucket" "data" {
  for_each = local.data_buckets

  name                        = each.value
  location                    = var.region
  uniform_bucket_level_access = true
  public_access_prevention    = "enforced"
  force_destroy               = false

  versioning {
    enabled = false
  }
}

# The answer keys and the reports of the benchmarks. Both are private, and no other place keeps an older version, so
# versioning is on. Only the members of `agent_members` write here, so an environment without one has no such bucket.
resource "google_storage_bucket" "benchmarks" {
  count = length(var.agent_members) > 0 ? 1 : 0

  name                        = local.benchmarks_bucket
  location                    = var.region
  uniform_bucket_level_access = true
  public_access_prevention    = "enforced"
  force_destroy               = false

  versioning {
    enabled = true
  }
}
