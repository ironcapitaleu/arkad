//! # Shared
//!
//! Provides the domain types of the API, which depend on no route.
//!
//! Most types here are types of the `/v1` contract. Each one converts from its `xbrl` domain
//! type through [`FromDomain`](crate::traits::from_domain::FromDomain).
//!
//! ## Modules
//!
//! - [`accession_number`]: The accession number of a filing.
//! - [`account_id`]: The [`AccountId`](account_id::AccountId), the key of an account, and the
//!   [`InvalidAccountId`](account_id::InvalidAccountId) for a string that is not a UUID.
//! - [`account_plan`]: The [`AccountPlan`](account_plan::AccountPlan) an account is on, and the
//!   [`InvalidAccountPlan`](account_plan::InvalidAccountPlan) for a string that is not a plan.
//! - [`api_key`]: The [`ApiKey`](api_key::ApiKey) that a client sends to call `/v1`, with its
//!   format, checksum, and digest.
//! - [`api_key_id`]: The [`ApiKeyId`](api_key_id::ApiKeyId), the key of one API key, and the
//!   [`InvalidApiKeyId`](api_key_id::InvalidApiKeyId) for a string that is not a UUID.
//! - [`api_key_name`]: The [`ApiKeyName`](api_key_name::ApiKeyName), the label of one API key,
//!   and the [`InvalidApiKeyName`](api_key_name::InvalidApiKeyName) for a string that is not a
//!   name.
//! - [`api_key_record`]: The [`ApiKeyRecord`](api_key_record::ApiKeyRecord), the stored form of
//!   one API key.
//! - [`call_source`]: The [`CallSource`](call_source::CallSource), the API key or the connected apps
//!   that a call came from.
//! - [`channel`]: The [`Channel`](channel::Channel), the kind of credential of a call, and
//!   the [`InvalidChannel`](channel::InvalidChannel) for a string that is not a channel.
//! - [`cik`]: The [`Cik`](cik::Cik), the number that the SEC gives a company, and the
//!   [`InvalidCik`](cik::InvalidCik) for a string that is not a CIK.
//! - [`company_file`]: The [`CompanyFile`](company_file::CompanyFile), the figures of one company.
//! - [`concept_id`]: The `snake_case` identifier of a canonical concept.
//! - [`confidence`]: The resolution tier that produced a fact.
//! - [`counted_call`]: The [`CountedCall`](counted_call::CountedCall), one API call with its source
//!   and what the limits decided.
//! - [`daily_usage`]: The [`DailyUsage`](daily_usage::DailyUsage), the calls of one account,
//!   channel, and UTC day.
//! - [`depth`]: The [`Depth`](depth::Depth) of data that a plan gives one channel.
//! - [`exact_decimal`]: An exact decimal number as a string.
//! - [`fiscal_period`]: The fiscal period of a fact or a filing.
//! - [`key_environment`]: The [`KeyEnvironment`](key_environment::KeyEnvironment) an API key
//!   works in, and the [`InvalidKeyEnvironment`](key_environment::InvalidKeyEnvironment) for a
//!   string that is not an environment.
//! - [`listed_company`]: The [`ListedCompany`](listed_company::ListedCompany), one entry of the
//!   list of companies.
//! - [`pascal_case`]: The [`PascalCase`](pascal_case::PascalCase) name and its conversion to
//!   `snake_case`.
//! - [`period`]: The period that a fact covers.
//! - [`protected_resource`]: The [`ProtectedResource`](protected_resource::ProtectedResource), the
//!   address of a route that accepts OAuth tokens.
//! - [`quota`]: The [`QuotaRequest`](quota::QuotaRequest), the
//!   [`QuotaDecision`](quota::QuotaDecision), and the [`QuotaState`](quota::QuotaState) of one
//!   count of a quota store.
//! - [`source_usage`]: The [`SourceUsage`](source_usage::SourceUsage), the calls of one account from
//!   one source on one UTC day.
//! - [`mod@unit`]: The unit of a fact as a string.
//! - [`usage_key`]: The [`UsageKey`](usage_key::UsageKey) of the call count of one account,
//!   channel, and UTC day, and the [`InvalidUsageKey`](usage_key::InvalidUsageKey) for a string
//!   that is not a usage key.
//! - [`window`]: The [`Window`](window::Window) that one quota limit counts over, and the
//!   [`InvalidWindow`](window::InvalidWindow) for a string that is not a window.

pub mod accession_number;
pub mod account_id;
pub mod account_plan;
pub mod api_key;
pub mod api_key_id;
pub mod api_key_name;
pub mod api_key_record;
pub mod call_source;
pub mod channel;
pub mod cik;
pub mod company_file;
pub mod concept_id;
pub mod confidence;
pub mod counted_call;
pub mod daily_usage;
pub mod depth;
pub mod exact_decimal;
pub mod fiscal_period;
pub mod key_environment;
pub mod listed_company;
pub mod pascal_case;
pub mod period;
pub mod protected_resource;
pub mod quota;
pub mod source_usage;
pub mod unit;
pub mod usage_key;
pub mod window;
