terraform {
  # `tofu init -backend-config=bucket=<project_id>-tofu-state` sets the bucket. The prefix keeps
  # this state apart from the state of `deploy/tofu/` in the same bucket.
  backend "gcs" {
    prefix = "cloudflare"
  }
}

# The provider reads the API token from the environment variable `CLOUDFLARE_API_TOKEN`.
provider "cloudflare" {}
