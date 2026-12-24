variable "environment" {
  description = "The name of the environment, such as `development`. Only resource names read it."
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
  description = "The members that get `roles/storage.objectAdmin` on the data buckets, the roles to run and read the jobs and the workflows, the role to read the metrics, and the roles to query the BigQuery datasets `silver` and `gold`, such as the agent account of development, or `[]`."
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
