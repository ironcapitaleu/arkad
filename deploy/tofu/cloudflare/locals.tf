locals {
  # The zone of a host is its last two labels. `variables.tf` accepts no host deeper than one
  # label below the apex, and no suffix of two labels such as `co.uk`.
  redirect_zones = { for host in var.redirect_hosts : host => regex("[^.]+\\.[^.]+$", host) }

  # Every zone that this configuration writes to, by name.
  zone_names = toset(concat([var.canonical_domain], values(local.redirect_zones)))

  # The redirect hosts of each zone, by zone name. One ruleset per zone holds their rule.
  redirect_hosts_by_zone = {
    for zone in distinct(values(local.redirect_zones)) :
    zone => sort([for host, host_zone in local.redirect_zones : host if host_zone == zone])
  }

  # The settings of every zone, by setting ID, as `ironcapitaleu/infra` sets them.
  zone_settings = {
    ssl              = "strict"
    always_use_https = "on"
  }

  # The domain that Resend sends from. A subdomain keeps its mail reputation apart from the apex.
  mail_domain = "mail.${var.canonical_domain}"

  # The return paths that Resend shows for a domain in its region `eu-west-1`, by label.
  mail_return_paths = {
    rsend = "rsend-euw1.forge.rmta.net"
    send  = "send.forge.rmta.net"
  }
}
