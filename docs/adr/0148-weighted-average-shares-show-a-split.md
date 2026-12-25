# ADR 0148: The Weighted Average Shares Show a Split

| Field | Value |
| ----- | ----- |
| Date | 2026-12-23 |
| Decided by | The project lead chose the weighted average shares over the other options. The agent of STA-912 decided the details |
| Ticket | [STA-912](https://linear.app/state-machine/issue/STA-912), accessed 2026-12-23 |

## Context

Gold finds a stock split if two filings give a share count for the same date, and the counts differ
by a split ratio. [ADR 0145](0145-splits-without-a-filed-total.md) holds the two rules: one for
totals and one for classes. Its Amendment 1 counts 12 real splits that both rules miss once the sum
over the classes is gone. "Measurements" names the 12 companies. For these companies, the shares and the earnings per share before the
split stay unadjusted.

A company divides its earnings by the weighted average shares of the period. After a split, US GAAP
makes the company restate that number for each past period it shows. So two filings give the average
of the same past period, and the later value is the earlier one times the split ratio.

## Assumptions

- A company restates the average of a past period by a split ratio only after a split or a stock
  dividend. If a review finds restatements of another cause within 0.5% of a split ratio, the
  decision is open again.

## Decision

1. **Silver holds the weighted average shares** as two standard concepts, `WeightedAverageSharesBasic`
   and `WeightedAverageSharesDiluted`. Only a value without dimensions counts.
2. **Gold gets a third rule for splits.** It compares the basic average of one period, with the same
   start and the same end, in two filings.
3. **Gold uses the basic average only.** The diluted average of a past period can change without a
   split, because the company counts other securities as shares.
4. **The third rule adds to the two rules of ADR 0145.** It replaces none of them. One split counts
   once.
5. **A value in a wrong scale shows no split**, as for the two other rules.

## Amendment 1: The Earnings per Share Confirm the Split

Date: 2026-12-23. Decided by: the agent of [STA-912](https://linear.app/state-machine/issue/STA-912),
accessed 2026-12-23. Reason: a test of the rule on every company shows which check stops a value in a
wrong scale.

1. **The basic earnings per share must confirm the ratio.** This says how item 5 of the decision
   works. After a split, the earnings per share of the same period change by the inverse of the ratio.
   A pair without two earnings values other than zero shows no split.
2. **A pair counts only if its two filings enclose no counted split.** The totals and the classes come
   first. So one split counts once, also when each later filing restates another period.
3. **A total of another ratio wins if it encloses the split of an average.** The totals can show 1 for
   50 over two splits, and an average the first of the two, 1 for 10. The total holds both, so the
   average does not count. A total holds the split if its ratio is larger and in the same direction.
   Four companies have such a total. If two filings in a row show different ratios, both count. This
   is so at 15 companies. Read by hand, 11 of them made two splits, such as Jiuzi Holdings and SU
   Group. TransCode Therapeutics and Stablecoin Development made one, and gold counts it twice. At
   PURE Bioscience and Bridgeway National, a later filing gives the totals from before the split, so
   gold shows a split and its reverse. This is correct for Bridgeway National, whose averages also go
   back. It is wrong for PURE Bioscience, whose later filing repeats one old total.
4. **Two ratios that differ by less than 3% are one split.** One company shows 1 for 95 in its totals
   and 1 for 97 in its averages.
5. **Two splits of one ratio in two neighboring filings count once.** The averages can show a split in
   the latest filing that the totals compare with. Read by hand, this is one split in each of the 10
   companies that show it: the filing restates its averages and leaves the past totals.
6. **An average less than nine months before a total of the same ratio shows the same split.** This is
   the limit that `split_events` uses for two totals. Three companies, such as Alaska Air Group,
   restate their past totals two or more filings after their averages. MARA Holdings shows the ratio
   again after 18 months, and both splits count. No company lies between 8 and 17 months. No limit
   applies if the total comes first, or between two averages. Up to a distance of 18 months, the test
   found no split that counts twice in these two orders.

The test used the averages and the basic earnings per share of 13,987 companies, and the 3,982 splits
of gold on 2026-12-23:

- The rule adds 578 splits of 510 companies: 396 reverse splits and 182 forward splits.
- The test drops amendments, as gold does. `gold.mirror_filings` names them, because the bulk file
  gives some of them the form of the original filing. In a sample of 1 in 40 companies, these are
  79 of 461 amendments.
- For 93 of the 578, the totals or the classes show the same split in a later filing. The rule moves
  these splits to the earlier filing.
- The earnings contradict 100 other changes that look like new splits. Agenus is one: its
  average changes by 50:1 on paper, while its loss per share grows by a factor of 20. The company
  made a reverse split of 1:20, and its older values are in thousands.
- The scale check of the two other rules does not stop such a value. It drops only a value 500 times
  above or below the median.
- Berkshire Hathaway shows no split.

Rejected: a pair without earnings counts too. It finds more splits, but nothing then separates a
split from a wrong scale, and one false split changes every older value of the company.

Source: the file `companyfacts.zip` of the SEC
([EDGAR Application Programming Interfaces](https://www.sec.gov/search-filings/edgar-application-programming-interfaces),
accessed 2026-12-23), and `gold.split_events` and `gold.mirror_filings` in dev, on 2026-12-23.

## Amendment 2: One Filing Can Show Two Ratios

Date: 2026-12-23. Decided by: the agent of [STA-979](https://linear.app/state-machine/issue/STA-979),
accessed 2026-12-23. Reason: two periods of one filing can show different ratios, and gold had no
order between them. So the ratio of a split changed from one build to the next.

**The period with the latest earlier filing counts, then the shortest one, then the latest one.**
The pair with the latest earlier filing spans the shortest time, so it holds the fewest other splits.
Fewer changes of the share count fall into a short period, so its average is more exact. Gold measures
the length in quarters, so a leap day makes no difference.

On 2026-12-23, 7 filings in dev showed two ratios. Gold takes the split of 3 of them from an average:

| CIK | Filed | Quarter | Longer period |
| --- | ----- | ------- | ------------- |
| 1208261 | 2013-11-19 | 1:30 | 1:15 |
| 1585608 | 2025-11-14 | 1:25 | 1:31 |
| 1817004 | 2025-08-14 | 50:1 | 54:1 |

Rejected: the change that is closest to its split ratio counts. It gives 1:15 for CIK 1208261. The
loss per share of the longer period grows by 30 there, which supports 1:30. No one has compared the
three splits with an announcement of the company. The average of CIK 1817004 grows by about 100
million shares, so it is probably no split.

Source: `gold.mirror_average_shares` and `gold.split_events` in dev, on 2026-12-23.

## Amendment 3: The Net Income Must Stay the Same

Date: 2026-12-23. Decided by: the agent of [STA-979](https://linear.app/state-machine/issue/STA-979),
accessed 2026-12-23. Reason: after a merger, the averages and the earnings per share of a past period
can change like in a split.

After a merger, a filing can show the past of the other company. BigBear.ai shows 11,662,811 shares
for a quarter of 2021 in one filing and 105,000,000 in the next one. That is 9:1, and the earnings per
share confirm it. But the loss belongs to another company. This is the other cause that "Assumptions"
names. The decision stays, with this check.

**A pair shows a split only if the net income of the period is the same in both filings, within 10%
of the larger value.** The sign does not count. The net income or the net income of the parent is
enough. If the filings share neither in one currency, the pair stays.

A test ran the new `split_events` on the averages of dev, with the net income from the bulk file.
It took all incomes as one currency, so the numbers can differ after a full run:

- 30 of the 526 splits from averages drop out. 3 more move to a later filing.
- For 26 of the 30, the company reported a completed acquisition (item 2.01 of Form 8-K) between the
  two filings. BigBear.ai, Spruce Power, and Hagerty are among them.
- The other 4 are Phoenix Companies, Quantum X Labs, LakeShore Biopharma, and Newpoint Financial.
  LakeShore is a foreign company and files no Form 8-K. No one has compared LakeShore and Newpoint
  with an announcement of the company.
- 3 of the 30 are probably real splits, and gold misses them now: Phoenix Companies, Quantum X Labs,
  and Dolphin Entertainment, which is one of the 26. They changed the net income of the period too.
- No limit separates all splits from all mergers. The three probable splits change the income by 31%
  (Quantum X Labs), 54% (Dolphin Entertainment), and 75% (Phoenix Companies) of the larger value. The
  merger of Immune Pharmaceuticals changes it by only 11.5%. Armata (9.9%) keeps its split. ShiftPixy
  (11.0%) gets its split in a later filing. 10% is a round number below 11.5%.

Rejected: an exact match of the income. It drops the splits of companies with a small correction.

Sources: `gold.mirror_average_shares` and `gold.split_events` in dev, on 2026-12-23, the file
`companyfacts.zip` of the SEC, and its submissions API
([EDGAR Application Programming Interfaces](https://www.sec.gov/search-filings/edgar-application-programming-interfaces),
accessed 2026-12-23).

## Amendment 4: Two Periods Replace Missing Earnings

Date: 2026-12-23. Decided by: the agent of [STA-979](https://linear.app/state-machine/issue/STA-979),
accessed 2026-12-23. Reason: some companies file no basic earnings per share for a past period, and
gold missed their splits. Global Brokerage is one. Its averages show 1 for 10 for two periods of the
filing of 2015-11-06.

**If one of the two filings gives no basic earnings per share, two or more periods of the later filing
must confirm the split. Each must show the same split ratio and the same net income.** If the earnings
of one period contradict the ratio or are zero, the filing confirms no split of that ratio. If only
one filing gives a value for a period, the earnings of that period count as missing, even if the value
is zero. This changes item 1 of Amendment 1 for missing earnings only.

Amendment 1 rejects a pair without earnings, because nothing then separates a split from a wrong
scale. The bulk file shows how often two periods with the same net income are wrong. There, 4,650
filings show one ratio for two or more periods and also give the earnings. The earnings contradict 51
of them, which is 1.1%. With one period or more, it is 164 of 8,167, which is 2.0%.

The test of the new `split_events` on the averages of dev:

- 17 splits are new, such as 1 for 10 at Global Brokerage.
- For 12 of the 17, the company also filed the ratio or reported a change between the two filings. The
  change is in its charter (item 5.03 of Form 8-K) or in the rights of its shareholders (item 3.03).
- The other 5 have no such report: Endurance Exploration, Emeren, Auscrete, Kinder Morgan Canada, and
  Huachen AI Parking. No one has compared them with an announcement of the company.
- 6 splits move to an earlier filing. For these 6, the totals or the classes show the same ratio in a
  later filing, so they confirm the rule.

**Gold cannot find the split of Cloudastructure from its averages.** Two of its filings of 2026 show
two ratios, 1:32 and 1:36, and the totals gave 1:30. So the averages do not tell the ratio.

Rejected: one period is enough. It is wrong about twice as often.

Sources: as in Amendment 3.

## Amendment 5: The First Filing with the New Shares Gets the Split

Date: 2026-12-23. Decided by: the agent of [STA-979](https://linear.app/state-machine/issue/STA-979),
accessed 2026-12-23. Reason: gold gave the split of Zillow Group to the filing of 2016-05-04. The filing
of 2015-11-05 already has the new shares, so gold divided its earnings per share by 3 once more.

**If a filing between the two filings of a split already has the new shares, it gets the split.** Two
facts must show it:

1. A filing from the split on repeats one of its averages within 1%.
2. The average of its newest period lies closer to the new shares than to the old ones, on a log scale.

The rule applies to each split, also to one from the totals or the classes. A recent split stays on the
later filing until a filing repeats the average. For Zillow Group, that was the filing of 2016-11-02.

The window of a split starts the day after its earlier filing and ends on the day of its later filing.
**Two splits of one ratio are one split if the date of one lies in the window of the other.** Two splits would show the ratio twice over. The earlier date counts. This rule has no limit in months. It comes after the limit of
nine months of Amendment 1, item 6, and that limit stays. So
[STA-907](https://linear.app/state-machine/issue/STA-907), accessed 2026-12-23, is real: gold counted a
split twice if a company restated two dates nine or more months apart.

The test of the new `split_events` on the averages of dev:

| Result | Splits |
| ------ | ------ |
| All splits before | 4,389 |
| Moved to an earlier filing, such as Zillow Group | 71 |
| Merged with an older split, such as Aflac (2018), Palo Alto Networks (2022), and GameStop (2022) | 51 |
| All splits after | 4,338 |

| Option | Result |
| ------ | ------ |
| **A (chosen): an average that a later filing repeats, and its size** | Uses data that gold has. Covers each company with averages |
| B: the split ratio that the company files, in a new field of silver | An earlier filing states the ratio for 158 splits. In 98 of them, that filing still has the old shares, because the company announces the split. In 54, it has the new shares |
| C: only an average that a later filing repeats | Moves 54 more splits to a filing with the old size. Some companies copy an old average, such as Ostin Technology |
| D: only the size | A sale of new shares looks like a split |
| E: merge two splits of one ratio less than nine months apart | Drops a real second split, and misses 5 splits that count twice |

Pairs of splits of one ratio that lie 9 to 12 months apart fall from 65 to 16. No one has checked
the 16. Some can be real, and others can still be one split.

The counts of options B and C come from the bulk file of the SEC, compared with the splits of the test.

Sources: as in Amendment 3.

## Amendment 6: One Filing Can Show Two Ratios in Its Totals

Date: 2026-12-24. Decided by: the agent of [STA-1000](https://linear.app/state-machine/issue/STA-1000),
accessed 2026-12-24. Reason: Amendment 2 orders the ratios of the averages only. If two dates of a
filing gave two ratios in the totals or the classes, both counted, and gold multiplied them.

**One of the two ratios counts, unless one date shows both.**

1. If one earlier filing gives a ratio and its reverse, the two do not count.
2. The date with the latest earlier filing counts, as in Amendment 2.
3. With the same earlier filing, a ratio that holds a split of that filing does not count.
4. Of the other ratios, the one that more dates show counts, then the smallest change.

On 2026-12-24, nine filings in dev had two or more ratios. None of them shows two new splits:

| CIK | Filed | Counts | Does not count | Cause of the other ratio |
| --- | ----- | ------ | -------------- | ------------------------ |
| 1210708 | 2019-08-14 | 1:10 | 1:8 | The total of 2018-06-30 is 4,019,000. The next filing corrects it to 3,203,000 |
| 1381074 | 2025-10-29 | 1:20 | 1:100 | It holds the split of 1:5 that the earlier filing shows for another date |
| 1546679 | 2014-08-18 | none | 1:7 and 7:1 | The filing swaps the values of 2013-07-24 and 2013-07-25 |
| 1601485 | 2023-08-14 | 1:94 | 1:95, 1:96, 1:97 | One change with four roundings |
| 1716947 | 2022-11-14 | 1:20 | 1:78 | The total of 2021-06-30 is 310,963. That is 1:20 of the count of 2021-03-31, not of 2021-06-30 |
| 1824293 | 2024-08-14 | 1:13 | 1:91 | It holds the older split of 1:7 |
| 1843165 | 2024-04-01 | 1:40 | 1:60 | The count of a class does not fit the total. The averages show 1:40 |
| 1847986 | 2026-11-13 | 1:8 | 1:80 | It holds the older split of 1:10 |
| 1860657 | 2024-11-14 | 1:30 | 2:3 | The total of 2024-03-31 does not fit the total of 2023-12-31 |

The rule removes 12 of the 4,340 rows of `split_events`, all of them in these nine filings. No row is
new.

| Option | Result |
| ------ | ------ |
| **A (chosen): the latest earlier filing, no ratio that holds its split, then the number of dates, then the smallest change** | Fits the filed values of all nine filings |
| B: the latest earlier filing, then a total before the classes, then the latest date | Takes 1:100 for CIK 1381074, whose averages show 1:20 |
| C: the only ratio of each filing, also if one date shows two | Drops a real split that the date shows |

The rule does not cover these cases:

- CIK 1601485 made no split of 1:94. After a merger, the filing shows the past of the other company:
  the net loss of the first half of 2022 falls from 23.4 to 14.4 million USD. The net
  income check of Amendment 3 stops this for the averages only.
- The ratio that does not count can hold an older split. If no other filing shows that split, gold
  misses it.
- Rule 3 reads only the splits of the filing that the ratio compares with. If an older filing shows
  the split, and more dates show the ratio that holds it, gold applies that split twice.
- At 57 companies, a filing shows a split, and the next comparison shows its reverse. The two cancel
  each other out, except for the filings between them. No one has read them.

Source: `gold.split_events`, `gold.mirror_share_totals`, `gold.mirror_share_counts`, and
`gold.mirror_average_shares` in dev, on 2026-12-24.

## Amendment 7: A Split and Its Reverse Need the Newest Total

Date: 2026-12-24. Decided by: the agent of [STA-1011](https://linear.app/state-machine/issue/STA-1011),
accessed 2026-12-24. Reason: at 86 companies, `split_events` holds 94 pairs of neighboring events that
cancel each other, such as 1:10 and then 10:1. The filed totals, classes, and averages of all 94 pairs
show three causes and a rest:

| Cause | Example |
| ----- | ------- |
| One filing gives a wrong total for an old date, and the next one corrects it | Carrols Restaurant Group: 51,049,377, then 5,104,937, then 51,049,377 for 2019-12-29 |
| The company made the split, and a later filing gives an old total from before it | Western Asset Mortgage Capital: 60,380,105 for 2022-06-30, after the split of 1:10 |
| One filing gives all its totals wrong, the newest one too | iSign Solutions: 576,000 between two filings with 5,760,000 and 5,762,000 |
| Both changes fit the newest totals | Fuse Enterprises: 5:1 in 2017 and 1:5 in 2024 |

**A ratio and its reverse within three years count only if the newest total moves with them.**

1. The newest total of a filing is the total of its latest date. Gold compares it with the newest total
   of the earlier filing. On a log scale, the change must lie closer to the ratio than to no change.
2. A newest total can be wrong in one filing. Gold skips it if three facts hold. The totals before and
   after it differ by less than 10%. It differs from the total before it by a factor of 1.4 or more.
   The total after the next one does not lie closer to it than to the total before it. Without the
   third fact, gold also skips the first total after a split if the next filing gives the old total
   again. The split then moves to a later filing or counts twice.
3. If there are no two totals to compare, the ratio counts.
4. The rule covers the events of the totals and the classes. It does not cover the averages.

In dev, the rule removes 107 of the 4,328 rows of `split_events`, and 3 rows are new. The changes lie at
64 companies. Of the 94 pairs, 41 lose both events, 30 lose one, and 23 stay.

| Option | Result |
| ------ | ------ |
| **A (chosen): the newest total, for a ratio with a reverse within three years** | Removes 107 rows |
| B: the newest total, for each ratio | 337 more ratios fail. Many are real: the company also sold shares near the split |
| C: drop each pair | Drops real splits, such as 1:10 at Western Asset Mortgage Capital |
| D: the median of the newest totals of three filings | Drops real splits, such as 1:6 at Rezolute in 2014 |
| E: no limit of three years | Drops 1:5 at Freight Technologies in 2026, because of a wrong 5:1 in 2022 |

**The totals and the classes get no check of the net income.** At 120 events, each shared period has
another net income than in the earlier filing, by more than 10%. At 88 of them, the newest total moves
with the ratio, so a check would drop many real splits. The check would not repair Elicio Therapeutics
(CIK 1601485) either. The ratio of 1:94 there holds a reverse split and the exchange of shares in the
merger. Without the event, the counts from before the merger stay on the old basis.

The rule does not cover these cases:

- Verity (CIK 1418115) keeps a wrong 10:1, because the newest total of that filing is wrong by a
  factor of ten. The wrong 1:10 before it is gone, so the two no longer cancel each other.
- Cyber Apps World (CIK 1230524) and 1847 Holdings (CIK 1599407) each get a wrong event from their
  averages. The wrong pair of the totals had hidden it.
- Snap Online Marketing (CIK 1567771) has no totals near the pair. At PURE Bioscience, one of the two
  events comes from the averages. Both wrong pairs stay.
- If a company makes a split and its reverse with one filing between them, that filing looks wrong, so
  gold drops both.
- If a company sells many shares near a real split, and a wrong reverse follows, gold can drop the
  split. The sale hides the split in the newest total.
- If a wrong filing follows a real split, and the split shows again within nine months, the two ratios
  can cancel each other.
- If the latest filing for a date gives a wrong total, that date keeps it. `shares` drops a total that
  is too low, but not one that is too high. At the 64 companies, the dates with more than 1.4 times the
  shares of both neighboring dates fall from 47 to 29. Seven of the 29 are new: their own value stays
  the same, and the rule corrects the dates next to them. At Concierge Technologies (CIK 1005101), the
  latest filing counts 2015-06-30 on the basis from before the split.
  [STA-970](https://linear.app/state-machine/issue/STA-970), accessed 2026-12-24, holds this cause.

Source: as in Amendment 6.

## Amendment 8: A Reverse Split Can Have Any Ratio

Date: 2026-12-25. Decided by: the agent of [STA-973](https://linear.app/state-machine/issue/STA-973),
accessed 2026-12-25. Reason: the list of split ratios holds whole numbers up to 100, and 3:2. Restated
averages with the same net income and fitting earnings show 1,634 changes at 512 companies that no split
covers. 943 of them, at 282 companies, have a ratio above 100. Lipocine rounds 1:17 to 1:16.91.

1. A pair of averages can show a reverse split of any ratio below 2:3. The net income and the earnings
   per share must be in both filings and confirm it.
2. A total of a date that both filings show must fall by the same ratio, within 3%. If there is no such
   date, a second period of the same two filings must show the ratio within 0.5%.
3. If only a second period confirms the ratio, the newest total must fall. Above 1:100, both filings
   must give a total instead, and its change does not count.
4. A split of the list, the totals, or the classes that overlaps the pair counts, and the pair does not.
5. The split keeps the ratio of the averages. Above 1:100 it is rounded to a whole number. If the
   totals or the classes show a split of the list within 13% of it, the two are one split. It takes the
   ratio of the list and the date of the earlier filing. The largest gap of a filed ratio is 11.5%, at
   Mustang Bio. Two real splits within 13%, such as 1:10 and 1:11 in neighboring filings, count once.

The list still holds for the totals, the classes, and a split that adds shares. This replaces the limit
of 100 for the averages only.

| Option | Result on gold | Verdict |
| ------ | -------------- | ------- |
| A limit of 3% around a whole number, two periods, up to 1:100 | About 26 companies. Misses 1:2.5 and 1:150 | Rejected |
| Any ratio, also for shares that grow | Adds Ally Financial, 310:1, and Clarivate, 132:1. These are listings and mergers, not splits | Rejected |
| Any ratio below 2:3, and it can displace a split of the list | At CERO Therapeutics, 1:1,552 of the merger displaces the real 1:100 | Rejected |
| Any ratio below 2:3, only where no other split overlaps | 282 new splits at 252 companies | Chosen |
| Above 1:100, the newest total must move with the ratio | Drops 47 of the 203 new splits that a script can match with their pair. 12 of the 47 have a filed ratio, and it confirms 8 of them, such as Delcath, 1:350 | Rejected |
| Round to the nearest whole number | Wrong for SOBR Safe, 1:33.26, and for United Community Bancorp, 1:1.52 | Rejected |

Measurement on 2026-12-25, with the query on `gold` in dev: 4,224 splits become 4,505. 282 rows
are new, and one of them is an old split at another date. 216 of the new
ones are above 1:100. One old split, 1:100 at HK Battery Technology, moves from 2015-04-07 to 2014-11-19. `data.sec.gov` gives a split ratio that the company files near the date for 65 of
the 282. For 49, that ratio agrees within 3%. For 2, two filed ratios multiply to it. The other 14 differ:

- At 3, the filed ratio is 7% to 12% larger: AquaBounty, 1:18.55 and 1:20, Mustang Bio, 1:13.45 and 1:15,
  and Steel Connect, 1:9.33 and 1:10.
- At 11, the filed ratio does not describe the split that the averages show:

| Company | Averages | Filed ratio, and the years of its filings | Finding |
| ------- | -------- | ----------------------------------------- | ------- |
| SAExploration | 1:135, 2016 | 1:20, 2018 to 2020 | Another split, years later |
| BrewBilt Manufacturing | 1:3,000, 2019 | 1:150, 2016 to 2017 | Another split, years earlier |
| Tonix | 1:31.6, 2022 | 1:10, 2019 to 2020 | Another split, years earlier |
| Talis | 1:14.79, 2023 | 1:1.43, 2021 | Another ratio, years earlier |
| VeriTeq | 1:10,065,294, 2016 | 1:30, 2014 | Another split, years earlier |
| CIK 1896425 | 1:19,982, 2026 | 1:100, 2026 | Not checked. It can hold two splits |
| Bio Green Med | 1:240, 2026 | 1:14.93, 2024 to 2025 | Not checked. It can hold two splits |
| CatchMark | 1:2.5, 2013 | 1:10, 2014 to 2015 | Not checked |
| Logiq | 1:9,999, 2014 | 1:1,000 and 1:100,000, 2015 to 2017 | Not checked |
| American Airlines | 1:2.68, 2014 | 1, 2015 | No split ratio. The averages change with the merger of 2013 |
| DZS | 1:3.56, 2017 | 1:5, 2017 to 2019 | The averages hold the split and the merger of 2016 |

Gold keeps all 11 rows. American Airlines and DZS show a limit of the rule. A merger can change the
shares and leave the net income of the past periods the same. Gold then counts it as a split. Each
of the two restated its past earnings per share by its ratio, so the per-share values need it. A share
count can still be wrong. At DZS, a count from between the merger and the split needs 1:5, so gold shows it 40% too
large. Without the row, it is 5 times too large.
At VeriTeq, 1:10,065,294 can hold several splits, and no one has checked it.
[STA-1080](https://linear.app/state-machine/issue/STA-1080), accessed 2026-12-25, checks the four rows
that say "Not checked", VeriTeq, and the two open splits below.

A second measurement compares `gold.shares` under the old and the new rule, on the same day. It counts
the steps between two dates where the count changes by more than 10 times. They fall from 1,572 to
1,494. 102 companies have fewer steps, and 38 have more.

A false split adds a step. So a script compared the 42 new splits of the 38 companies with the newest
total of each filing. It took the largest fall between two filings in a row near the split:

- At 9, the total falls by the ratio, within 20%.
- At 29, it falls by a factor from 2 up to the ratio. That agrees with a split and new shares after it,
  but it does not prove the ratio. At CIK 1559754, with 1:1,300, the total goes from 277,439,783 to 1,011,365, and
  then to 484,670,610.
- At 1, it falls by more than the ratio. CIK 1861622, 1:225, files a total of 225, which is the ratio and
  not a count. The next filing gives 1,629,861.
- At 3, it falls by less than 2. Condor Hospitality files the ratio, 1:6.5. The other two are open. At CIK
  1586495, 1:3.135, the average goes from 31,350,683 to 10,000,000, which looks like a merger. At CIK
  1447382, the ratio is 1:9,200.

A count after a very large ratio can round to 0. The rows with 0 shares rise from 100 at 6 companies to
245 at 19. The newest of them is of 2023-06-30.

Sirius XM and Microvast get no split. Both merged, and the later filings show another income or more
shares.

Sources: the measurement as in Amendment 3. The filed ratios:
`data.sec.gov/api/xbrl/companyconcept`, with the elements
`StockholdersEquityNoteStockSplitConversionRatio1` and `StockholdersEquityReverseStockSplit`, read on
2026-12-25.

## Options Considered

| Option | Found | Verdict |
| ------ | ----- | ------- |
| Weighted average shares | 12 of the 12 splits | Chosen |
| One class splits, and each other class stays exactly the same | 65 changes in the class counts. Many are scale errors or blank-check companies | Rejected |
| The split ratio that the company files | 42% of the splits with a filed total (ADR 0145, Amendment 1) | Rejected |
| No third rule | 0 of the 12 | Rejected |

## Measurements

**The 12 splits.** For each company, a script compared the basic average of the same period between
two filings that follow each other, on 2026-12-23. The values come from the JSON API
`data.sec.gov/api/xbrl/companyconcept`, which gives only facts without dimensions. Each ratio is
within 0.5%.

| CIK | Company | Ratio | First filing with the ratio |
| --- | ------- | ----- | --------------------------- |
| 940942 | Hub Group | 2:1 | 2024-02-27 |
| 1156375 | CME Group | 5:1 | 2012-08-08 |
| 1166691 | Comcast | 2:1 | 2017-04-27 |
| 1419945 | Teekay Tankers | 1:8 | 2020-04-15 |
| 1499912 | Global Brokerage | 1:10 | 2015-11-06 |
| 1560385 | Liberty Media | 3:1 | 2014-08-05 |
| 1570585 | Liberty Global | 2:1 | 2015-02-13 |
| 1617640 | Zillow Group | 3:1 | 2016-05-04 |
| 1643953 | Purple Innovation | 1:25 | 2026-08-11 |
| 1709628 | Cloudastructure | 1:32 | 2026-08-18 |
| 1801661 | Firy | 1:20 | 2023-08-08 |
| 1828937 | Finance of America | 1:10 | 2024-08-09 |

- The only other changes of the basic average within 0.5% of a split ratio are later filings of the
  same splits.
- Three of the companies also change the scale by 1,000. That is no split ratio, because the largest
  ratio is 100.
- The diluted average of Finance of America changes by 3:1 in the filing of 2023-11-09, without a
  split. This is the reason for item 3 of the decision.

**All companies in one year.** A query compared the basic average of the same period in the Notes
files of the third quarters of 2023 and 2024, for 4,480 companies, on 2026-12-23. 237 changes are
within 0.5% of a split ratio. Gold already had 216 of these splits. Of the 21 others:

- 15 are changes that gold has no split for, such as Walmart, 3:1 in 2024. No one has compared each
  of the other 14 with an announcement of the company.
- 2, Amphenol and Rigel, are splits that gold gives to a filing about half a year later.
- 2, Agenus and Lowell Farms, look like values in a wrong scale. This is the reason for item 5.
- 2 are companies outside gold.

## Consequences

- The two concepts need a new version of the transform and a full replay of silver.
- The rule sees a split only when a filing shows a period from before the split again, often one
  quarter or one year later. The two other rules can see it earlier.
- A company that files the average only per class gets no third rule. No one has measured how many
  companies that is.
- In a sample of 97 companies with a split in gold from the third quarter of 2024, 20 show no change
  of the average. No one has checked the cause. The third rule alone is not enough, so the two other
  rules stay.
- Silver holds the diluted average although no rule reads it. To add it later costs another full
  replay.

## Open Questions

- How many of the new splits of the third rule are real? A review of the splits after the full run
  of gold answers it.

## Sources

- The restatement after a split: SEC staff, Topic 4.D, which cites ASC 260-10-55-12
  ([Codification of Staff Accounting Bulletins, Topic 4](https://www.sec.gov/interps/account/sabcodet4.htm),
  accessed 2026-12-23).
- The 12 splits: ADR 0145, Amendment 1, gives the count. The list of the companies comes from the
  review by hand of its 49 lost splits, which STA-912 holds. Their averages: `data.sec.gov/api/xbrl/companyconcept`, with
  the CIK and the two elements `WeightedAverageNumberOfSharesOutstandingBasic` and
  `WeightedAverageNumberOfShareOutstandingBasicAndDiluted`, read on 2026-12-23.
- The 4,480 companies: `silver.as_is_facts_all_units` in dev with `source = 'notes'`, the unit keys
  `2023q3` and `2024q3`, and the same elements without dimensions, compared with `gold.split_events`,
  on 2026-12-23.
- The 97 companies: the companies of `gold.split_events` with a split filed in the third quarter of
  2024 that are also among the 4,480, on 2026-12-23.
- The 65 changes: `gold.mirror_share_counts` in dev, the places `class` of `SharesOutstanding` in two
  filings for one date, on 2026-12-23.
- The 42%: ADR 0145, Amendment 1.
