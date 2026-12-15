output "project_ref" {
  description = "The reference of the Supabase project, the target of a command of the Supabase CLI, such as `supabase config push --remote <project_ref>`."
  value       = supabase_project.this.id
}

output "supabase_url" {
  description = "The URL of the project, the value of `SUPABASE_URL` of `api`. `api` fetches the public keys of the login tokens from it. The URL is public."
  value       = "https://${supabase_project.this.id}.supabase.co"
}

output "database_url_secret" {
  description = "The name of the secret in Secret Manager that holds the connection string of `api`."
  value       = google_secret_manager_secret.database_url.secret_id
}
