terraform {
  # `tofu init -backend-config=bucket=<project_id>-tofu-state` sets the bucket.
  backend "gcs" {
    prefix = "state"
  }
}

provider "google" {
  project = var.project_id
  region  = var.region
}
