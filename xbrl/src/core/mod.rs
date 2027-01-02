//! # Core Domain Types
//!
//! Provides the fact model, the standard concept set, and the types every source and every
//! taxonomy plug-in shares.
//!
//! The core knows no taxonomy and no source. Its types are open, so a new currency, form, or
//! namespace needs no change here.
//!
//! ## Modules
//!
//! - [`alias`]: Tiers 1 and 2 of resolution on one filing.
//! - [`balance_line`]: The line of the balance sheet that the filer reports with another element.
//! - [`cadence_filter`]: The filter that keeps a candidate only at the dates its concept has
//!   values.
//! - [`candidate`]: The value one filing gives for one standard concept.
//! - [`cents_per_share`]: The amount per share that the filer reports in cents.
//! - [`chronology`]: The gap check over time.
//! - [`closed_group`]: The derivation of a member of a closed group of the roll-up tree.
//! - [`closing_balance`]: The line of the balance sheet that the closing balance of the cash flow statement gives, and
//!   the lines that it leaves out.
//! - [`concept`]: Concept names, namespace families, and namespaces.
//! - [`confidence`]: How a standardized value was resolved.
//! - [`contradicted_total`]: The filed totals of the costs that hold only some lines.
//! - [`currency_codes`]: The tables of currency codes.
//! - [`dedup`]: The dedup rules of the standardized layer.
//! - [`elements`]: The standard concept set.
//! - [`entity_name`]: The name of a company.
//! - [`entity_split`]: The line of the balance sheet that the filer reports per group of entities.
//! - [`fact`]: The as-is fact, its value key, and the types of its fields.
//! - [`fact_set`]: The standardized facts of one entity and one period.
//! - [`filed_sum`]: The lines that the calculation linkbase of the filer adds up.
//! - [`filing`]: A filing, its ID, and the entity ID.
//! - [`finding`]: A fact about the data that a step reports without failing the run.
//! - [`fiscal_period`]: The fiscal period of a filing as filed.
//! - [`fiscal_year`]: The fiscal year of a filing as filed.
//! - [`fiscal_year_end`]: The fiscal year end of a company as a filing states it.
//! - [`flow_part`]: The cash flow totals from the flows of the continuing and the discontinued operations.
//! - [`form`]: The form type of a filing as filed.
//! - [`graph`]: The resolution and validation engine.
//! - [`invalid_value`]: The error of a core value type.
//! - [`issued_shares`]: The correction of a share total that counts the issued shares.
//! - [`line_labels`]: The labels that a filing gives the totals and lines of its filed sums, and its earnings per share.
//! - [`line_sum`]: The lines of revenue that a filing reports only per member.
//! - [`member_label`]: The label that a filing gives one member of an axis.
//! - `member_total`: The total of a line that a filing reports only by member.
//! - [`mislabeled_total`]: The comprehensive incomes that a filer reports as the other comprehensive income.
//! - [`parent_equity`]: The line of the filer that its calculation linkbase proves to be the equity of the parent.
//! - [`per_share_class`]: The amounts per share that the filer reports only per class of shares.
//! - [`per_share_sum`]: The earnings per share from the amounts of the continuing and the discontinued operations.
//! - [`period`]: Instants and durations.
//! - [`period_identity`]: The derivation of the fourth quarter from the fiscal year.
//! - [`period_template`]: The industry template of each period of an entity.
//! - [`product_level`]: The level of each product value of one filing: a total or a part.
//! - [`proven_part`]: The part that the calculation linkbase of the filer proves to be the whole.
//! - [`release`]: The taxonomy release of a plug-in.
//! - [`required_check`]: The check for required standard concepts without a value.
//! - [`restored_year`]: The dates of the year for an amount that a filing gives the dates of the fourth quarter.
//! - [`roll_up_check`]: The checks of the roll-up tree on a standardized series.
//! - [`rule`]: The ID of a rule.
//! - [`scope`]: How the coverage of a value differs from its standard concept.
//! - [`segment`]: The segment reconciliation of one filing.
//! - [`segment_sum`]: The value of the company from the members that cover it.
//! - [`series`]: The rules that run on every filing of one entity.
//! - [`share_place`]: The share counts of one filing per class of stock and per component of equity.
//! - [`share_total`]: The total of shares outstanding of one filing from its component of common stock.
//! - [`shared_amount`]: The earnings per share of a filer that reports one amount as the basic and the diluted one.
//! - [`standardized`]: One value of one standard concept.
//! - [`statement`]: The financial statements, laid out by their roll-up trees.
//! - [`sum_check`]: The checks of the sums of disclosures on a standardized series.
//! - [`suspicious_period`]: The check for periods that are most likely typos of the filer.
//! - [`taxonomy`]: The trait of a taxonomy plug-in, and the registry.
//! - [`template`]: The industry template of one filing, from its facts.
//! - [`unit`](mod@unit): Units and measures.
//! - [`unreported_cash`]: The proof that a filing reports no cash other than restricted cash.
//! - [`unreported_line`]: The proof that the income statement of a filing has no line for the operating income.
//! - [`unreported_per_share`]: The proof that a filing reports no earnings per share.
//! - [`wrong_sign`]: The pretax income and the effect of exchange rates with a sign that the other lines of the filing contradict.
//! - [`year_as_quarter`]: The amounts of a year that a filing gives the dates of the fourth quarter.
//! - [`zero_revenue`]: The revenue that the calculation linkbase of the filer uses in place of a filed zero.

pub mod alias;
pub mod balance_line;
pub mod cadence_filter;
pub mod candidate;
mod cash_balance;
pub mod cents_per_share;
mod check_tolerance;
pub mod chronology;
pub mod closed_group;
pub mod closing_balance;
pub mod concept;
pub mod confidence;
pub mod contradicted_total;
pub mod currency_codes;
pub mod dedup;
pub mod elements;
pub mod entity_name;
pub mod entity_split;
pub mod fact;
pub mod fact_set;
pub mod filed_sum;
pub mod filing;
pub mod finding;
pub mod fiscal_period;
pub mod fiscal_year;
pub mod fiscal_year_end;
pub mod flow_part;
pub mod form;
pub mod graph;
pub mod invalid_value;
pub mod issued_shares;
pub mod line_labels;
pub mod line_sum;
pub mod member_label;
mod member_total;
pub mod mislabeled_total;
pub mod parent_equity;
pub mod per_share_class;
pub mod per_share_sum;
pub mod period;
pub mod period_identity;
pub mod period_template;
pub mod product_level;
pub mod proven_part;
pub mod release;
pub mod required_check;
pub mod restored_year;
pub mod roll_up_check;
pub mod rule;
pub mod scope;
pub mod segment;
pub mod segment_sum;
pub mod series;
pub mod share_place;
pub mod share_total;
pub mod shared_amount;
pub mod standardized;
pub mod statement;
pub mod sum_check;
pub mod suspicious_period;
pub mod taxonomy;
pub mod template;
pub mod unit;
pub mod unreported_cash;
pub mod unreported_line;
pub mod unreported_per_share;
pub mod wrong_sign;
pub mod year_as_quarter;
pub mod zero_revenue;
