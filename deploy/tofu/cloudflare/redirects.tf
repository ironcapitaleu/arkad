# A redirect host needs a proxied record, so that its requests reach the redirect rule. `100::` is
# the discard prefix of RFC 6666: no request reaches it.
resource "cloudflare_dns_record" "redirect" {
  for_each = local.redirect_zones

  zone_id = data.cloudflare_zone.zones[each.value].id
  name    = each.key
  type    = "AAAA"
  content = "100::"
  proxied = true
  ttl     = 1
  comment = "Redirects to ${var.canonical_domain} with a 301"
}

# One ruleset per zone, because a zone has one entrypoint ruleset per phase. The rule keeps the
# path and the query string.
resource "cloudflare_ruleset" "redirect" {
  for_each = local.redirect_hosts_by_zone

  zone_id     = data.cloudflare_zone.zones[each.key].id
  name        = "redirect-to-canonical-${var.environment}"
  description = "Redirects ${join(", ", each.value)} to ${var.canonical_domain}"
  kind        = "zone"
  phase       = "http_request_dynamic_redirect"

  rules = [{
    ref         = "redirect_to_canonical"
    description = "301 to https://${var.canonical_domain}"
    expression  = "http.host in {${join(" ", [for host in each.value : "\"${host}\""])}}"
    action      = "redirect"
    action_parameters = {
      from_value = {
        status_code           = 301
        preserve_query_string = true
        target_url = {
          expression = "concat(\"https://${var.canonical_domain}\", http.request.uri.path)"
        }
      }
    }
  }]
}
