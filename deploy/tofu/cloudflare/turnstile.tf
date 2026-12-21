# The widget of the contact page and the feedback panel. Only the canonical domain serves the
# frontend, because every other host redirects to it.
resource "cloudflare_turnstile_widget" "contact" {
  account_id = var.account_id
  name       = "arkadic-frontend-${var.environment}"
  domains    = [var.canonical_domain]
  mode       = "managed"
}
