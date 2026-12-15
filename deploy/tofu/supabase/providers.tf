terraform {
  # `tofu init -backend-config=bucket=<project_id>-tofu-state` sets the bucket. The prefix keeps
  # this state apart from the other states in the same bucket.
  backend "gcs" {
    prefix = "supabase"
  }
}

# The provider reads the access token from the environment variable `SUPABASE_ACCESS_TOKEN`.
provider "supabase" {}

provider "google" {
  project = var.project_id
  region  = var.region
}
