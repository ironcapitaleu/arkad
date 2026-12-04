# The widget of the contact page. Only the canonical domain serves the page, because every other
# host redirects to it.
resource "cloudflare_turnstile_widget" "contact" {
  account_id = var.account_id
  name       = "arkad-frontend-${var.environment}"
  domains    = [var.canonical_domain]
  mode       = "managed"
}
