#!/usr/bin/env bash
# Runs `tofu` in a root configuration with the values of a GitHub environment, for an apply by hand.
#
# Usage: deploy/tofu/run.sh <root> <environment> <tofu arguments>
#
#   root         `gcp` for `deploy/tofu/`, or `supabase` for `deploy/tofu/supabase/`
#   environment  the GitHub environment that holds the values, such as `development`
#
# Example: deploy/tofu/run.sh supabase development plan -out=tfplan
#
# The script reads the variables of the GitHub environment with `gh`, exports each one that the
# root reads as `TF_VAR_<name>`, and connects the root to the state bucket of the environment. A
# token never comes from GitHub: the Supabase root reads `SUPABASE_ACCESS_TOKEN` from the shell.
set -euo pipefail

usage() {
  echo "Usage: deploy/tofu/run.sh <gcp|supabase> <environment> <tofu arguments>" >&2
  exit 2
}

[ "$#" -ge 3 ] || usage
readonly root="$1" environment="$2"
shift 2

# Each pair is `<variable of the root>:<variable of the GitHub environment>`. The pairs of `gcp`
# are the `TF_VAR_*` of the plan job in `.github/workflows/deploy-tofu.yml`, without the
# optional `api_public_url`.
case "${root}" in
  gcp)
    readonly directory=deploy/tofu
    readonly pairs=(
      environment:ENVIRONMENT
      project_id:PROJECT_ID
      region:REGION
      github_repository:REPOSITORY_NAME
      github_repository_id:REPOSITORY_ID
      planner_principal_set:PLANNER_PRINCIPAL_SET
      deployer_principal_set:DEPLOYER_PRINCIPAL_SET
      agent_members:AGENT_MEMBERS
      sec_user_agent:SEC_USER_AGENT
      supabase_project_ref:SUPABASE_PROJECT_REF
      plan_limits:PLAN_LIMITS
      api_key_environment:API_KEY_ENVIRONMENT
      api_internal_docs_enabled:API_INTERNAL_DOCS_ENABLED
      site_url:SUPABASE_AUTH_SITE_URL
      api_max_instances:API_MAX_INSTANCES
    )
    ;;
  supabase)
    readonly directory=deploy/tofu/supabase
    readonly pairs=(
      environment:ENVIRONMENT
      project_id:PROJECT_ID
      organization_id:SUPABASE_ORGANIZATION_ID
      supabase_region:SUPABASE_REGION
      instance_size:SUPABASE_INSTANCE_SIZE
      database_password_version:SUPABASE_DATABASE_PASSWORD_VERSION
    )
    if [ -z "${SUPABASE_ACCESS_TOKEN:-}" ]; then
      echo "Set SUPABASE_ACCESS_TOKEN to a personal access token of Supabase" >&2
      exit 1
    fi
    ;;
  *)
    usage
    ;;
esac

# Run from the root of the repository, so the paths above hold wherever the script starts.
cd "$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"

# `gh` picks the repository from the git remotes unless `--repo` names it, and a fork has none of
# these variables.
variables="$(gh variable list --repo ironcapitaleu/arkad --env "${environment}" --json name,value)"

# Prints the value of the GitHub variable `$1`, or nothing if the environment has none.
optional_github_variable() {
  jq --raw-output --arg name "$1" '.[] | select(.name == $name) | .value' <<< "${variables}"
}

# Prints the value of the GitHub variable `$1`, or fails with its name. A caller assigns the output
# before it uses it, because `set -e` ignores a failed substitution inside `export` or an argument.
github_variable() {
  local value
  value="$(optional_github_variable "$1")"
  if [ -z "${value}" ]; then
    echo "The GitHub environment '${environment}' has no variable $1" >&2
    exit 1
  fi
  printf '%s' "${value}"
}

for pair in "${pairs[@]}"; do
  value="$(github_variable "${pair#*:}")"
  export "TF_VAR_${pair%%:*}=${value}"
done

# The root takes an empty `api_public_url`, so the GitHub variable can be missing.
if [ "${root}" = gcp ]; then
  TF_VAR_api_public_url="$(optional_github_variable API_PUBLIC_URL)"
  export TF_VAR_api_public_url
fi

state_bucket="$(github_variable STATE_BUCKET)"
tofu -chdir="${directory}" init -input=false -reconfigure -backend-config="bucket=${state_bucket}" > /dev/null

# `images` is the output of the build, not a setting, so no GitHub variable holds it. An apply by
# hand keeps the images of the last apply.
if [ "${root}" = gcp ] && [ -z "${TF_VAR_images:-}" ]; then
  if ! TF_VAR_images="$(tofu -chdir="${directory}" output -json images)"; then
    echo "If the state of '${environment}' has no output images, export TF_VAR_images (see deploy/tofu/README.md, \"Apply by Hand\")" >&2
    exit 1
  fi
  export TF_VAR_images
fi

exec tofu -chdir="${directory}" "$@"
