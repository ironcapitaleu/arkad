# The namespace that counts the feedback reports of each visitor, so that the feedback function of
# the frontend can limit them. The Pages project binds it as `FEEDBACK_LIMITS`.
resource "cloudflare_workers_kv_namespace" "feedback_limits" {
  account_id = var.account_id
  title      = "arkadic-frontend-feedback-limits-${var.environment}"
}
