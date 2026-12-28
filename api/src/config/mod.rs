//! # Config
//!
//! Provides the [`Config`] of the `api` binary, read from environment variables, and the root
//! certificate and the pool size of its database.
//!
//! ## Modules
//!
//! - [`config_error`]: The [`ConfigError`] for a missing or invalid variable.
//! - [`database_url`]: The [`DatabaseUrl`], whose `Debug` output leaves the URL out.
//! - [`plan_limits`]: The [`PlanLimits`] of each plan, read from [`PLAN_LIMITS_ENV_VAR`].

use std::env;
use std::ffi::{OsStr, OsString};
use std::net::{Ipv4Addr, SocketAddr};
use std::num::{NonZeroU16, NonZeroUsize};

use reqwest::Url;

use crate::shared::key_environment::KeyEnvironment;

pub mod config_error;
pub mod database_url;
pub mod plan_limits;

pub use config_error::ConfigError;
pub use database_url::DatabaseUrl;
pub use plan_limits::{CallLimits, PlanLimits};

/// The environment variable that holds the port.
pub const PORT_ENV_VAR: &str = "PORT";

/// The environment variable that turns on the Swagger UI at `/internal/docs`.
///
/// The value `true` turns the page on. The value `false` or a missing variable turns it off.
pub const INTERNAL_DOCS_ENABLED_ENV_VAR: &str = "INTERNAL_DOCS_ENABLED";

/// The environment variable that holds the base URL of the Supabase project, such as
/// `http://127.0.0.1:54321` for the local stack.
///
/// The API fetches the public keys for login tokens from this project. The variable is required.
/// Its scheme must be `http` or `https`, and it has no path, query, or fragment.
pub const SUPABASE_URL_ENV_VAR: &str = "SUPABASE_URL";

/// The environment variable that holds the base URL of our website, such as `https://arkadic.dev`.
///
/// The website serves the company data below `/data`. It is also the only site whose pages can call
/// the routes under `/v1/account` from a browser. The variable is required. Its value follows the
/// rules of [`SUPABASE_URL_ENV_VAR`].
pub const SITE_URL_ENV_VAR: &str = "SITE_URL";

/// The environment variable that holds the public address of the API, such as
/// `https://api.example.com`.
///
/// The OAuth metadata of `/mcp` names this address, and a client compares it with the address that a
/// person entered. The variable is optional. Without it, `/mcp` accepts an API key only. Its value
/// follows the rules of [`SUPABASE_URL_ENV_VAR`].
///
/// Leave the variable unset in `production`, because `/mcp` does not check for which server a client
/// got its token.
pub const API_PUBLIC_URL_ENV_VAR: &str = "API_PUBLIC_URL";

/// The environment variable that holds the limits and the depth of each plan, as JSON.
///
/// The variable is required. [`plan_limits`] describes the shape of the value. The repository
/// holds no real limit, so a deployment sets the value from a variable of its GitHub environment.
pub const PLAN_LIMITS_ENV_VAR: &str = "PLAN_LIMITS";

/// The environment variable that holds the URL of the Postgres database of the Supabase project.
///
/// The variable is required. The URL sets `sslmode=require`, such as the URL of the shared pooler
/// on port 6543, or `sslmode=disable` for the local stack. With `sslmode=require`, the API trusts
/// only [`SUPABASE_ROOT_CERTIFICATE_PEM`]. `main` parses the URL when it builds the pool.
pub const DATABASE_URL_ENV_VAR: &str = "DATABASE_URL";

/// The environment variable that holds the environment of the API keys that the API creates and
/// accepts: `live` in production, `test` in development.
///
/// The variable is required.
pub const API_KEY_ENVIRONMENT_ENV_VAR: &str = "API_KEY_ENVIRONMENT";

/// The root certificate "Supabase Root 2021 CA" in PEM format. The certificate of the shared
/// pooler of Supabase chains to it, and no public root store holds it. It expires on 2031-04-26.
pub const SUPABASE_ROOT_CERTIFICATE_PEM: &str = include_str!("supabase_root_2021_ca.pem");

/// The most connections to the database that one instance of the API holds.
pub const DATABASE_POOL_SIZE: NonZeroUsize =
    NonZeroUsize::new(10).expect("Given the hardcoded size 10, the size should be above zero");

/// Whether the router serves the Swagger UI at `/internal/docs`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InternalDocs {
    /// The router serves the page.
    Enabled,
    /// The router does not serve the page, so `/internal/docs` answers `404`.
    Disabled,
}

/// The configuration of the `api` binary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    port: NonZeroU16,
    internal_docs: InternalDocs,
    supabase_url: String,
    site_url: String,
    api_public_url: Option<String>,
    plan_limits: PlanLimits,
    database_url: DatabaseUrl,
    key_environment: KeyEnvironment,
}

impl Config {
    /// Reads the configuration from the environment variables of the process.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] if a required variable is missing or holds an invalid value.
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_lookup(|name| env::var_os(name))
    }

    fn from_lookup(lookup: impl Fn(&str) -> Option<OsString>) -> Result<Self, ConfigError> {
        let port = parse_port(lookup(PORT_ENV_VAR))?;
        let internal_docs = parse_internal_docs(lookup(INTERNAL_DOCS_ENABLED_ENV_VAR).as_deref())?;
        let supabase_url = parse_base_url(SUPABASE_URL_ENV_VAR, lookup(SUPABASE_URL_ENV_VAR))?;
        let site_url = parse_base_url(SITE_URL_ENV_VAR, lookup(SITE_URL_ENV_VAR))?;
        let api_public_url = lookup(API_PUBLIC_URL_ENV_VAR)
            .map(|value| parse_base_url(API_PUBLIC_URL_ENV_VAR, Some(value)))
            .transpose()?;
        let plan_limits = parse_plan_limits(lookup(PLAN_LIMITS_ENV_VAR))?;
        let database_url = parse_database_url(lookup(DATABASE_URL_ENV_VAR))?;
        let key_environment = parse_key_environment(lookup(API_KEY_ENVIRONMENT_ENV_VAR))?;
        Ok(Self {
            port,
            internal_docs,
            supabase_url,
            site_url,
            api_public_url,
            plan_limits,
            database_url,
            key_environment,
        })
    }

    /// Returns the port the API listens on.
    #[must_use]
    pub const fn port(&self) -> NonZeroU16 {
        self.port
    }

    /// Returns whether the router serves the Swagger UI at `/internal/docs`.
    #[must_use]
    pub const fn internal_docs(&self) -> InternalDocs {
        self.internal_docs
    }

    /// Returns the base URL of the Supabase project from [`SUPABASE_URL_ENV_VAR`], without a
    /// trailing `/`.
    #[must_use]
    pub fn supabase_url(&self) -> &str {
        &self.supabase_url
    }

    /// Returns the base URL of our website from [`SITE_URL_ENV_VAR`], without a trailing `/`.
    #[must_use]
    pub fn site_url(&self) -> &str {
        &self.site_url
    }

    /// Returns the public address of the API from [`API_PUBLIC_URL_ENV_VAR`], without a trailing `/`,
    /// or `None` if the variable is not set.
    #[must_use]
    pub fn api_public_url(&self) -> Option<&str> {
        self.api_public_url.as_deref()
    }

    /// Returns the limits and the depth of each plan from [`PLAN_LIMITS_ENV_VAR`].
    #[must_use]
    pub const fn plan_limits(&self) -> &PlanLimits {
        &self.plan_limits
    }

    /// Returns the URL of the database from [`DATABASE_URL_ENV_VAR`].
    #[must_use]
    pub const fn database_url(&self) -> &DatabaseUrl {
        &self.database_url
    }

    /// Returns the environment of the API keys from [`API_KEY_ENVIRONMENT_ENV_VAR`].
    #[must_use]
    pub const fn key_environment(&self) -> KeyEnvironment {
        self.key_environment
    }

    /// Returns the address the API binds to. It covers every IPv4 interface and uses
    /// [`Config::port`].
    #[must_use]
    pub fn socket_addr(&self) -> SocketAddr {
        SocketAddr::from((Ipv4Addr::UNSPECIFIED, self.port.get()))
    }
}

fn parse_port(value: Option<OsString>) -> Result<NonZeroU16, ConfigError> {
    let value = value.ok_or_else(|| ConfigError::missing_env_var(PORT_ENV_VAR))?;
    let text = value.to_str().ok_or_else(|| {
        ConfigError::invalid_env_var(PORT_ENV_VAR, "the value is not valid UTF-8")
    })?;
    text.parse::<NonZeroU16>()
        .map_err(|error| ConfigError::invalid_env_var(PORT_ENV_VAR, error.to_string()))
}

fn parse_internal_docs(value: Option<&OsStr>) -> Result<InternalDocs, ConfigError> {
    match value.map(OsStr::to_str) {
        Some(Some("true")) => Ok(InternalDocs::Enabled),
        None | Some(Some("false")) => Ok(InternalDocs::Disabled),
        Some(_) => Err(ConfigError::invalid_env_var(
            INTERNAL_DOCS_ENABLED_ENV_VAR,
            "the value is neither 'true' nor 'false'",
        )),
    }
}

/// Reads the variable `name` as the base URL of a site, without a trailing `/`.
fn parse_base_url(name: &str, value: Option<OsString>) -> Result<String, ConfigError> {
    let value = value.ok_or_else(|| ConfigError::missing_env_var(name))?;
    let text = value
        .into_string()
        .map_err(|_| ConfigError::invalid_env_var(name, "the value is not valid UTF-8"))?;
    let url =
        Url::parse(&text).map_err(|error| ConfigError::invalid_env_var(name, error.to_string()))?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(ConfigError::invalid_env_var(
            name,
            "the scheme is neither 'http' nor 'https'",
        ));
    }
    if url.path() != "/" || url.query().is_some() || url.fragment().is_some() {
        return Err(ConfigError::invalid_env_var(
            name,
            "the URL has a path, a query, or a fragment",
        ));
    }
    Ok(url.as_str().trim_end_matches('/').to_owned())
}

fn parse_plan_limits(value: Option<OsString>) -> Result<PlanLimits, ConfigError> {
    let value = value.ok_or_else(|| ConfigError::missing_env_var(PLAN_LIMITS_ENV_VAR))?;
    let text = value.into_string().map_err(|_| {
        ConfigError::invalid_env_var(PLAN_LIMITS_ENV_VAR, "the value is not valid UTF-8")
    })?;
    PlanLimits::from_json(&text)
}

fn parse_database_url(value: Option<OsString>) -> Result<DatabaseUrl, ConfigError> {
    let value = value.ok_or_else(|| ConfigError::missing_env_var(DATABASE_URL_ENV_VAR))?;
    let text = value.into_string().map_err(|_| {
        ConfigError::invalid_env_var(DATABASE_URL_ENV_VAR, "the value is not valid UTF-8")
    })?;
    Ok(DatabaseUrl::new(text))
}

fn parse_key_environment(value: Option<OsString>) -> Result<KeyEnvironment, ConfigError> {
    let value = value.ok_or_else(|| ConfigError::missing_env_var(API_KEY_ENVIRONMENT_ENV_VAR))?;
    value
        .to_str()
        .and_then(|text| text.parse().ok())
        .ok_or_else(|| {
            ConfigError::invalid_env_var(
                API_KEY_ENVIRONMENT_ENV_VAR,
                "the value is neither 'live' nor 'test'",
            )
        })
}

#[cfg(test)]
mod tests {
    use std::num::{NonZeroU16, NonZeroU32};

    use pretty_assertions::assert_eq;

    use super::*;
    use crate::shared::account_plan::AccountPlan;
    use crate::shared::channel::Channel;
    use crate::shared::depth::Depth;
    use crate::tests::fixtures::sample_plan_limits::SAMPLE_PLAN_LIMITS_JSON;

    const SUPABASE_URL: &str = "http://127.0.0.1:54321";

    const LOCAL_DATABASE_URL: &str =
        "postgres://postgres.pooler-dev:postgres@127.0.0.1:54329/postgres?sslmode=disable";

    /// Returns a lookup that holds `port` and a valid `SUPABASE_URL`, and no other variable.
    fn lookup_port(port: Option<&'static str>) -> impl Fn(&str) -> Option<OsString> {
        lookup(port, Some(SUPABASE_URL))
    }

    /// Returns a lookup that holds `port`, `supabase_url`, and the sample `PLAN_LIMITS`, and no
    /// other variable.
    fn lookup(
        port: Option<&'static str>,
        supabase_url: Option<&'static str>,
    ) -> impl Fn(&str) -> Option<OsString> {
        lookup_with_plan_limits(port, supabase_url, Some(SAMPLE_PLAN_LIMITS_JSON))
    }

    /// Returns a lookup that holds `port`, `supabase_url`, `plan_limits`, the URL of the local
    /// database, the URL of a website, and the key environment `test`, and no other variable.
    fn lookup_with_plan_limits(
        port: Option<&'static str>,
        supabase_url: Option<&'static str>,
        plan_limits: Option<&'static str>,
    ) -> impl Fn(&str) -> Option<OsString> {
        move |name| {
            match name {
                PORT_ENV_VAR => port,
                SUPABASE_URL_ENV_VAR => supabase_url,
                SITE_URL_ENV_VAR => Some("https://arkadic.dev/"),
                PLAN_LIMITS_ENV_VAR => plan_limits,
                DATABASE_URL_ENV_VAR => Some(LOCAL_DATABASE_URL),
                API_KEY_ENVIRONMENT_ENV_VAR => Some("test"),
                _ => None,
            }
            .map(OsString::from)
        }
    }

    #[test]
    fn should_read_the_port_when_port_is_a_valid_number() {
        let lookup = lookup_port(Some("8080"));

        let expected_result = Ok(8080);

        let result = Config::from_lookup(lookup).map(|config| config.port().get());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_with_invalid_env_var_when_port_is_above_65535() {
        let lookup = lookup_port(Some("65536"));

        let expected_result = Err(ConfigError::invalid_env_var(
            "PORT",
            "number too large to fit in target type",
        ));

        let result = Config::from_lookup(lookup);

        assert_eq!(result, expected_result);
    }

    #[cfg(unix)]
    #[test]
    fn should_fail_with_invalid_env_var_when_port_is_not_utf8() {
        use std::os::unix::ffi::OsStringExt;

        let value = Some(OsString::from_vec(vec![0x38, 0xFF]));

        let expected_result = Err(ConfigError::invalid_env_var(
            "PORT",
            "the value is not valid UTF-8",
        ));

        let result = parse_port(value);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_with_missing_env_var_when_port_is_unset() {
        let lookup = lookup_port(None);

        let expected_result = Err(ConfigError::missing_env_var("PORT"));

        let result = Config::from_lookup(lookup);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_with_invalid_env_var_when_port_is_not_a_number() {
        let lookup = lookup_port(Some("eighty"));

        let expected_result = Err(ConfigError::invalid_env_var(
            "PORT",
            "invalid digit found in string",
        ));

        let result = Config::from_lookup(lookup);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_with_invalid_env_var_when_port_is_zero() {
        let lookup = lookup_port(Some("0"));

        let expected_result = Err(ConfigError::invalid_env_var(
            "PORT",
            "number would be zero for non-zero type",
        ));

        let result = Config::from_lookup(lookup);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_bind_to_every_interface_for_config() {
        let config = Config::from_lookup(lookup_port(Some("8080"))).expect(
            "Given the valid hardcoded port 8080, reading the config should always succeed",
        );

        let expected_result = SocketAddr::from(([0, 0, 0, 0], 8080));

        let result = config.socket_addr();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_disable_internal_docs_when_internal_docs_enabled_is_unset() {
        let value = None;

        let expected_result = Ok(InternalDocs::Disabled);

        let result = parse_internal_docs(value);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_enable_internal_docs_when_internal_docs_enabled_is_true() {
        let value = Some(OsStr::new("true"));

        let expected_result = Ok(InternalDocs::Enabled);

        let result = parse_internal_docs(value);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_disable_internal_docs_when_internal_docs_enabled_is_false() {
        let value = Some(OsStr::new("false"));

        let expected_result = Ok(InternalDocs::Disabled);

        let result = parse_internal_docs(value);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_with_invalid_env_var_when_internal_docs_enabled_is_yes() {
        let value = Some(OsStr::new("yes"));

        let expected_result = Err(ConfigError::invalid_env_var(
            "INTERNAL_DOCS_ENABLED",
            "the value is neither 'true' nor 'false'",
        ));

        let result = parse_internal_docs(value);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_disable_internal_docs_when_only_port_is_set() {
        let lookup = lookup_port(Some("8080"));

        let expected_result = Ok(InternalDocs::Disabled);

        let result = Config::from_lookup(lookup).map(|config| config.internal_docs());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_read_the_supabase_url_when_supabase_url_is_an_http_url() {
        let lookup = lookup(Some("8080"), Some("http://127.0.0.1:54321"));

        let expected_result = Ok("http://127.0.0.1:54321".to_owned());

        let result = Config::from_lookup(lookup).map(|config| config.supabase_url().to_owned());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_read_the_site_url_without_its_slash_when_site_url_is_an_http_url() {
        let lookup = lookup_port(Some("8080"));

        let expected_result = Ok("https://arkadic.dev".to_owned());

        let result = Config::from_lookup(lookup).map(|config| config.site_url().to_owned());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_read_no_public_address_when_api_public_url_is_unset() {
        let lookup = lookup_port(Some("8080"));

        let expected_result = Ok(None);

        let result = Config::from_lookup(lookup)
            .map(|config| config.api_public_url().map(ToOwned::to_owned));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_read_the_public_address_without_its_slash_when_api_public_url_is_a_url() {
        let others = lookup_port(Some("8080"));
        let lookup = |name: &str| match name {
            API_PUBLIC_URL_ENV_VAR => Some(OsString::from("https://api.example.com/")),
            name => others(name),
        };

        let expected_result = Ok(Some("https://api.example.com".to_owned()));

        let result = Config::from_lookup(lookup)
            .map(|config| config.api_public_url().map(ToOwned::to_owned));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_with_invalid_env_var_when_api_public_url_has_a_path() {
        let others = lookup_port(Some("8080"));
        let lookup = |name: &str| match name {
            API_PUBLIC_URL_ENV_VAR => Some(OsString::from("https://api.example.com/mcp")),
            name => others(name),
        };

        let expected_result = Err(ConfigError::invalid_env_var(
            "API_PUBLIC_URL",
            "the URL has a path, a query, or a fragment",
        ));

        let result = Config::from_lookup(lookup);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_with_missing_env_var_when_site_url_is_unset() {
        let all = lookup_port(Some("8080"));
        let lookup = |name: &str| (name != SITE_URL_ENV_VAR).then(|| all(name)).flatten();

        let expected_result = Err(ConfigError::missing_env_var("SITE_URL"));

        let result = Config::from_lookup(lookup);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_with_missing_env_var_when_supabase_url_is_unset() {
        let lookup = lookup(Some("8080"), None);

        let expected_result = Err(ConfigError::missing_env_var("SUPABASE_URL"));

        let result = Config::from_lookup(lookup);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_with_invalid_env_var_when_supabase_url_is_not_a_url() {
        let value = Some(OsString::from("supabase.local"));

        let result = parse_base_url(SUPABASE_URL_ENV_VAR, value);

        // The test leaves out the reason, which holds the text of the `url` crate.
        assert!(matches!(
            result,
            Err(ConfigError::InvalidEnvVar { name, .. }) if name == "SUPABASE_URL"
        ));
    }

    #[test]
    fn should_fail_with_invalid_env_var_when_supabase_url_has_no_http_scheme() {
        let value = Some(OsString::from("ftp://127.0.0.1:54321"));

        let expected_result = Err(ConfigError::invalid_env_var(
            "SUPABASE_URL",
            "the scheme is neither 'http' nor 'https'",
        ));

        let result = parse_base_url(SUPABASE_URL_ENV_VAR, value);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_drop_the_trailing_slash_when_supabase_url_ends_with_a_slash() {
        let value = Some(OsString::from("https://project.supabase.co/"));

        let expected_result = Ok("https://project.supabase.co".to_owned());

        let result = parse_base_url(SUPABASE_URL_ENV_VAR, value);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_with_invalid_env_var_when_supabase_url_has_a_path() {
        let value = Some(OsString::from("https://project.supabase.co/auth/v1"));

        let expected_result = Err(ConfigError::invalid_env_var(
            "SUPABASE_URL",
            "the URL has a path, a query, or a fragment",
        ));

        let result = parse_base_url(SUPABASE_URL_ENV_VAR, value);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_with_invalid_env_var_when_supabase_url_has_a_query() {
        let value = Some(OsString::from("https://project.supabase.co?a=1"));

        let expected_result = Err(ConfigError::invalid_env_var(
            "SUPABASE_URL",
            "the URL has a path, a query, or a fragment",
        ));

        let result = parse_base_url(SUPABASE_URL_ENV_VAR, value);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_with_invalid_env_var_when_supabase_url_has_a_fragment() {
        let value = Some(OsString::from("https://project.supabase.co#top"));

        let expected_result = Err(ConfigError::invalid_env_var(
            "SUPABASE_URL",
            "the URL has a path, a query, or a fragment",
        ));

        let result = parse_base_url(SUPABASE_URL_ENV_VAR, value);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_with_missing_env_var_when_plan_limits_is_unset() {
        let lookup = lookup_with_plan_limits(Some("8080"), Some(SUPABASE_URL), None);

        let expected_result = Err(ConfigError::missing_env_var("PLAN_LIMITS"));

        let result = Config::from_lookup(lookup);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_with_invalid_env_var_when_plan_limits_is_invalid() {
        let lookup = lookup_with_plan_limits(Some("8080"), Some(SUPABASE_URL), Some("{}"));

        let expected_result = Err(ConfigError::invalid_env_var(
            "PLAN_LIMITS",
            "the value does not match the shape of plan limits, at line 1, column 2",
        ));

        let result = Config::from_lookup(lookup);

        assert_eq!(result, expected_result);
    }

    #[cfg(unix)]
    #[test]
    fn should_fail_with_invalid_env_var_when_plan_limits_is_not_utf8() {
        use std::os::unix::ffi::OsStringExt;

        let value = Some(OsString::from_vec(vec![0x7B, 0xFF]));

        let expected_result = Err(ConfigError::invalid_env_var(
            "PLAN_LIMITS",
            "the value is not valid UTF-8",
        ));

        let result = parse_plan_limits(value);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_read_the_plan_limits_when_plan_limits_is_valid() {
        let lookup = lookup_port(Some("8080"));

        let expected_result = Ok(CallLimits {
            api_access: true,
            daily_limit: NonZeroU32::new(11)
                .expect("Given the hardcoded number 11, it should never be zero"),
            minute_limit: NonZeroU32::new(2)
                .expect("Given the hardcoded number 2, it should never be zero"),
            depth: Depth::Recent {
                fiscal_years: NonZeroU16::new(3)
                    .expect("Given the hardcoded number 3, it should never be zero"),
            },
        });

        let result = Config::from_lookup(lookup).map(|config| {
            config
                .plan_limits()
                .for_call(AccountPlan::Free, Channel::ApiKey)
        });

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_with_missing_env_var_when_database_url_is_unset() {
        let value = None;

        let expected_result = Err(ConfigError::missing_env_var("DATABASE_URL"));

        let result = parse_database_url(value);

        assert_eq!(result, expected_result);
    }

    #[cfg(unix)]
    #[test]
    fn should_fail_with_invalid_env_var_when_database_url_is_not_utf8() {
        use std::os::unix::ffi::OsStringExt;

        let value = Some(OsString::from_vec(vec![0x70, 0xFF]));

        let expected_result = Err(ConfigError::invalid_env_var(
            "DATABASE_URL",
            "the value is not valid UTF-8",
        ));

        let result = parse_database_url(value);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_read_the_database_url_when_every_variable_is_set() {
        let lookup = lookup_port(Some("8080"));

        let expected_result = Ok(LOCAL_DATABASE_URL.to_owned());

        let result =
            Config::from_lookup(lookup).map(|config| config.database_url().as_str().to_owned());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_with_missing_env_var_when_api_key_environment_is_unset() {
        let value = None;

        let expected_result = Err(ConfigError::missing_env_var("API_KEY_ENVIRONMENT"));

        let result = parse_key_environment(value);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_with_invalid_env_var_when_api_key_environment_is_staging() {
        let value = Some(OsString::from("staging"));

        let expected_result = Err(ConfigError::invalid_env_var(
            "API_KEY_ENVIRONMENT",
            "the value is neither 'live' nor 'test'",
        ));

        let result = parse_key_environment(value);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_read_live_when_api_key_environment_is_live() {
        let value = Some(OsString::from("live"));

        let expected_result = Ok(KeyEnvironment::Live);

        let result = parse_key_environment(value);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_read_the_key_environment_when_every_variable_is_set() {
        let lookup = lookup_port(Some("8080"));

        let expected_result = Ok(KeyEnvironment::Test);

        let result = Config::from_lookup(lookup).map(|config| config.key_environment());

        assert_eq!(result, expected_result);
    }
}
