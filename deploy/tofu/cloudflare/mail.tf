# The records that let Resend send the mails of Supabase Auth from `mail.<canonical_domain>`. A
# receiving server reads them, so Cloudflare must not proxy them.

# The public key that checks the DKIM signature of each mail.
resource "cloudflare_dns_record" "mail_dkim" {
  zone_id = data.cloudflare_zone.zones[var.canonical_domain].id
  name    = "resend._domainkey.${local.mail_domain}"
  type    = "TXT"
  content = "\"${var.mail_dkim_key}\""
  proxied = false
  ttl     = 1
  comment = "DKIM of Resend (${var.environment})"
}

# The return paths of Resend. Each target holds the SPF record and the MX record for bounces.
resource "cloudflare_dns_record" "mail_return_path" {
  for_each = local.mail_return_paths

  zone_id = data.cloudflare_zone.zones[var.canonical_domain].id
  name    = "${each.key}.${local.mail_domain}"
  type    = "CNAME"
  content = each.value
  proxied = false
  ttl     = 1
  comment = "SPF and bounces of Resend (${var.environment})"
}

# The policy covers the domain and each subdomain. `p=none` requests no action for a mail that fails
# the check, so the receiving server decides.
resource "cloudflare_dns_record" "dmarc" {
  zone_id = data.cloudflare_zone.zones[var.canonical_domain].id
  name    = "_dmarc.${var.canonical_domain}"
  type    = "TXT"
  content = "\"v=DMARC1; p=none;\""
  proxied = false
  ttl     = 1
  comment = "DMARC of ${var.canonical_domain}"
}
