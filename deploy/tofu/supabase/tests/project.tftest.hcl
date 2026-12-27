# Checks the project, the version of the secret, and the variables. The mock providers need no
# credentials: run `tofu init -backend=false` and `tofu test` in `deploy/tofu/supabase/`, with
# OpenTofu 1.12 or later.

mock_provider "google" {}

mock_provider "random" {}

mock_provider "supabase" {}

# An override replaces the provider at plan time too, so every run plans. The project has
# `prevent_destroy`, so a run that applies cannot destroy it after the test.
override_resource {
  target = supabase_project.this
  values = {
    id = "abcdefghijklmnopqrst"
  }
}

# The shape of the strings that the Management API returns, with the placeholder of the password.
override_data {
  target = data.supabase_pooler.this
  values = {
    url = {
      transaction = "postgresql://postgres.abcdefghijklmnopqrst:[YOUR-PASSWORD]@aws-0-eu-central-2.pooler.supabase.com:6543/postgres"
      session     = "postgresql://postgres.abcdefghijklmnopqrst:[YOUR-PASSWORD]@aws-0-eu-central-2.pooler.supabase.com:5432/postgres"
    }
  }
}

variables {
  environment     = "production"
  project_id      = "arkad-prod"
  organization_id = "zyxwvutsrqponmlkjihg"
  supabase_region = "eu-central-2"
  instance_size   = "nano"

  database_password_version = 1
}

run "should_name_the_project_after_the_environment" {
  command = plan

  assert {
    condition     = supabase_project.this.name == "arkad-production"
    error_message = "The project name must be `arkad-<environment>`."
  }
}

run "should_create_the_project_in_the_supabase_region" {
  command = plan

  assert {
    condition     = supabase_project.this.region == "eu-central-2"
    error_message = "The project must be in `supabase_region`."
  }
}

run "should_create_the_project_with_the_instance_size" {
  command = plan

  assert {
    condition     = supabase_project.this.instance_size == "nano"
    error_message = "The project must have `instance_size`."
  }
}

run "should_give_the_project_and_the_secret_the_same_password_version" {
  command = plan

  assert {
    condition     = tostring(supabase_project.this.database_password_wo_version) == google_secret_manager_secret_version.api_database_url.secret_data_wo_version
    error_message = "The project and the secret must take a new password in the same apply."
  }
}

run "should_point_the_supabase_url_to_the_project" {
  command = plan

  assert {
    condition     = output.supabase_url == "https://abcdefghijklmnopqrst.supabase.co"
    error_message = "`supabase_url` must be the URL of the project, from which `api` fetches the public keys."
  }
}

run "should_reject_an_invalid_instance_size" {
  command = plan

  variables {
    instance_size = "tiny"
  }

  expect_failures = [var.instance_size]
}

run "should_reject_an_invalid_environment" {
  command = plan

  variables {
    environment = ""
  }

  expect_failures = [var.environment]
}

run "should_reject_an_invalid_project_id" {
  command = plan

  variables {
    project_id = ""
  }

  expect_failures = [var.project_id]
}

run "should_reject_an_invalid_organization_id" {
  command = plan

  variables {
    organization_id = ""
  }

  expect_failures = [var.organization_id]
}

run "should_reject_an_invalid_supabase_region" {
  command = plan

  variables {
    supabase_region = ""
  }

  expect_failures = [var.supabase_region]
}

run "should_reject_an_invalid_database_password_version" {
  command = plan

  variables {
    database_password_version = 0
  }

  expect_failures = [var.database_password_version]
}
