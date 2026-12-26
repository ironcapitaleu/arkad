# ADR 0184: Large Customers in the Company File, With 10 Dependent Companies at Most

| Field | Value |
| ----- | ----- |
| Date | 2026-12-26 |
| Decided by | The project lead chose what is public. The agent of STA-1093 chose the shape |
| Ticket | [STA-1093](https://linear.app/state-machine/issue/STA-1093), accessed 2026-12-26 |

## Context

`gold.customers` holds the shares of large customers, and the checked list links some names to listed companies.
The table can be read in two directions. Forward, it gives the customers of a company. Backward, it gives the
companies that depend on one customer, such as Walmart. No single report holds the backward list.

The company files are public. Anyone can download and copy each value in them. The project lead does not want
others to copy the collected data, and wants search engines to see the same facts as a visitor.

## Assumptions

- The backward list is worth more to a copier than the forward list, because each forward entry is in one report.
  If copies of the forward list do harm, the decision is open again.

## Decision

1. **The file of a company holds all its large customers.** The optional key `large_customers` has one entry per
   filed member and fiscal year.
2. **The backward direction holds 10 companies at most.** The optional key `dependent_companies` has the 10
   companies with the largest shares, and the count of all companies that gold finds. The real number can be
   higher, because a report can state a share without a tag.
3. **Only the latest annual report of an active company counts for the backward direction.**
4. **The keys ship while the bucket of the releases is public.** The project lead chose this on 2026-12-26 and knew
   that the bucket weakens the limit. Each forward entry comes from a public report.
5. **`schema_version` stays 4.** A reader that does not know the keys still reads the file.

## Options Considered

Measured on 2026-12-26 on four SEC Notes files, with the query of `gold.customers`. For Walmart, the table held 21
companies.

| Option | Companies in the file of Walmart | Copy risk |
| ------ | -------------------------------- | --------- |
| **A (chosen): all customers, 10 dependent companies, and the count** | At most 10 | The full backward list needs all company files |
| B: both directions in full | All | One file gives the full list |
| C: only the customers of a company | 0 | The same as A for the forward list |

- A shows the reader why the page is useful, and one company file does not give the full list.
- B gives away the list of a customer in one file.
- C drops the question "who depends on Walmart", which the ticket asks for.

## Consequences

- **The limit slows a copier and does not stop one.** Each forward entry has the `customer_cik`. A person who
  has all company files can build the full backward list. The page needs the CIK for its links. The bucket of the
  releases is public, and its archive `gold.tar.gz` holds all company files in one download.
- The page of a customer with more than 10 dependent companies shows a part, and must say so with the count.
- A company with a new annual report that no longer names the customer leaves the list.

## Open Questions

- Does the bucket of the releases stay public in the long run? The build of the site reads it without a sign-in
  today.
- Does the project offer the full backward list to registered users? That needs a path other than the public
  file.

## Sources

- `gold/sql/customers.sql` at commit `0e64777d`, on the SEC Notes files of November 2025, and of February, March,
  and August 2026, run in DuckDB on 2026-12-26.
- Two answers of the project lead in the chat of STA-1093 on 2026-12-26: what is public, and the public bucket.
