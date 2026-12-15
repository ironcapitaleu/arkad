variable "environment" {
  description = "The name of the environment, such as `development`. Only resource names read it."
  type        = string

  validation {
    condition     = can(regex("^[a-z][a-z0-9-]*$", var.environment))
    error_message = "The variable `environment` must be lowercase letters, digits, and hyphens, and start with a letter. Got '${var.environment}'."
  }
}

variable "project_id" {
  description = "The ID of the GCP project of the environment, whose secret `api-database-url` takes the connection string."
  type        = string

  validation {
    condition     = can(regex("^[a-z][a-z0-9-]{4,28}[a-z0-9]$", var.project_id))
    error_message = "The variable `project_id` must be a GCP project ID. Got '${var.project_id}'."
  }
}

variable "organization_id" {
  description = "The ID of the Supabase organization that holds the project, the part after `/org/` in the URL of the dashboard."
  type        = string

  validation {
    condition     = can(regex("^[a-z0-9-]+$", var.organization_id))
    error_message = "The variable `organization_id` must be the ID of a Supabase organization. Got '${var.organization_id}'."
  }
}

variable "supabase_region" {
  description = "The Supabase region of the project, such as `eu-central-2` for Zürich."
  type        = string

  validation {
    condition     = can(regex("^[a-z]+-[a-z]+-[0-9]+$", var.supabase_region))
    error_message = "The variable `supabase_region` must be a Supabase region, such as `eu-central-2`. Got '${var.supabase_region}'."
  }
}

variable "instance_size" {
  description = "The compute size of the project, such as `micro` or `small`."
  type        = string

  # `nano` is the size of the Free plan, which a paid organization cannot create.
  validation {
    condition     = contains(["micro", "small", "medium", "large", "xlarge", "2xlarge", "4xlarge", "8xlarge", "12xlarge", "16xlarge"], var.instance_size)
    error_message = "The variable `instance_size` must be a paid compute size, such as `micro` or `small`. Got '${var.instance_size}'."
  }
}

variable "database_password_version" {
  description = "The version of the database password, from 1. Raise it to set a new password on the project and in the secret of this environment."
  type        = number

  validation {
    condition     = var.database_password_version >= 1 && floor(var.database_password_version) == var.database_password_version
    error_message = "The variable `database_password_version` must be a whole number from 1. Got '${var.database_password_version}'."
  }
}
