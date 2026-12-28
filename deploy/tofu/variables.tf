variable "environment" {
  description = "The name of the environment, such as `development`. Resource names and the check of `api_public_url` read it."
  type        = string

  validation {
    condition     = can(regex("^[a-z][a-z0-9-]*$", var.environment))
    error_message = "The variable `environment` must be lowercase letters, digits, and hyphens, and start with a letter. Got '${var.environment}'."
  }
}

variable "project_id" {
  description = "The ID of the GCP project of the environment."
  type        = string

  validation {
    condition     = can(regex("^[a-z][a-z0-9-]{4,28}[a-z0-9]$", var.project_id))
    error_message = "The variable `project_id` must be a GCP project ID. Got '${var.project_id}'."
  }
}

variable "region" {
  description = "The region of every resource, such as `europe-west6`."
  type        = string

  validation {
    condition     = can(regex("^[a-z]+-[a-z]+[0-9]+$", var.region))
    error_message = "The variable `region` must be a GCP region. Got '${var.region}'."
  }
}

variable "github_repository" {
  description = "The GitHub repository, as `<owner>/<name>`, whose tokens the provider of Workload Identity Federation accepts."
  type        = string

  validation {
    condition     = can(regex("^[A-Za-z0-9-]+/[A-Za-z0-9_.-]+$", var.github_repository))
    error_message = "The variable `github_repository` must be `<owner>/<name>`. Got '${var.github_repository}'."
  }
}

variable "github_repository_id" {
  description = "The numeric ID of `github_repository`, as `gh api repos/<owner>/<name> --jq .id` prints it."
  type        = string

  validation {
    condition     = can(regex("^[0-9]+$", var.github_repository_id))
    error_message = "The variable `github_repository_id` must be digits. Got '${var.github_repository_id}'."
  }
}

variable "planner_principal_set" {
  description = "The attribute of the GitHub token that `planner` trusts, such as `attribute.repository/ironcapitaleu/arkad`."
  type        = string

  validation {
    condition     = can(regex("^attribute\\.(repository|ref|environment)/.+$", var.planner_principal_set))
    error_message = "The variable `planner_principal_set` must be `attribute.<repository|ref|environment>/<value>`. Got '${var.planner_principal_set}'."
  }
}

variable "deployer_principal_set" {
  description = "The attribute of the GitHub token that `deployer` trusts, such as `attribute.ref/refs/heads/main`."
  type        = string

  validation {
    condition     = can(regex("^attribute\\.(repository|ref|environment)/.+$", var.deployer_principal_set))
    error_message = "The variable `deployer_principal_set` must be `attribute.<repository|ref|environment>/<value>`. Got '${var.deployer_principal_set}'."
  }
}

variable "agent_members" {
  description = "The members that get `roles/storage.objectAdmin` on the data buckets and the bucket of the benchmarks, the roles to run and read the jobs and the workflows, the role to read the metrics, and the roles to query the BigQuery datasets `silver` and `gold`, such as the agent account of development, or `[]`."
  type        = list(string)

  validation {
    condition     = alltrue([for member in var.agent_members : can(regex("^serviceAccount:[^@]+@[^@]+$", member))])
    error_message = "Each entry of `agent_members` must be `serviceAccount:<email>`."
  }
}

variable "images" {
  description = "The image of each binary, by image name: `backfill`, `daily-filings`, `transform`, `series`, `gold-export`, and `api`. Each value is `<repository>/<image name>@sha256:<digest>`."
  type        = map(string)

  validation {
    condition     = toset(keys(var.images)) == toset(["backfill", "daily-filings", "transform", "series", "gold-export", "api"])
    error_message = "The variable `images` must have exactly the keys `backfill`, `daily-filings`, `transform`, `series`, `gold-export`, and `api`. Got '${join(", ", keys(var.images))}'."
  }

  validation {
    condition     = alltrue([for name, image in var.images : can(regex("^[a-z0-9.-]+(/[a-z0-9._-]+)+/${name}@sha256:[0-9a-f]{64}$", image))])
    error_message = "Each value of `images` must be `<repository>/<key>@sha256:<64 hex digits>`."
  }
}

variable "sec_user_agent" {
  description = "The `User-Agent` of every SEC request of the extract jobs, `<Company Name> <email>`."
  type        = string

  validation {
    condition     = can(regex("^.*\\S.* [a-zA-Z0-9._%+-]+@[a-zA-Z0-9.-]+\\.[a-zA-Z]{2,}$", var.sec_user_agent))
    error_message = "The variable `sec_user_agent` must be `<Company Name> <email>`, as the SEC asks."
  }

  # The binaries send this placeholder, `DEFAULT_SEC_USER_AGENT` of
  # `sec/src/lib/shared/user_agent/constants.rs`, when `ARKAD_SEC_USER_AGENT` is unset.
  validation {
    condition     = var.sec_user_agent != "Test Company contact@test.com"
    error_message = "The variable `sec_user_agent` must name a real contact, not the placeholder of the binaries."
  }
}

variable "supabase_project_ref" {
  description = "The reference of the Supabase project of the environment, the output `project_ref` of `deploy/tofu/supabase/`. `api` reads the public keys for login tokens from `https://<reference>.supabase.co`."
  type        = string

  validation {
    condition     = can(regex("^[a-z]{20}$", var.supabase_project_ref))
    error_message = "The variable `supabase_project_ref` must be 20 lowercase letters. Got '${var.supabase_project_ref}'."
  }
}

variable "plan_limits" {
  description = "The limits and the depth of each plan, as the JSON value `PLAN_LIMITS` of `api`. The rustdoc of `api::config::plan_limits` describes the shape."
  type        = string

  # `api` checks the full shape at its start, and a revision that does not start gets no traffic.
  validation {
    condition     = try(length(setsubtract(["free", "screener_pro", "api_developer", "api_business"], keys(jsondecode(var.plan_limits).plans))) == 0 && can(jsondecode(var.plan_limits).login), false)
    error_message = "The variable `plan_limits` must be a JSON object with the key `login`, and the key `plans` with `free`, `screener_pro`, `api_developer`, and `api_business`."
  }
}

variable "api_key_environment" {
  description = "The environment of the API keys that `api` creates and accepts: `live` in production, `test` elsewhere."
  type        = string

  validation {
    condition     = contains(["live", "test"], var.api_key_environment)
    error_message = "The variable `api_key_environment` must be `live` or `test`. Got '${var.api_key_environment}'."
  }
}

variable "api_internal_docs_enabled" {
  description = "Whether `api` serves the Swagger UI at `/internal/docs`."
  type        = bool
  nullable    = false
}

variable "site_url" {
  description = "The base URL of our website. `api` reads the company data below `/data` of it, and only its pages can call the routes under `/v1/account` from a browser."
  type        = string
  nullable    = false

  validation {
    condition     = can(regex("^https://[a-z0-9.-]+$", var.site_url))
    error_message = "The variable `site_url` must be an `https` URL without a path or a trailing slash. Got '${var.site_url}'."
  }
}

variable "api_public_url" {
  description = "The public address of `api`, which turns on the OAuth sign-in of `/mcp`. An empty value leaves the sign-in off."
  type        = string
  nullable    = false

  validation {
    condition     = var.api_public_url == "" || can(regex("^https://[a-z0-9.-]+$", var.api_public_url))
    error_message = "The variable `api_public_url` must be empty or an `https` URL without a path or a trailing slash. Got '${var.api_public_url}'."
  }

  # `/mcp` does not check for which server a client got its token. ADR 0208, Decision 5,
  # accepts this in `development` only. STA-1172 holds the question for `production`.
  validation {
    condition     = var.environment == "development" || var.api_public_url == ""
    error_message = "The variable `api_public_url` must be empty outside `development`. Got '${var.api_public_url}'."
  }
}

variable "api_max_instances" {
  description = "The most instances of the service `api`, over all its revisions."
  type        = number
  nullable    = false

  # One instance holds at most 10 connections, and the pooler of a `nano` project takes 200 clients.
  validation {
    condition     = var.api_max_instances >= 1 && var.api_max_instances <= 20 && floor(var.api_max_instances) == var.api_max_instances
    error_message = "The variable `api_max_instances` must be a whole number from 1 to 20. Got '${var.api_max_instances}'."
  }
}
