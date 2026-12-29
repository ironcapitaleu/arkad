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
# versioning is on. The members of `agent_members` write the keys, so an environment without one has no such bucket.
# The job `gold-export` adds a report per release and benchmark.
resource "google_storage_bucket" "benchmarks" {
  count = local.has_benchmarks_bucket ? 1 : 0

  name                        = local.benchmarks_bucket
  location                    = var.region
  uniform_bucket_level_access = true
  public_access_prevention    = "enforced"
  force_destroy               = false

  versioning {
    enabled = true
  }
}
