output "canonical_url" {
  description = "The URL of the frontend of the environment."
  value       = "https://${var.canonical_domain}"
}

output "turnstile_sitekey" {
  description = "The site key of the Turnstile widget, the value of `VITE_TURNSTILE_SITE_KEY` in the Pages project. A site key is public."
  value       = cloudflare_turnstile_widget.contact.sitekey
}

output "turnstile_secret" {
  description = "The secret of the Turnstile widget, the value of the secret `TURNSTILE_SECRET_KEY` in the Pages project. The feedback function verifies a token with it."
  value       = cloudflare_turnstile_widget.contact.secret
  sensitive   = true
}

output "feedback_limits_namespace_id" {
  description = "The ID of the KV namespace that the Pages project binds as `FEEDBACK_LIMITS`."
  value       = cloudflare_workers_kv_namespace.feedback_limits.id
}
