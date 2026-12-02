#!/usr/bin/env bash
# Prepares a GCP project for OpenTofu: enables the APIs and creates the state bucket.
#
# Usage: deploy/tofu/bootstrap.sh <project_id> <region>
#
# The project must exist. The script never creates a project (ADR 0088). It changes nothing that
# exists: an enabled API stays as it is, and an existing state bucket is checked, not changed.
set -euo pipefail

readonly APIS=(
  artifactregistry.googleapis.com
  cloudresourcemanager.googleapis.com
  cloudscheduler.googleapis.com
  iam.googleapis.com
  iamcredentials.googleapis.com
  logging.googleapis.com
  run.googleapis.com
  serviceusage.googleapis.com
  storage.googleapis.com
  sts.googleapis.com
  workflows.googleapis.com
)

# A lifecycle rule that deletes every version under `plans/` 7 days after it is created.
readonly LIFECYCLE='{"rule": [{"action": {"type": "Delete"}, "condition": {"age": 7, "matchesPrefix": ["plans/"]}}]}'

main() {
  if [[ $# -ne 2 ]]; then
    echo "Usage: $0 <project_id> <region>" >&2
    exit 2
  fi
  local project_id="$1"
  local region="$2"
  local bucket="gs://${project_id}-tofu-state"

  echo "Checking that project ${project_id} exists"
  gcloud projects describe "${project_id}" --format='value(projectId)' >/dev/null

  echo "Enabling the APIs"
  gcloud services enable "${APIS[@]}" --project="${project_id}"

  if gcloud storage buckets describe "${bucket}" --format='value(name)' >/dev/null 2>&1; then
    echo "The bucket ${bucket} exists. Checking it, the script changes nothing"
    check_bucket "${bucket}"
  else
    create_bucket "${project_id}" "${region}" "${bucket}"
  fi

  echo "Done. Run: tofu init -backend-config=bucket=${project_id}-tofu-state"
}

create_bucket() {
  local project_id="$1"
  local region="$2"
  local bucket="$3"
  local lifecycle_file
  lifecycle_file="$(mktemp)"
  printf '%s\n' "${LIFECYCLE}" >"${lifecycle_file}"

  echo "Creating the bucket ${bucket} in ${region}"
  gcloud storage buckets create "${bucket}" \
    --project="${project_id}" \
    --location="${region}" \
    --uniform-bucket-level-access \
    --public-access-prevention \
    --lifecycle-file="${lifecycle_file}"
  rm -f "${lifecycle_file}"

  echo "Turning on object versioning"
  gcloud storage buckets update "${bucket}" --versioning
}

# Fails if the bucket lacks a setting that create_bucket sets. It prints the command that adds it.
check_bucket() {
  local bucket="$1"
  local settings
  settings="$(gcloud storage buckets describe "${bucket}" \
    --format='csv[no-heading](versioning_enabled,uniform_bucket_level_access,public_access_prevention)')"
  echo "Versioning, uniform access, public access prevention: ${settings}"
  case "${settings}" in
    [Tt]rue,[Tt]rue,enforced) ;;
    *)
      echo "The bucket ${bucket} lacks a setting. Add it by hand:" >&2
      echo "gcloud storage buckets update ${bucket} --versioning --uniform-bucket-level-access --public-access-prevention" >&2
      exit 1
      ;;
  esac
}

main "$@"
