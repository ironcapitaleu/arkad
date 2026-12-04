# The Pages project stays outside this configuration, because both environments share it. Each
# environment adds its own custom domain to it.
resource "cloudflare_pages_domain" "canonical" {
  account_id   = var.account_id
  project_name = var.pages_project
  name         = var.canonical_domain
}

# The CNAME picks the deployment that the domain serves: the production branch or a branch alias.
resource "cloudflare_dns_record" "canonical" {
  zone_id = data.cloudflare_zone.zones[var.canonical_domain].id
  name    = var.canonical_domain
  type    = "CNAME"
  content = var.pages_target
  proxied = true
  ttl     = 1
  comment = "The frontend of ${var.environment}, from Pages project ${var.pages_project}"
}
