terraform {
  # 1.11.0 is the first release with ephemeral resources and write-only attributes, which keep the
  # database password out of the state.
  required_version = ">= 1.11.0"

  required_providers {
    google = {
      source  = "hashicorp/google"
      version = "~> 8.12"
    }
    random = {
      source  = "hashicorp/random"
      version = "~> 3.9"
    }
    supabase = {
      source  = "supabase/supabase"
      version = "~> 1.12"
    }
  }
}
