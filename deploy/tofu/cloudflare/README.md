# OpenTofu for Cloudflare

This folder holds the root configuration of OpenTofu for the Cloudflare side of the frontend in
every environment. It follows the rules of the root configuration in [`../`](../README.md): no
file holds a value of one environment, and each value comes from a variable
([ADR 0090](../../../docs/adr/0090-one-opentofu-root-for-every-environment.md), Amendment 2).
[`../../design/environments.md`](../../design/environments.md), "Domains of the Frontend",
describes the domains.

| File | Holds |
| ---- | ----- |
| `versions.tf` | The OpenTofu version and the version of the `cloudflare` provider |
| `.terraform.lock.hcl` | The checksums of the provider from the OpenTofu registry |
| `providers.tf` | The `gcs` backend, under the prefix `cloudflare`, and the `cloudflare` provider |
| `variables.tf` | The inputs, with their validations |
| `locals.tf` | The zone of each redirect host, the settings of every zone, and the mail domain with its return paths |
| `zones.tf` | The zones, read by name, and their settings: SSL `strict`, and HTTPS always on |
| `pages.tf` | The custom domain of the environment on the Pages project, and its CNAME record |
| `redirects.tf` | A proxied record for each redirect host, one redirect ruleset per zone, and the item of the Bulk Redirect list that sends `pages_target` to the canonical domain |
| `mail.tf` | The DKIM record and the return paths with SPF of `mail.<canonical_domain>`, from which Resend sends the mails of Supabase Auth, and the DMARC record of `canonical_domain`, which covers every subdomain |
| `turnstile.tf` | The Turnstile widget of the contact page and the feedback panel |
| `feedback.tf` | The KV namespace that counts the feedback reports of each visitor |
| `outputs.tf` | The URL of the frontend, the site key and the secret of the Turnstile widget, and the ID of the KV namespace |
| `tests/` | The `tofu test` files, with a mock provider. Run `tofu init -backend=false` and `tofu test`. The job `tofu` of [`ci.yaml`](../../../.github/workflows/ci.yaml) runs them |

The configuration manages none of the zones, not the Pages project or its bindings and variables, and not the Bulk Redirect list
`arkad_frontend` or its account rule. The zones exist in the
account, and both environments share the Pages project
([ADR 0107](../../../docs/adr/0107-shared-pages-project-with-a-domain-per-environment.md)).

## Variables

| Variable | Development | Production | Meaning |
| -------- | ----------- | ---------- | ------- |
| `environment` | `development` | `production` | The name of the environment. Only resource names read it |
| `account_id` | `60b160cbacedf684282d13e2cea55832` | The same | The Cloudflare account of the zones, the Pages project, and the widget |
| `pages_project` | `arkad-frontend` | The same | The Pages project of the frontend |
| `pages_target` | `dev.frontend-3l9.pages.dev` | `frontend-3l9.pages.dev` | The `pages.dev` host that the canonical domain points to: the alias of the branch `dev`, or the project host, which serves `main` |
| `canonical_domain` | `arkadic.dev` | `arkadic.com` | The domain that serves the frontend |
| `redirect_list_id` | `280c268509894003ad758769066eaeb4` | The same | The Bulk Redirect list `arkad_frontend`, to which each environment adds the item of its `pages_target` |
| `redirect_hosts` | `["www.arkadic.dev"]` | `["www.arkadic.com", "arkadic.eu", "www.arkadic.eu"]` | The hosts that redirect to `canonical_domain` with a 301, keeping the path and the query string |
| `mail_dkim_key` | `gh variable get MAIL_DKIM_KEY --env development` | The key of `mail.arkadic.com` in Resend | The content of the DKIM record that Resend shows for `mail.<canonical_domain>`. The key is public |

No variable has a default. An empty string fails the plan with the name of the variable.
`redirect_hosts` can be `[]`. A host
of `redirect_hosts` is an apex domain or one label below it, and its zone is its last two labels.

## Token

The provider reads an API token of the account from `CLOUDFLARE_API_TOKEN`. The token needs these
permissions:

| Scope | Permission |
| ----- | ---------- |
| Account | Cloudflare Pages: Edit |
| Account | Turnstile: Edit |
| Account | Workers KV Storage: Edit |
| Account | Account Filter Lists: Edit |
| Zone | Zone: Read |
| Zone | Zone Settings: Edit |
| Zone | DNS: Edit |
| Zone | Single Redirect: Edit |

Limit the token to the account and the zones of the environment.

## CD

On each push to `main`, `.github/workflows/deploy-cloudflare.yml` plans and applies this
configuration in `development`, next to the deploy of `deploy/tofu/`. It reads these values of the
GitHub environment:

| Name | Kind | Value |
| ---- | ---- | ----- |
| `CLOUDFLARE_API_TOKEN` | Secret | The token of "Token" |
| `CLOUDFLARE_ACCOUNT_ID` | Variable | `account_id` of "Variables" |
| `PAGES_PROJECT` | Variable | `pages_project` |
| `PAGES_TARGET` | Variable | `pages_target` |
| `CANONICAL_DOMAIN` | Variable | `canonical_domain` |
| `REDIRECT_HOSTS` | Variable | `redirect_hosts`, as a JSON list |
| `REDIRECT_LIST_ID` | Variable | `redirect_list_id` |
| `MAIL_DKIM_KEY` | Variable | `mail_dkim_key` |

It also reads `ENVIRONMENT`, `STATE_BUCKET`, `WORKLOAD_IDENTITY_PROVIDER`, and `DEPLOYER_EMAIL`,
which [`../README.md`](../README.md) sets. Without `CLOUDFLARE_API_TOKEN`, the job stops with a
warning. A plan that deletes or replaces a resource fails the job, and the owner applies it by
hand, as "Apply" says. After CD creates the widget or the namespace, the owner runs step 5 and
step 6 of "Apply". The summary of the apply job lists the outputs that are not sensitive, which
steps 5 and 6 read. Only `turnstile_secret` needs the login of "Apply". If no one has applied development by hand, run step 3 of "Apply" before you
set the token.

## Apply

The owner applies by hand in production. In development, the owner runs step 3 before the first
CD run, and applies by hand a plan that deletes or replaces a resource. Use the login of `gcloud` that
"First Apply" of [`../README.md`](../README.md) uses. Run the commands in `deploy/tofu/cloudflare/`.

1. Connect the configuration to the state bucket of the project of the environment. The state
   sits under the prefix `cloudflare`, next to the state of `deploy/tofu/`:

   ```bash
   tofu init -reconfigure -backend-config=bucket=<project_id>-tofu-state
   ```

2. If `mail.<canonical_domain>` does not exist in Resend, add it there in the region `eu-west-1`.
   The content of its DKIM record is `mail_dkim_key`. Then export the token and the values of
   "Variables":

   ```bash
   export CLOUDFLARE_API_TOKEN=<token>
   ```

   ```bash
   export TF_VAR_environment=<environment> TF_VAR_account_id=<account_id> TF_VAR_pages_project=<pages_project> TF_VAR_pages_target=<pages_target>
   ```

   ```bash
   export TF_VAR_canonical_domain=<canonical_domain> TF_VAR_redirect_hosts='<redirect_hosts>' TF_VAR_redirect_list_id=<redirect_list_id>
   ```

   ```bash
   export TF_VAR_mail_dkim_key='<mail_dkim_key>'
   ```

3. Before the first apply in development, delete the item `dev.frontend-3l9.pages.dev/` of the
   list `arkad_frontend` in the dashboard. It sends the alias to `dev.ironcapital.app`, and the
   item of this configuration has the same source. The other three items of the list, read on
   2026-12-04, have the sources `www.ironcapital.eu/`, `www.ironcapital.app/`, and
   `www.iron-capital.eu/`, so none collides with the item of production.

4. Write the plan, read it, and apply it:

   ```bash
   tofu plan -out=tfplan
   ```

   ```bash
   tofu apply tfplan
   ```

   After the first apply with the mail records, verify the domain in Resend. Resend sends no mail
   from it before that.

5. Read the site key of the widget from the summary of the apply job, or with the command below,
   and set it as `VITE_TURNSTILE_SITE_KEY` in the Pages project:
   for development under "Preview", for production under "Production". Then redeploy the branch.

   ```bash
   tofu output turnstile_sitekey
   ```

6. Set the values of the feedback function in the Pages project, under the same section as the
   site key. Then redeploy the branch.
   - Bind the KV namespace as `FEEDBACK_LIMITS`. Read its ID from the summary of the apply job,
     or with:

     ```bash
     tofu output feedback_limits_namespace_id
     ```

   - Set the secret `TURNSTILE_SECRET_KEY`. The output is sensitive, so pipe it to the clipboard
     rather than the terminal. On Linux, use `xclip -selection clipboard` in place of `pbcopy`:

     ```bash
     tofu output -raw turnstile_secret | pbcopy
     ```

   - Once per environment, set the secret `FEEDBACK_HASH_KEY`, the key of the HMAC that makes the visitor ID
     ([ADR 0139](../../../docs/adr/0139-feedback-limits-in-workers-kv.md)). A new key starts every
     count at zero:

     ```bash
     openssl rand -hex 32 | pbcopy
     ```

## Provider Upgrade

After you change the provider version in `versions.tf`, run this command in
`deploy/tofu/cloudflare/`, and commit `.terraform.lock.hcl`:

```bash
tofu providers lock -platform=darwin_arm64 -platform=linux_amd64
```
