# ADR 0110: The Gold Files Cover Every Company With a 10-K or 10-Q

| Field | Value |
| ----- | ----- |
| Status | Accepted by the project lead on 2026-12-04 ([STA-707 comment `39026701`](https://linear.app/state-machine/issue/STA-707#comment-39026701), accessed 2026-12-04). Amendment 1: Accepted by the project lead on 2026-12-14 ([STA-838 comment `31ce3f60`](https://linear.app/state-machine/issue/STA-838#comment-31ce3f60), accessed 2026-12-14) |
| Date | 2026-12-04 |
| Deciders | The project lead |
| Ticket | [STA-707](https://linear.app/state-machine/issue/STA-707), accessed 2026-12-04 |

## Context

[ADR 0106](0106-gold-in-bigquery-served-as-static-files.md) leaves open which companies the gold
files cover: the S&P 500 or every SEC filer. The answer sets the count of company files, the size
of `screener.json`, and the companies that the search box finds. On 2026-12-04 the project lead
chose every company with a 10-K or 10-Q in silver.

A Pages deployment holds at most 20,000 files, the files of the frontend included. Past that
limit, ADR 0106 moves the files to R2.

The choice binds the table `companies` of the gold build
([STA-718](https://linear.app/state-machine/issue/STA-718), accessed 2026-12-04), the table
`files` (STA-719), and the export job (STA-714).

**Filer**: a company with at least one 10-K, 10-Q, 10-KT, or 10-QT, or an amendment of one, in
`silver.filings`.

## Decision

1. **The files cover every filer.** The table `companies` holds one row per filer.
   `companies.json`, `screener.json`, and the company files hold the same companies.
2. **No rule drops a company that stopped filing.** A company keeps its file with the data of its
   last filing.

## Amendment 1: The Screener Shows Companies That File Now by Default

Date: 2026-12-14. Ticket: [STA-838](https://linear.app/state-machine/issue/STA-838), accessed
2026-12-14.

**Reason.** The decision above keeps each company that stopped filing in `screener.json`. Measured
on 2026-12-14 in the dev release `2026-12-13-81d8a466`: 9,168 of the 15,303 rows have no 10-K,
10-Q, 10-KT, or 10-QT, and no amendment of one, filed since 2025-09-13. So the screener lists more
companies that stopped filing than companies that file now.

**Active**: a company whose latest 10-K, 10-Q, 10-KT, or 10-QT, or an amendment of one, has a
filing date on or after `as_of` minus 15 months.

**Decision.**

1. **Gold marks each company as active or not.** `screener.json` holds a boolean column `active`
   and the column `latest_filed`, from the filing date of the latest filing of the company.
2. **The screener shows only the active companies by default.** A switch, off by default, adds
   the other companies. Each row that is not active shows the date of its latest filing.
3. **The decision above stays.** The gold files still cover every filer. `companies.json`, the
   company files, and the search keep every company.

**Options considered.**

Measured on 2026-12-14 in the dev release `2026-12-13-81d8a466` (15,303 rows), from
`screener.json` and the list `filings` of each company file. "Shown" counts the rows that the
screener shows by default.

| Option | Shown | Shown without a quarter | Changes in gold |
| ------ | ----- | ----------------------- | --------------- |
| **A (chosen): a flag `active` in gold, 15 months** | 6,135 | 1,049 | Two columns in `screener.json` |
| B: the frontend hides each row whose `latest_quarter_end` is older than 15 months | 4,739 | 0 | None |
| C: `screener.json` holds only the active companies, the others keep their company file | 6,135 | 1,049 | Fewer rows in `screener.json` |

Rows shown by A for other windows: 5,945 at 12 months, 6,253 at 18 months, and 6,478 at 24
months.

Why A won:

- The project lead chose A, the window of 15 months, and the switch on 2026-12-14.
- A counts filings, so it keeps the 1,049 active companies without a quarter. B hides them, for
  example a company with no `Revenue` value in its quarters.
- 15 months cover one annual 10-K and three months of delay.
- The rule lives in gold, next to `as_of`, so each reader of the file applies the same rule.
- C leaves the user no way to show the other companies in the screener.

Facts behind the counts:

- 4,812 rows have no quarter. A quarter needs a quarterly `Revenue` value. 2,283 of these
  companies have no standardized fact, and 2,232 of those filed for the last time before 2015.
  2,385 have facts but no `Revenue` value. 144 have `Revenue` values, but none for one quarter.
- Of the 9,168 rows that are not active, 144 have a ticker.

**Consequences.**

- The default list of the screener holds about 6,100 companies, not about 15,300.
- A company that files a late amendment of an old report counts as active for 15 months.
- A company that files on time but has no quarter shows in the default list with empty values.
  The cause lies in gold, not in this rule.
- `screener.json` changes its schema. The frontend reads the new version in the same release.
- A count of company files near 18,000 still reopens the decision above. This amendment does not
  change the count of files.

**Sources.**

- The answers of the lead on 2026-12-14: [STA-838 comment `31ce3f60`](https://linear.app/state-machine/issue/STA-838#comment-31ce3f60)
  (accessed 2026-12-14).
- `gcloud storage cp` of `releases/2026-12-13-81d8a466-da1c-4446-bf96-ec32441e8579/gold.tar.gz`
  from `arkad-dev-516509-gold-files` on 2026-12-14: the counts of the table and of the rows
  without a quarter.
- `bq query` in `arkad-dev-516509` on 2026-12-14: the count of facts, of `Revenue` facts, and of
  quarterly `Revenue` facts per CIK in `gold.mirror_standardized_facts`.

## Amendment 2: The Files Cover Foreign Companies That Have a Value

Date: 2026-12-28. Decided by the project lead in the brief of the epic Foreign Filers
([STA-1185](https://linear.app/state-machine/issue/STA-1185), accessed 2026-12-28). Ticket:
[STA-1187](https://linear.app/state-machine/issue/STA-1187), accessed 2026-12-28. The agent of the
ticket chose to keep the schema version (part 4).

**Reason.** The decision above leaves out each company that files its annual report on form 20-F or
40-F, such as Alibaba and ASML. Both report in US GAAP, and silver holds their standardized values.

**Foreign company** here: a company whose filings in `silver.filings` are all of the forms 20-F and
40-F or amendments of them.

**Decision.**

1. **A foreign company gets a file if it has at least one standardized `Revenue` or `NetIncome` for one
   year or one quarter, in the currency of its file.** These values give the period ends of
   the file. Without them, the file has no revenue and no net income. Most foreign companies without
   one report in IFRS, which silver does not standardize yet.
2. **The rule for the other companies stays.** A company with a 10-K or 10-Q gets a file without a
   value too.
3. **The forms 20-F and 40-F and their amendments are annual reports** in every rule of gold, as a
   10-K is.
4. **The version of the company file stays.** `form` of `filings` takes four new values. The site
   accepts them before the first file holds them. A new version would make the site refuse every
   file until its next release.

**Options considered.**

Counted on 2026-12-28 in `silver.filings` and `gold.mirror_standardized_facts` in dev. The count of
option A takes every foreign company with a standardized value of any concept and currency, so its two
numbers are upper limits.

| Option | Foreign companies with a file | Company files in total |
| ------ | ----------------------------- | ---------------------- |
| **A (chosen):** each foreign company with a `Revenue` or `NetIncome` in its currency | At most 952 | At most 16,264 |
| B: every foreign company | 1,834 | 17,146 |
| C: no foreign company | 0 | 15,312 |

Why A won: B adds files without a figure, and it brings the count near the limit. C shows a company
only after it changes its forms.

**Assumptions.**

- A company that always reported in IFRS has no standardized value. A plug-in for `ifrs-full` in silver
  makes this false. The number of files then grows by the companies of option B.

**Consequences.**

- The build writes at most 16,264 company files, against the limit of 20,000. At most 952 of them belong
  to foreign companies, and at most 683 of these filed a 20-F or 40-F since 2025-09-28.
- 116 of the 952 companies have no `Revenue` value, so their currency is `USD` by the rule of
  [ADR 0112](0112-currency-of-a-company-from-its-latest-revenue.md). If such a company has no
  `NetIncome` in USD, it gets no file. The count of 952 includes these companies. Nobody has counted them.
  After the first build, the number of rows of `gold.companies` gives the exact count.
- Of the 952 companies, one files its revenue in USD and in a unit after `USD` in the alphabet, `VND`.
  The tie rule of ADR 0112 gives it `USD`.
- The build needs no run in the mode `full`. `mirror_filings` reads every filing of silver each day,
  and `mirror_standardized_facts` already holds the values of the foreign companies.
- A foreign company that changes from US GAAP to IFRS keeps its file with its old figures.
- `active` of Amendment 1 also counts the filing date of a 20-F and a 40-F.
- A count of company files near 18,000 still reopens the decision.

**Sources.**

- `bq query` in `arkad-dev-516509` on 2026-12-28: the companies of `silver.filings` by their forms,
  joined with `gold.mirror_standardized_facts` by CIK.
- `bq query` in `arkad-dev-516509` on 2026-12-28: the values of Alibaba and ASML in
  `gold.mirror_standardized_facts`. Filing `0001193125-26-231755` of Alibaba gives values in CNY and
  USD. Filing `0001628280-26-011378` of ASML gives values in EUR.

## Amendment 3: A Foreign Broker-Dealer Counts by Its Net Revenue

Date: 2027-01-02. Decided by the agent of
[STA-880](https://linear.app/state-machine/issue/STA-880), accessed 2027-01-02. Reason:
[ADR 0151](0151-statement-lines-per-template.md), Amendment 8, makes `NetRevenue` the revenue of a broker-dealer.

For a foreign broker-dealer, `NetRevenue` takes the place of `Revenue` in item 1 of Amendment 2. `NetIncome` counts as before.

## Options Considered

Counted on 2026-12-04 in `silver.filings` in dev.

| Option | Companies | Source of the list | Room under 20,000 files |
| ------ | --------- | ------------------ | ----------------------- |
| **A (chosen):** every filer | 15,298 | `filings`, in silver | About 4,700, less the files of the frontend |
| B: each filer with a 10-K or 10-Q in the last 24 months | 6,486 (since 2024-12-04) | `filings`, in silver | About 13,500 |
| C: the S&P 500 | About 500 | No free machine-readable list | About 19,500 |

Facts behind the table:

- The first filing in `silver.filings` dates from 2009-04-15.
- New filers per year, by the year of their first filing: 444 in 2022, 324 in 2023, 278 in 2024,
  402 in 2025, and 502 in 2026.
- The list of the S&P 500 belongs to S&P Dow Jones Indices. A page of a list for people is not a
  source (`AGENTS.md`, "No Scraping").

Why A won:

- The project lead chose A on 2026-12-04. A covers each company that filed a 10-K or 10-Q since
  2009, not only the companies that file today.
- At about 500 new filers a year, A reaches about 18,000 files in more than five years.
- B hides about 8,800 companies that stopped filing.
- C needs a list that no free machine-readable source holds.

## Consequences

- The files cover about 15,300 companies, and `screener.json` holds an entry for each.
- The screener lists companies that stopped filing, with the data of their last filing.
- A company without an entry in the SEC file `company_tickers.json` has no ticker in the files.
- The count grows with each new filer, and the room under 20,000 files shrinks.

## Open Questions

- If the count of company files passes about 18,000, this decision reopens before the limit of
  20,000.
- If a licensed index list joins silver, an index filter can join the screener.
- The count of the files of the frontend under the limit. STA-720 counts them.

## Sources

- The decision of the lead on 2026-12-04: [STA-707 comment `c8cca06b`](https://linear.app/state-machine/issue/STA-707#comment-c8cca06b-8b7b-4707-9da7-61d9fb7a4cdf)
  (accessed 2026-12-04).
- `bq query` in `arkad-dev-516509` on 2026-12-04: the count of `entity_id` in `silver.filings` for
  the forms of the 10-K and the 10-Q, in total and filed since 2024-12-04
  (`gold_measure_coverage_1796405516`), and by the year of the first filing
  (`gold_adr_first_filing_1796406220`).
- ([Cloudflare Pages limits](https://developers.cloudflare.com/pages/platform/limits), accessed
  2026-12-04): files per site.
