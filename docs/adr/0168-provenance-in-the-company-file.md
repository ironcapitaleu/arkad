# ADR 0168: The Provenance of a Value Is an Optional Key of the Company File

| Field | Value |
| ----- | ----- |
| Date | 2026-12-24 |
| Decided by | The agent of STA-1016. The project owner asked in the chat for a provenance that every user can check |
| Ticket | [STA-1016](https://linear.app/state-machine/issue/STA-1016), accessed 2026-12-24 |

## Context

A user must be able to check each value of a chart against the filings, and then agree or disagree with the
calculation. The first values are the operating cash flow, the capital expenditures, and the free cash flow.

A new gold table, `line_facts`, will name the filed facts behind each value and the facts that the value leaves
out ([STA-1015](https://linear.app/state-machine/issue/STA-1015), accessed 2026-12-24). The company file must carry them to the frontend. The choice binds the SQL that
writes the file ([STA-1008](https://linear.app/state-machine/issue/STA-1008), accessed 2026-12-24), the export,
the frontend ([STA-1009](https://linear.app/state-machine/issue/STA-1009), accessed 2026-12-24), and each later
line with a provenance.

## Assumptions

- The parser of the frontend reads each key by its name and ignores an unknown key. ADR 0132 read this in
  the code on 2026-12-20.
- Cloudflare Pages serves at most 20,000 files per site. The release holds about 15,300 company files.

## Decision

1. **The company file gets the optional key `provenance`.** `schema_version` stays 4, as ADR 0132 and
   ADR 0144 did for their keys.
2. **The section names every fact with its accession number**, so a user finds it in the filing.
3. **The section also names the facts that do not count, each with a reason.** A user who disagrees with a
   rule sees what the rule left out.
4. **The formula and the reason of a rule are texts in `files.sql`.** STA-1008 adds the texts, and a
   test that fails if a rule of `xbrl` for these lines has no text.
5. **The export recalculates each value from its facts.** If one differs, the release stops. The release also
   stops if an entry names one fact twice or no fact, or if a value has two entries.
6. **A value whose facts gold cannot name has no entry.** Gold never shows an uncertain origin.

## Options Considered

| Option | Files per release | Effect |
| ------ | ----------------- | ------ |
| **A key in the company file (chosen)** | About 15,300 | One request gives the values and their facts |
| One more file per company | About 30,600 | Above the limit of Cloudflare Pages |
| Schema version 5 | About 15,300 | The frontend must read version 5 before gold writes it. The new key breaks no reader, so the step has no use |

## Consequences

- A row of `facts` takes about 110 bytes of JSON, and an entry of `values` about 190 bytes. `statement_lines`
  holds about 587,000 values of the two lines, from 668,000 standardized facts. With the facts that are left
  out, the estimate is 1 million rows of `facts`. So the files grow by an estimate of 0.22 GB in total, from
  0.45 GB, before compression. A company with 13 years and 52 quarters gets about 40 KB more.
- A new line needs its concept in `mirror_standardized_facts.sql`, its elements in `refresh_mirror.sql`, its
  left-out facts in `line_facts.sql`, and the texts of its rules in `files.sql`.
- When STA-1008 writes the key, `as_of` must follow `as_is_facts` too, because the files then show amounts of
  that dataset.

## Open Questions

- The size is an estimate. The first release with the key gives the measured size.

## Sources

- [ADR 0132](0132-share-classes-in-company-file-version-3.md) and
  [ADR 0144](0144-one-concept-per-filed-share-count.md): the optional keys.
- [ADR 0167](0167-filed-amounts-from-the-as-is-facts.md): the source of the amounts.
- The bytes: one row and one entry of the JSON text that the draft of STA-1008 writes, on 2026-12-24. The count: `statement_lines` in
  development on the same day.
- [ADR 0106](0106-gold-in-bigquery-served-as-static-files.md): the limit of Cloudflare Pages.

## Amendment 1: Seven Lines of the Income Statement

Date: 2026-12-25. Decided by the agent of STA-1077
([STA-1077](https://linear.app/state-machine/issue/STA-1077), accessed 2026-12-25). The project owner approved
the lines in the chat.

### Reason

The first charts of a company also show the revenue, the cost of revenue, the gross profit, the research and
development expense, the operating income, the pretax income, and the net income. A user must be able to
check these values too.

### Decision

1. **The section covers these seven lines.** The four parts of a new line in "Consequences" hold for them.
2. **A gross profit that gold derives names the facts of both lines.** Each source in `statement_lines` holds
   its `concept` and says whether it is one of two year-to-date values. So the number of the sources has no
   meaning, and another derived line can use the same form.
3. **One reason covers each left-out element of these lines: `other_element_counts`.** The text of the rule
   says why the counted element wins. A reason per element would need a list of pairs of elements, and gold cannot
   prove from the amounts that one element is a part of another. `schema_version` stays 4,
   because the frontend shows a general text for a reason that it does not know.
4. **`mirror_filed_amounts` holds only the elements that can give a value of these lines.** An element that only
   stops a value never stands next to a counted part with an amount other than zero, because it stops
   the part.
5. **The rare roll-ups stay without provenance**: a net income from the comprehensive income, and the roll-ups
   of a bank. They give 3,248 and about 2,450 standardized facts, out of about 3.2 million of the seven lines.

### Consequences

- The amounts of the new elements reach the rows of old units only through one run in the mode `full`. Before that
  run, almost all values of the seven lines have no provenance, and no value is wrong.
- The frontend shows a general text for `other_element_counts` until it has its own text for the reason.
- The tables and the company files grow. The seven lines add about 3.2 million standardized facts. At the ratio
  of the estimate above, the files grow by about 1 GB in total, before compression. The run in the mode `full` gives the measured size and the daily bill
  ([STA-1079](https://linear.app/state-machine/issue/STA-1079), accessed 2026-12-25).

### Sources

- The counts: `standardized_facts` in development, read on 2026-12-24.

## Amendment 2: Six Lines of the Balance Sheet, the Share Repurchases, and the Dividends

Date: 2026-12-25. Decided by the agent of STA-1078
([STA-1078](https://linear.app/state-machine/issue/STA-1078), accessed 2026-12-25). The project owner approved
the lines in the chat.

### Reason

The main charts of the site show these eight lines. A user must be able to check each of their values against the
filings, as for the income statement.

### Decision

1. **The section covers 17 lines.** It adds the cash, the short-term investments, the assets, the liabilities, the
   equity, the long-term debt, the share repurchases, and the dividends. The decisions of Amendment 1 hold for them.
2. **`files.sql` explains version 2 and version 3 of the rules of the share repurchases.** Silver holds 105,865 values
   of version 2 and 4,026 of version 3, and only a replay of silver replaces the older ones. The two versions differ
   in the filings that they accept, not in the calculation. If silver holds no value of version 2, remove its texts.
3. **Values from the rare rules stay without provenance**: the roll-ups `assets`, `liabilities`, and `equity`, and
   the sums of the segments. They give 1,466 of about 1.7 million standardized facts of the eight lines.

### Consequences

- The amounts of the new elements reach the rows of old units only through one run in the mode `full`. Before that
  run, almost all values of the eight lines have no provenance, and no value is wrong.
- At the ratio of Amendment 1, the 1.7 million standardized facts add about 0.5 GB to the files, before compression.

### Sources

- The counts: `mirror_standardized_facts` in development, read on 2026-12-25.

## Amendment 3: An Entry Without a Fact

Date: 2026-12-25. Decided by the agent of STA-850
([STA-850](https://linear.app/state-machine/issue/STA-850), accessed 2026-12-25).

### Reason

The capital expenditures are 0 if the complete cash flow statement of a filing names no purchase of property and
equipment ([ADR 0177](0177-capital-expenditures-from-the-filed-sums.md)). No filed fact stands behind this 0.
Decision 5 stops the release at an entry without a fact.

### Decision

1. **A value of 0 with the rule `us-gaap/none-reported/capital-expenditures@1` has an entry without a fact.** This
   limits decision 5. Each other entry without a fact still stops the release.
2. The rule has the formula "None reported". The frontend shows it in place of a list of facts.
3. **`schema_version` stays 4.** The JSON Schema already allows the three empty lists, and the parser of the frontend
   reads them. A frontend without
   [frontend#872](https://github.com/ironcapitaleu/frontend/pull/872) (accessed 2026-12-25) shows the heading of the
   facts with no fact below it. The value, the rule, and the reason are still correct there, so gold does not wait for
   that change.

### Options

| Option | What a user sees at the 0 |
| ------ | ------------------------- |
| **An entry without a fact (chosen)** | "None reported" and the reason |
| No entry, as decision 6 says for an uncertain origin | "The origin is not known", which is false |
| The other lines of the statement in `left_out`, such as purchased intangible assets | A short list of lines that do not count. It is incomplete, because gold has the amounts of only some elements |

### Consequences

- A reader of `provenance` must accept an entry whose `add`, `subtract`, and `left_out` are empty.

### Sources

- The frontend, read on 2026-12-25 on `main` at `b6700f2`: `src/lib/company/parseCompanyFile.ts` accepts an empty list,
  and `src/components/company/ValueFactsSheet.tsx` shows the heading "Facts that count" for each line.

## Amendment 4: The Debt, the Interest Expense, and the Stock-Based Compensation

Date: 2026-12-27. Decided by the agent of STA-1143
([STA-1143](https://linear.app/state-machine/issue/STA-1143), accessed 2026-12-27). The project owner approved
the lines in the chat.

### Reason

The charts of the capital structure and of the shareholder returns show these lines. A user must be able to check each
of their values against the filings.

### Decision

1. **The section covers 26 lines.** It adds the interest expense, the stock-based compensation, the long-term debt with
   its current part, and the six amounts of the debt maturities. The decisions of Amendment 1 hold for them.
2. **The text of the long-term debt with its current part names finance leases.** Two elements can give the line under
   one rule, and only one of them can hold finance leases. The entry names the element, so a user sees which one counts.

### Consequences

- The amounts of the new elements reach the rows of old units only through one run in the mode `full`. Before that run,
  most values of the nine lines have no provenance, and no value is wrong.

## Amendment 5: The Values of the Segments

Date: 2026-12-27. Decided by the agent of STA-1144
([STA-1144](https://linear.app/state-machine/issue/STA-1144), accessed 2026-12-27). The project owner approved the
facts of the segments in the chat.

### Reason

The charts of the segments and the products show the revenue and the operating income of each member. A user must be
able to check each of these values against the filings. An entry of `values` cannot name them: it names a line of
`financials`, and its facts have no dimensions.

### Decision

1. **The section gets the optional table `segments`**, with one row per value of `segments`. The row holds the filed
   fact itself, with its axes and members as silver writes them.
2. **Only a value of an alias rule or a part rule with one fact gets a row.** Under both rules, silver copies the
   amount. A value that silver adds from two or more facts has no provenance.
3. **The export compares each row with the value of its segment.** If one differs, the release stops. The amount of the
   row is the amount of the segment, not a second read of the filed amount. The tests of `xbrl` in
   `xbrl/tests/it/segment_candidate.rs` guard the copy.
4. **`schema_version` stays 4.** The table is optional, and the frontend ignores a key that it does not know.

### Options

| Option | Result |
| ------ | ------ |
| **A table of its own with the fact in each row (chosen)** | No read of `as_is_facts`. 98.7 % of the segment values in the sample copy one fact |
| Positions in `facts`, as for a line | `facts` needs the dimensions of each row. Its readers take each fact as one of the whole company |
| The amounts with dimensions in `mirror_filed_amounts` | The other 1.3 % get facts too. `line_facts` and the daily `DELETE` then read a larger table each day |

### Consequences

- The table needs no run in the mode `full`, because the daily build reads each standardized fact.

### Sources

- The 98.7 %: 22,906 of 23,199 one-year values of the revenue and the operating income with dimensions have one input,
  with the same dimensions and the same period end. The other 293 have the rule `us-gaap/total/revenue@1`. Counted in 8
  files of `silver.standardized_facts` on 2026-12-27.
- The copy: 177 of these facts are also in 8 files of `silver.as_is_facts`. Each has the amount of the segment value.
- The frontend, read on 2026-12-27 on `dev` at `b45e62b`: `src/lib/company/parseCompanyFile.ts` reads only `rules`, `facts`, and
  `values` of the section.

## Amendment 6: The Counts of Shares

Date: 2026-12-27. Decided by the agent of STA-1145
([STA-1145](https://linear.app/state-machine/issue/STA-1145), accessed 2026-12-27). The project owner approved the
facts of the share counts in the chat.

### Reason

The charts of the shares show the counts of `shares`, which hold the later stock splits. A user must be able to check
them against the filings.

### Decision

1. **The section gets the optional table `shares`.** A row holds the filed fact and the product of the later splits. A
   reader multiplies the two and gets the count.
2. **Only a count from one fact has provenance.** The issued shares less the treasury shares have none.
3. **The export multiplies each fact of `shares` by its later splits and compares the product with the count.** If one
   differs, the release stops. It does not read the filed count a second time. The tests of `xbrl` guard the copy: a class
   in `xbrl/src/core/share_place.rs`, a plain total and the common stock in `xbrl/src/core/share_total.rs`.
4. **`schema_version` stays 4**, for the reason of Amendment 5.

### Options

| Option | Result |
| ------ | ------ |
| **The filed count and the later splits in each row (chosen)** | A reader repeats the calculation with one multiplication |
| Only the count of the chart | The number is not in the filing if a split came later |
| One row per split | Repeats the splits of `share_counts.splits`, and a reader must know which splits the filed count already holds |

### Consequences

- The elements reach the rows of old units only through one run in the mode `full`. Before that run, most counts have no
  provenance, and no count is wrong.

### Sources

- `gold.mirror_share_totals` in dev on 2026-12-27: 622,962 totals of the rule `us-gaap/alias/shares-outstanding@1` and
  145,043 of `core/share-total/common-stock@1` come from one fact each. The 14,455 totals of the issued shares less the
  treasury shares come from two.

## Amendment 7: The Counts of Shares as Filed

Date: 2026-12-27. Decided by the agent of STA-1147
([STA-1147](https://linear.app/state-machine/issue/STA-1147), accessed 2026-12-27). The project owner approved the
facts of the share counts in the chat.

### Reason

The charts of the shares also show the counts of `share_counts`, which are as filed. A user must be able to check them
against the filings.

### Decision

1. **The section gets the optional list `share_counts`.** It names only the filing and the element of each count
   with a known element, because `share_counts` already holds the filed value. It groups the counts by element.
2. **The export compares the periods.** If an entry names a period without a count, or two entries name one period, the
   release stops. It does not read the filed count a second time.
3. **`schema_version` stays 4**, for the reason of Amendment 5.

### Options

| Option | Result |
| ------ | ------ |
| **The filing and the element per count, grouped (chosen)** | No value twice. A count adds about 45 bytes, so the files grow by about 0.1 GB in total, before compression. This is an estimate |
| One row per count with the full fact, as for `segments` | Repeats the value, the dates, and the element of each of the 2.4 million counts |
| New columns in `share_counts.counts` | The company page loads them with each visit, but reads them only on a click. The build of the site moves only `provenance` out of the company file |
| A fixed element per concept in SQL | Needs no run in the mode `full`, because each concept has one alias today. It names a wrong element as soon as a concept gets a second alias |

### Consequences

- The elements reach the rows of old units only through one run in the mode `full`. Before that run, most counts have no
  provenance, and no count is wrong.

### Sources

- `gold.mirror_share_counts` in dev on 2026-12-27: each count has an alias rule, `core/share-total/class@3`, or
  `core/share-total/component@1`. Each of these rules copies one fact.
- `gold.share_counts` in dev holds 2,393,288 counts on 2026-12-26.
- `scripts/gold-files/factsFiles.mjs` of `ironcapitaleu/frontend` at commit `b45e62b` moves `provenance` into a facts
  file per group of companies, which the page loads on a click
  ([factsFiles.mjs](https://github.com/ironcapitaleu/frontend/blob/b45e62b/scripts/gold-files/factsFiles.mjs), accessed
  2026-12-27).
- `gold.share_counts` in dev on 2026-12-27: no count of a balance has a `period_start`, so the comparison of the periods
  finds each balance.

## Amendment 8: The Net Revenue of a Broker-Dealer

Date: 2027-01-02. Decided by the agent of
[STA-880](https://linear.app/state-machine/issue/STA-880), accessed 2027-01-02. Reason:
[ADR 0151](0151-statement-lines-per-template.md), Amendment 8, makes `NetRevenue` the revenue of a broker-dealer.

For a broker-dealer, the section covers `NetRevenue`. It has no entry for `Revenue`, `CostOfRevenue`, `GrossProfit`, and
`OperatingIncome`, because the file does not hold these lines. The entries of its segments stay.

## Amendment 9: No Gross Profit for a Utility, an Oil and Gas Company, and a Health Plan

Date: 2027-01-02. Decided by the agent of
[STA-1121](https://linear.app/state-machine/issue/STA-1121), accessed 2027-01-02. Reason:
[ADR 0154](0154-gold-publishes-the-lines-of-a-template.md), Amendment 3, leaves `GrossProfit` out of the file of these companies.

For these companies, the section has no entry for `GrossProfit`. The new lines of the three templates get no entry either.
