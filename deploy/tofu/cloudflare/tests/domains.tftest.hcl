# Checks the records, the mail records, the custom domain, the redirect rules, the Turnstile
# widget, and the KV namespace of the feedback reports. The mock provider needs no credentials: run
# `tofu init -backend=false` and `tofu test` in `deploy/tofu/cloudflare/`.

mock_provider "cloudflare" {
  mock_data "cloudflare_zone" {
    defaults = {
      id = "0123456789abcdef0123456789abcdef"
    }
  }
}

variables {
  environment      = "production"
  account_id       = "60b160cbacedf684282d13e2cea55832"
  pages_project    = "arkad-frontend"
  pages_target     = "frontend-3l9.pages.dev"
  canonical_domain = "arkadic.com"
  redirect_hosts   = ["www.arkadic.com", "arkadic.eu", "www.arkadic.eu"]
  redirect_list_id = "280c268509894003ad758769066eaeb4"
  mail_dkim_key    = "p=MIGfMA0GCSqGSIb3DQEBAQUAA4GNADCB"
}

run "should_point_the_canonical_domain_to_the_pages_target" {
  command = plan

  assert {
    condition     = cloudflare_dns_record.canonical.content == "frontend-3l9.pages.dev"
    error_message = "The canonical record must point to `pages_target`."
  }
}

run "should_add_the_canonical_domain_to_the_pages_project" {
  command = plan

  assert {
    condition     = cloudflare_pages_domain.canonical.name == "arkadic.com"
    error_message = "The custom domain of the Pages project must be `canonical_domain`."
  }
}

run "should_group_the_redirect_hosts_by_zone" {
  command = plan

  assert {
    # `jsonencode` compares the values, not their types: a list and a tuple of the same strings.
    condition = jsonencode(local.redirect_hosts_by_zone) == jsonencode({
      "arkadic.com" = ["www.arkadic.com"]
      "arkadic.eu"  = ["arkadic.eu", "www.arkadic.eu"]
    })
    error_message = "Each zone must hold the rule of its own redirect hosts."
  }
}

run "should_match_every_redirect_host_of_a_zone_in_one_rule" {
  command = plan

  assert {
    condition     = cloudflare_ruleset.redirect["arkadic.eu"].rules[0].expression == "http.host in {\"arkadic.eu\" \"www.arkadic.eu\"}"
    error_message = "The rule of a zone must match each of its redirect hosts."
  }
}

run "should_redirect_with_a_301_to_the_path_on_the_canonical_domain" {
  command = plan

  assert {
    condition = jsonencode(cloudflare_ruleset.redirect["arkadic.com"].rules[0].action_parameters.from_value) == jsonencode({
      status_code           = 301
      preserve_query_string = true
      target_url = {
        expression = "concat(\"https://arkadic.com\", http.request.uri.path)"
        value      = null
      }
    })
    error_message = "The rule must redirect with a 301 to the same path on `canonical_domain`."
  }
}

run "should_give_each_redirect_host_a_proxied_record" {
  command = plan

  assert {
    condition     = toset([for host, record in cloudflare_dns_record.redirect : host if record.proxied]) == toset(["www.arkadic.com", "arkadic.eu", "www.arkadic.eu"])
    error_message = "Each redirect host must have a proxied record, so its requests reach the rule."
  }
}

run "should_redirect_the_pages_target_to_the_canonical_domain" {
  command = plan

  assert {
    condition = jsonencode(cloudflare_list_item.pages_target.redirect) == jsonencode({
      include_subdomains    = false
      preserve_path_suffix  = true
      preserve_query_string = true
      source_url            = "frontend-3l9.pages.dev/"
      status_code           = 301
      subpath_matching      = true
      target_url            = "https://arkadic.com"
    })
    error_message = "The list item must send `pages_target` and its paths, but not its subdomains, to `canonical_domain` with a 301."
  }
}

run "should_reject_a_redirect_host_given_twice" {
  command = plan

  variables {
    redirect_hosts = ["arkadic.eu", "arkadic.eu"]
  }

  expect_failures = [var.redirect_hosts]
}

run "should_set_the_zone_settings_on_every_zone" {
  command = plan

  assert {
    condition = toset(keys(cloudflare_zone_setting.settings)) == toset([
      "arkadic.com always_use_https",
      "arkadic.com ssl",
      "arkadic.eu always_use_https",
      "arkadic.eu ssl",
    ])
    error_message = "Each zone must get each setting of `zone_settings`."
  }
}

run "should_allow_only_the_canonical_domain_in_the_turnstile_widget" {
  command = plan

  assert {
    condition     = cloudflare_turnstile_widget.contact.domains == tolist(["arkadic.com"])
    error_message = "The widget must allow `canonical_domain` only."
  }
}

run "should_create_no_ruleset_when_no_host_redirects" {
  command = plan

  variables {
    environment      = "development"
    pages_target     = "dev.frontend-3l9.pages.dev"
    canonical_domain = "arkadic.dev"
    redirect_hosts   = []
  }

  assert {
    condition     = length(cloudflare_ruleset.redirect) == 0
    error_message = "No ruleset must exist when `redirect_hosts` is empty."
  }
}

run "should_reject_a_redirect_host_equal_to_the_canonical_domain" {
  command = plan

  variables {
    redirect_hosts = ["arkadic.com"]
  }

  expect_failures = [var.redirect_hosts]
}

run "should_reject_a_redirect_list_id_that_is_not_hex" {
  command = plan

  variables {
    redirect_list_id = "arkad_frontend"
  }

  expect_failures = [var.redirect_list_id]
}

run "should_reject_an_empty_canonical_domain" {
  command = plan

  variables {
    canonical_domain = ""
  }

  expect_failures = [var.canonical_domain]
}

run "should_name_the_feedback_namespace_after_the_environment" {
  command = plan

  assert {
    condition     = cloudflare_workers_kv_namespace.feedback_limits.title == "arkadic-frontend-feedback-limits-production"
    error_message = "The feedback namespace must carry the name of the environment."
  }
}

run "should_publish_the_dkim_key_under_the_mail_domain" {
  command = plan

  assert {
    condition = jsonencode([cloudflare_dns_record.mail_dkim.name, cloudflare_dns_record.mail_dkim.content]) == jsonencode([
      "resend._domainkey.mail.arkadic.com",
      "\"p=MIGfMA0GCSqGSIb3DQEBAQUAA4GNADCB\"",
    ])
    error_message = "The DKIM record must hold `mail_dkim_key` in quotes, under the mail domain."
  }
}

run "should_point_each_return_path_to_resend" {
  command = plan

  assert {
    condition = jsonencode({ for record in cloudflare_dns_record.mail_return_path : record.name => record.content }) == jsonencode({
      "rsend.mail.arkadic.com" = "rsend-euw1.forge.rmta.net"
      "send.mail.arkadic.com"  = "send.forge.rmta.net"
    })
    error_message = "Each return path under the mail domain must point to its host of Resend."
  }
}

run "should_proxy_no_mail_record" {
  command = plan

  assert {
    condition = !anytrue([
      for record in concat(
        [cloudflare_dns_record.mail_dkim, cloudflare_dns_record.dmarc],
        values(cloudflare_dns_record.mail_return_path),
      ) : record.proxied
    ])
    error_message = "A receiving server must read each mail record, so none can be proxied."
  }
}

run "should_publish_the_dmarc_policy_on_the_canonical_domain" {
  command = plan

  assert {
    condition = jsonencode([cloudflare_dns_record.dmarc.name, cloudflare_dns_record.dmarc.content]) == jsonencode([
      "_dmarc.arkadic.com",
      "\"v=DMARC1; p=none;\"",
    ])
    error_message = "The DMARC record must cover `canonical_domain`."
  }
}

run "should_reject_an_empty_dkim_key" {
  command = plan

  variables {
    mail_dkim_key = ""
  }

  expect_failures = [var.mail_dkim_key]
}

run "should_reject_a_dkim_key_over_255_characters" {
  command = plan

  variables {
    # `p=` and 254 characters: one more than the limit. OpenTofu 1.10 calls no function here.
    mail_dkim_key = "p=AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA"
  }

  expect_failures = [var.mail_dkim_key]
}
