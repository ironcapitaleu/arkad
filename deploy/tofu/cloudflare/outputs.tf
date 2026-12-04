output "canonical_url" {
  description = "The URL of the frontend of the environment."
  value       = "https://${var.canonical_domain}"
}

output "turnstile_sitekey" {
  description = "The site key of the Turnstile widget, the value of `VITE_TURNSTILE_SITE_KEY` in the Pages project. A site key is public."
  value       = cloudflare_turnstile_widget.contact.sitekey
}
