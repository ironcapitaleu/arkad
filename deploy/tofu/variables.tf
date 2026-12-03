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
