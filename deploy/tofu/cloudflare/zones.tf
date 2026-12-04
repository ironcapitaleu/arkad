# The zones exist in the account. This configuration reads them and does not manage them.
data "cloudflare_zone" "zones" {
  for_each = local.zone_names

  filter = {
    name    = each.key
    account = { id = var.account_id }
  }
}

resource "cloudflare_zone_setting" "settings" {
  for_each = {
    for pair in setproduct(local.zone_names, keys(local.zone_settings)) :
    "${pair[0]} ${pair[1]}" => { zone = pair[0], setting_id = pair[1] }
  }

  zone_id    = data.cloudflare_zone.zones[each.value.zone].id
  setting_id = each.value.setting_id
  value      = local.zone_settings[each.value.setting_id]
}
