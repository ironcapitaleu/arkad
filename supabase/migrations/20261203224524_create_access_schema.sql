-- The schema of the access tables: API keys and usage counts. Only the `api` binary reads and
-- writes it, through a direct database connection.
--
-- The Data API serves only the schemas in `[api] schemas` of `supabase/config.toml`, and that list
-- leaves out `access`. The revoke below, and the revoke of each table in its own migration, keep
-- the tables closed to the roles of the Data API even if a later config change lists the schema.
CREATE SCHEMA access;

REVOKE ALL ON SCHEMA access FROM anon, authenticated;
