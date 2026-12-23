variable "environment" {
  description = "The name of the environment, such as `development`. Only resource names read it."
  type        = string

  validation {
    condition     = can(regex("^[a-z][a-z0-9-]*$", var.environment))
    error_message = "The variable `environment` must be lowercase letters, digits, and hyphens, and start with a letter. Got '${var.environment}'."
  }
}

variable "account_id" {
  description = "The ID of the Cloudflare account that holds the zones, the Pages project, and the Turnstile widget."
  type        = string

  validation {
    condition     = can(regex("^[0-9a-f]{32}$", var.account_id))
    error_message = "The variable `account_id` must be 32 lowercase hex digits. Got '${var.account_id}'."
  }
}

variable "pages_project" {
  description = "The name of the Cloudflare Pages project of the frontend, such as `arkad-frontend`. Both environments share it."
  type        = string

  validation {
    condition     = can(regex("^[a-z0-9][a-z0-9-]*$", var.pages_project))
    error_message = "The variable `pages_project` must be the name of a Pages project. Got '${var.pages_project}'."
  }
}

variable "pages_target" {
  description = "The `pages.dev` host that serves the frontend of the environment: the project host for the production branch, such as `frontend-3l9.pages.dev`, or a branch alias, such as `dev.frontend-3l9.pages.dev`."
  type        = string

  validation {
    condition     = can(regex("^([a-z0-9-]+\\.)+pages\\.dev$", var.pages_target))
    error_message = "The variable `pages_target` must be a host under `pages.dev`. Got '${var.pages_target}'."
  }
}

variable "canonical_domain" {
  description = "The apex domain that serves the frontend, such as `arkadic.com`. Its zone must exist in the account."
  type        = string

  validation {
    condition     = can(regex("^[a-z0-9-]+\\.[a-z]+$", var.canonical_domain))
    error_message = "The variable `canonical_domain` must be an apex domain, such as `arkadic.com`. Got '${var.canonical_domain}'."
  }
}

variable "redirect_hosts" {
  description = "The hosts that redirect to `canonical_domain` with a 301, such as `[\"www.arkadic.com\", \"arkadic.eu\"]`, or `[]`. The zone of each host must exist in the account."
  type        = list(string)

  validation {
    condition     = alltrue([for host in var.redirect_hosts : can(regex("^([a-z0-9-]+\\.)?[a-z0-9-]+\\.[a-z]+$", host))])
    error_message = "Each entry of `redirect_hosts` must be an apex domain or one label below it, such as `www.arkadic.com`."
  }

  validation {
    condition     = length(distinct(var.redirect_hosts)) == length(var.redirect_hosts)
    error_message = "The variable `redirect_hosts` must not hold a host twice."
  }

  validation {
    condition     = !contains(var.redirect_hosts, var.canonical_domain)
    error_message = "The variable `redirect_hosts` must not hold `canonical_domain`, or the domain redirects to itself."
  }
}

variable "redirect_list_id" {
  description = "The ID of the Bulk Redirect list of the account, such as the list `arkad_frontend`. An account rule redirects each request whose URL matches an item of the list."
  type        = string

  validation {
    condition     = can(regex("^[0-9a-f]{32}$", var.redirect_list_id))
    error_message = "The variable `redirect_list_id` must be 32 lowercase hex digits. Got '${var.redirect_list_id}'."
  }
}

variable "mail_dkim_key" {
  description = "The content of the DKIM record that Resend shows for `mail.<canonical_domain>`, such as `p=MIGf…`. The key is public."
  type        = string

  validation {
    # One string of a TXT record holds at most 255 characters.
    condition     = can(regex("^p=[A-Za-z0-9+/]+=*$", var.mail_dkim_key)) && length(var.mail_dkim_key) <= 255
    error_message = "The variable `mail_dkim_key` must be `p=` and a Base64 key, at most 255 characters. Got '${var.mail_dkim_key}'."
  }
}
