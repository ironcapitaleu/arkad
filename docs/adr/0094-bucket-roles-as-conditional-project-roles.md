# ADR 0094: Bucket Roles as Conditional Project Roles

| Field | Value |
| ----- | ----- |
| Status | Accepted by the owner on 2026-12-03 ([STA-445 comment `4c300c3b`](https://linear.app/state-machine/issue/STA-445#comment-4c300c3b), accessed 2026-12-03). [Amendment 1](#amendment-1-a-public-bucket-gets-one-bucket-binding) accepted by the project lead on 2026-12-05 ([STA-708 comment `d1f0dc2f`](https://linear.app/state-machine/issue/STA-708#comment-d1f0dc2f), accessed 2026-12-05) |
| Date | 2026-12-03 |
| Deciders | The owner |
| Ticket | [STA-445](https://linear.app/state-machine/issue/STA-445) (accessed 2026-12-03) |

## Context

The OpenTofu root in `deploy/tofu/` grants storage roles that hold for one bucket only. The runtime
accounts `extract-runtime` and `transform-runtime` get roles on the raw store, the datasets, and the
control store. The members of `agent_members` get `roles/storage.objectAdmin` on the same three
buckets ([ADR 0089](0089-stored-key-for-agent-sessions-in-dev.md), Decision 3). Later work adds
more such roles, for example a role of the workflow account on the control store.

OpenTofu can grant such a role in two ways:

- **Bucket binding.** `google_storage_bucket_iam_member` adds the member to the IAM policy of the
  bucket.
- **Conditional project binding.** `google_project_iam_member` grants the role on the project, with
  an IAM condition on `resource.name` that names the bucket and its objects.

`planner` runs `tofu plan -lock=false` on a pull request with `roles/viewer` on the project. A plan
reads each managed resource. To read a bucket binding, the provider reads the IAM policy of the
bucket, which needs `storage.buckets.getIamPolicy`.

## Decision

1. **Each storage role that holds for one bucket is a project role with an IAM condition that
   names the bucket.** The condition is
   `resource.name == "projects/_/buckets/<bucket>" || resource.name.startsWith("projects/_/buckets/<bucket>/")`.
   `local.bucket_conditions` in `deploy/tofu/locals.tf` builds it for each bucket.
2. **No configuration uses a bucket binding.** A new role on a bucket follows point 1.

## Amendment 1: A Public Bucket Gets One Bucket Binding

| Field | Value |
| ----- | ----- |
| Status | Accepted by the project lead on 2026-12-05 ([STA-708 comment `d1f0dc2f`](https://linear.app/state-machine/issue/STA-708#comment-d1f0dc2f), accessed 2026-12-05) |
| Date | 2026-12-05 |
| Ticket | [STA-708](https://linear.app/state-machine/issue/STA-708) (accessed 2026-12-05) |

**Reason.** The bucket `<project_id>-gold-files` serves the gold files to the Pages build, so
`allUsers` reads it ([ADR 0109](0109-gold-files-fetched-by-the-pages-build.md)). A project role
cannot name `allUsers`, so Decision 1 cannot grant this read.

**Decision.**

1. **The public read of `<project_id>-gold-files` is a bucket binding.**
   `google_storage_bucket_iam_member` grants `roles/storage.objectViewer` to `allUsers` on that
   bucket. It is the one bucket binding of the configuration.
2. **`planner` reads the policy of that bucket with the custom role `bucketPolicyReader`.** The role
   holds `storage.buckets.getIamPolicy` only. It is a project role with the condition of point 1 of
   the Decision for that bucket. So `planner` reads the policy of no other bucket.
3. **Every other bucket role stays a conditional project role,** as Decision 1 and Decision 2 say.
   A new public bucket follows this amendment. A new role of a named member follows Decision 1.

**Consequences.**

- The IAM policy of the bucket of the gold files lists its public read. The IAM policy of the
  project lists every other role on it.
- `planner` holds one permission beyond `roles/viewer`, on one bucket. Option C named this cost for
  every bucket.
- An organization policy that enforces public access prevention, or that restricts members to a
  domain, makes the apply of the binding fail.

## Options Considered

Read on 2026-12-03 from the Cloud Storage and IAM reference pages (see "Sources").

| Option | `planner` with `roles/viewer` can plan it | Where the grant shows |
| ------ | ----------------------------------------- | --------------------- |
| **A (chosen): conditional project binding** | Yes. `roles/viewer` reads the IAM policy of the project | In the IAM policy of the project, with the condition |
| B: bucket binding | No. `roles/viewer` and the roles it gets on a bucket lack `storage.buckets.getIamPolicy` | In the IAM policy of the bucket |
| C: bucket binding, and a wider role for `planner` | Yes | In the IAM policy of the bucket |

- A keeps `planner` at `roles/viewer`, and the state bucket uses the same form.
- B fails the plan of every pull request.
- C gives the account that runs the code of a pull request a role beyond `roles/viewer`.

## Consequences

- One form for every bucket role, the state bucket included.
- A reader of the IAM policy of a bucket does not see these grants. The IAM policy of the project
  lists them, each with a condition title `<bucket key>-bucket-only`.
- A typo in a condition grants nothing. The `tofu test` files check each condition.
- Each new bucket role adds one conditional binding to the IAM policy of the project. Google
  advises at most 100 such bindings per policy. A policy holds at most 20 bindings of one role and
  one member with different conditions. Today the most for one role and member is 3, the
  `roles/storage.objectAdmin` of an agent account.

## Open Questions

- If one role and member need more than 20 buckets, or the project nears 100 conditional
  bindings, this decision reopens.

## Sources

- ([Cloud Storage IAM roles](https://cloud.google.com/storage/docs/access-control/iam-roles),
  accessed 2026-12-03): `roles/viewer` has `storage.buckets.list` and no
  `storage.buckets.getIamPolicy`. On a bucket with uniform bucket-level access, it gains
  `roles/storage.legacyBucketReader`, which reads bucket metadata "excluding allow policies".
- ([Resource attributes for IAM Conditions](https://cloud.google.com/iam/docs/conditions-resource-attributes),
  accessed 2026-12-03): the format `projects/_/buckets/<bucket>/objects/<object>` of
  `resource.name` for Cloud Storage.
- ([IAM Conditions overview](https://cloud.google.com/iam/docs/conditions-overview), accessed
  2026-12-03): at most 100 conditional role bindings per allow policy, as a best practice.
- ([IAM quotas and limits](https://cloud.google.com/iam/quotas), accessed 2026-12-03): 20 bindings
  of the same role and member with different conditions.
