resource "google_artifact_registry_repository" "images" {
  repository_id = "arkad"
  location      = var.region
  format        = "DOCKER"
  description   = "The images of the binaries in ${var.environment}"

  docker_config {
    immutable_tags = true
  }

  cleanup_policy_dry_run = false

  # A keep policy wins over a delete policy. Every environment keeps the 10 most recent versions
  # of each image. Only production has tags `v*`, so only production keeps every release image.
  cleanup_policies {
    id     = "keep-releases"
    action = "KEEP"

    condition {
      tag_state    = "TAGGED"
      tag_prefixes = ["v"]
    }
  }

  cleanup_policies {
    id     = "keep-most-recent"
    action = "KEEP"

    most_recent_versions {
      keep_count = 10
    }
  }

  cleanup_policies {
    id     = "delete-after-30-days"
    action = "DELETE"

    condition {
      tag_state  = "ANY"
      older_than = "2592000s"
    }
  }
}
