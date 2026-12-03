terraform {
  # 1.10.0 is the first release that accepts `lifecycle` in a `removed` block.
  required_version = ">= 1.10.0"

  required_providers {
    google = {
      source  = "hashicorp/google"
      version = "~> 8.12"
    }
  }
}
