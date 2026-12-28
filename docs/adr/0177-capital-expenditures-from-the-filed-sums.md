# ADR 0177: Capital Expenditures Come From the Filed Sums, and Are Zero if None Are Reported

| Field | Value |
| ----- | ----- |
| Date | 2026-12-25 |
| Decided by | The product owner chose the zero in the free cash flow session. The agent of STA-850 chose the rest |
| Ticket | [STA-850](https://linear.app/state-machine/issue/STA-850), accessed 2026-12-25 |

## Context

Of 6,139 active companies, 3,008 have no trailing free cash flow. Most of them lack `CapitalExpenditures`.
[ADR 0176](0176-investing-sums-from-the-linkbase-of-the-filer.md) names the causes and picks the source: the
calculation linkbase of the filer, which says which lines add up to which total. It leaves open how a rule sorts
the lines, and when the value is 0.

A **filed sum** is a total of that linkbase with its lines. It is **proven** if the values of the lines give the
filed value of the total, within the rounding of the values.

The rules before this decision read lists of elements. No list can hold the elements that filers add themselves, and
a list cannot show that a statement has no purchase of property.

## Assumptions

- A filer shows each purchase of property as a line of its cash flow statement, or in an "other" line. A filing with
  a purchase in a note only shows that this is false.
- The name of an element says what its line holds. Filers build their own names from the words of US GAAP.
- The annual reports of one quarter stand for the other quarters.

## Decision

1. **If the present rules give no value, the filed sum of the investing cash flow gives it.** The sum must be proven.
   If the filing reports no investing cash flow, or 0, the sum of the whole cash flow statement takes its place.
2. **The words in the name of an element and the direction of its cash sort the line.** One list serves the elements
   of US GAAP and of the filer.
   The counted lines are purchases of property, plant, equipment, real estate, and software.
3. **The value is 0 if no line is counted and no line is unclear.** The rule has its own ID,
   `us-gaap/none-reported/capital-expenditures@1`, so a reader can tell "none reported" from a filed 0.
4. **An unclear line stops the zero.** Examples are "other investing activities", "purchase of assets", and a net
   line that is cash in. A purchase that any investing sum of the filing names stops it too, also if that sum proves
   nothing.
5. **A purchase of intangible assets does not count and does not stop the zero**, as in
   [ADR 0166](0166-sum-of-the-capital-expenditure-lines.md).
6. **Both values are of the weakest kinds.** A newer one gives way to an equal or higher value of another kind, as in
   [ADR 0161](0161-a-weaker-value-gives-way-to-a-filed-total.md). A fourth quarter still needs a year and nine
   months of one kind. The one exception: nine months with none reported fit every year, because they subtract
   nothing. A year with none reported does not fit nine months that have a value.

## Amendment 1: The Filed Sum Goes First

Date: 2026-12-26. Decided by the agent of [STA-850](https://linear.app/state-machine/issue/STA-850), accessed
2026-12-26. It answers the first open question and replaces decision 1, the filed sum in decision 6, and the option
"Replace the present rules". The zero keeps its place.

**Reason.** The full replay gave 4,657 of 6,139 active companies a trailing free cash flow, and 859 of the 1,000 with
the highest revenue. Two causes stay:

- **A filing can name its line another way than the next one.** The 10-K reports one element for the total, and the 10-Qs report
  lines that a rule adds up. The two values are of two kinds, so the fourth quarter stays empty, although both hold the same lines.
- **An element can hold something else than its name says.** American Electric Power files its purchases of power plants, 3,453
  million USD, as payments for productive assets. The alias gave that amount and left out the construction of 8,453 million
  (0000004904-26-000013). Williams has 5,424 million against 4,893 million in its cash flow statement
  (0000107263-26-000006). Starwood Property has a merger of 878 million as its capital expenditures of 2025
  (0001465128-26-000009).

**Decision.**

1. **If the filing proves a filed sum with a counted line, that sum gives the value.** It replaces a value of the other rules
   that differs from it, and a conflict. A higher value also gives way, even if a line of the statement is unclear.
2. **If another rule gives the same value, that value stays and is a confirmed value.** Its rule ID gets a kind that starts
   with `confirmed-`, such as `us-gaap/confirmed-total/capital-expenditures@1`. The schema of `candidates` stays as it is.
3. **Two confirmed values fit in a derived quarter, whatever their kinds.** A filed sum is a confirmed value.
   A value that is not confirmed still fits a value of its own kind, confirmed or not.
4. **Across filings, a confirmed value wins over a value that is not, unless a newer value is higher.**

**Options.** A program ran the pipeline on the Notes files of 2025-10 to 2026-11, and a script chose the values and the
quarters as silver and gold do. Measured on 2026-12-26. "With a value" counts a company that has a trailing free
cash flow in the release of 2026-12-26 or in the simulation:

| Option | Of the 1,000 with the highest revenue | Of all 6,139 | Companies that lose their value |
| ------ | ------------------------------------- | ------------ | ------------------------------- |
| The filed sum fills a gap | 886 | 4,799 | 0 |
| The filed sum replaces every value | 926 | 4,971 | 113 |
| The filed sum replaces or confirms, but a higher value stays next to an unclear line of cash out | 924 | 4,970 | 3 |
| **The filed sum replaces or confirms (chosen)** | 926 | 4,976 | 3 |

The first row is above the release, mainly because the release lacks the calculation files of October 2026. The second option loses
the companies that prove the sum in only some of their filings, such as Vistra and Crown Castle.
The third option keeps 60 values at 25 companies. In the four that were compared with the cash flow statement, the sum is right: Williams,
General Dynamics (1,161 million USD, not 1,651 million, 0000040533-26-000006), Cimpress (167.3 million, not 192.7 million,
0001262976-26-000027), and Charles Schwab in 2023 (700 million, not 804 million, 0000316709-26-000009). The unclear line there is mostly "other". The risk that stays:
a name that the words do not know can hide a purchase, and the value is then too low.

**Consequences.**

- The trailing free cash flow changes for 121 companies, 27 of them among the 1,000. In 104, the capital expenditures are higher, because
  the present rules missed a line.
- **A purchase of property next to a line named "capital expenditures" counts too.** Devon Energy has 3,914 million USD in
  place of 3,592 million (0001193125-26-056485), and CBRE has 756 million in place of 366 million, with its real estate
  projects (0001138118-26-000005). One list of words decides for every company.
- Three companies lose their trailing value: Cumberland Pharmaceuticals, Velocity Financial, and Ivanhoe Electric. One of their
  filings proves no sum, and its value is of another kind.
- A restatement to a lower value stays unseen if the newer filing proves no sum.
- `TRANSFORM_VERSION` goes to 42. The stored values change only after a full replay.

## Amendment 2: The Label Decides Where the Name Is General

Date: 2026-12-27. Decided by the agent of [STA-850](https://linear.app/state-machine/issue/STA-850), accessed
2026-12-27. It limits decision 2, and it changes the values of American Electric Power and Starwood in Amendment 1.

**Reason.** `PaymentsToAcquireProductiveAssets` and `PaymentsToAcquireOtherProductiveAssets` say only that the filer bought
something. Some filers use them for the purchase of a business, and Amendment 1 counts these lines:

| Filer | Label of the line | Million USD | Filing |
| ----- | ----------------- | ----------- | ------ |
| McDonald's | Purchases of restaurant businesses | 218 | 0000063908-26-000083 |
| Ironwood | Acquisition of VectivBio Holding AG, net of cash acquired | 1,026 | 0001558370-25-004072 |
| Core Scientific | Cash paid for asset acquisitions | 677 | 0001839341-26-000030 |
| Starwood Property | Net cash paid in merger | 878 | 0001465128-26-000009 |
| Eightco | Purchase of digital assets | 378 | 0001493152-26-016664 |

The place of the line in the statement does not separate them. CBRE, Delta, and Devon also have such a line next to a purchase
of property, and theirs is capital spending.

**Decision.**

1. **If a name counts only through the word `productiveasset`, the label of the filer sorts the line.** The line does not count if
   a label names a purchase of a business or of another asset, with a word such as `acquisition`, `business`, `merger`,
   `intangible`, or `digitalasset`.
2. **It still counts in three cases.** A label names a counted line, such as "Acquisition of property and equipment". Or no label
   names another purchase. Or the filing gives no label. A label
   with a general word, such as "Acquisition of productive assets", repeats the name of the element, so it names no other purchase.
3. **If no other line counts, the zero replaces the value of an element whose label names another purchase.** Without this, the alias keeps
   the amount that the label rules out.
4. **The labels come from the filing.** A Notes filing gives the label of its cash flow statement (`pre.tsv`). An instance filing
   gives each label of its label file but the documentation, because that file does not say which one the statement shows.

**Options.**

| Option | Result |
| ------ | ------ |
| **The label sorts a general name (chosen)** | Of 935 pairs of a company and a label, for the lines whose name counts only through a general word, 113 name another purchase, 604 name a counted line, 106 name both, and 112 name neither. The 106 are capital spending |
| Such a line counts only if it is the only counted line | Drops real spending of CBRE, Delta, Devon, JD.com, and Service Corporation |
| The label sorts every line | A name such as `PaymentsToAcquireRealEstate` already says what the filer bought. Not measured |
| Never count the general elements | Drops the 710 pairs that name a counted line |

**Consequences.**

Measured on 2026-12-27 with a program that ran the pipeline on the Notes files of 2025-10 to 2026-11:

- 264 of 58,264 values change, at 87 companies. The trailing free cash flow changes for 34 active companies. Two companies gain a
  value, and one loses it: OMNIQ, whose sum proves nothing without the line.
- **A purchase of whole plants or buildings does not count if the label calls it an acquisition.** American Electric Power has
  8,583 million USD in 2025, without the 3,453 million of "Acquisitions of Generation Facilities" (0000004904-26-000013). Norfolk
  Southern leaves out its purchase of a railway line (0001628280-25-046128). Brookdale and Sonida leave out purchases of senior
  homes. A filer that reports the same purchase under `PaymentsToAcquireRealEstate` still counts it, so two such companies can differ.
- "Capital acquisitions" and "Land acquisitions" do not count on a line with a general name. Names of companies end in the same
  words, such as "Highland Acquisition". No filer in these files uses such a label on a general name.
- A takeover also counts if the name of the company holds a counted word, such as "Acquisition of Acme Software".
- A takeover with a label that has none of the words still counts. So does one in a filing that proves no sum.
- If the 10-K names the takeover and the 10-Q does not, the derived fourth quarter is too low.
- **The two lanes can sort one line differently**, because the label file does not say which label the statement shows. Of
  210 lines in 205 filings, one differs: NextNav (0001554855-25-001955).
- The Notes lane reads `pre.tsv`, so a replay reads more.
- `TRANSFORM_VERSION` goes to 51. The stored values change only after a full replay.

## Amendment 3: A Line Without a Value Can Take One From the Filing

Date: 2026-12-27. Decided by the agent of [STA-850](https://linear.app/state-machine/issue/STA-850), accessed
2026-12-27. It widens the proof of decision 1.

**Reason.** Some filers tag a line of the cash flow statement only with a dimension, although the statement shows one amount per
member. The sum then lacks the line and proves nothing. Valero gives its capital expenditures per consolidated entity
(0001628280-26-011499), Freeport per segment (0000831259-26-000051), and CMS Energy per type of property (0000811156-26-000004).

Other filers give no value for the subtotal "investing cash flow from continuing operations", which is the only line of the investing
total. The lines of the subtotal then prove nothing. One is Trane Technologies (0001628280-26-005731).

**Decision.**

1. **If the values without dimensions give no result, each line without a value takes the sum of its members on one axis.** All lines
   use the same axis. The first axis that proves the sum counts.
2. **The filed total must then agree, as before.** Each member adds half a unit of its last place to the allowed difference. The
   total shows that the members are the whole line. The totals of the statement never
   take such a sum. So the lines of a subsidiary in a combined report prove nothing.
3. **A member is a fact with exactly one dimension.** Each member of a counted line is an input of the value.
4. **If the filed values give no result, a subtotal without a value can take the value of the investing total.** It must be the only
   line of the total, with the weight 1. Its own lines must give this value.
5. **A name that says "including discontinued operations" counts by its other words.** The word `discontinued` made such a line
   unclear. Terex (0000097216-26-000035) and Zurn (0001628280-26-006372) label it "Capital expenditures" and "Expenditures for
   property, plant and equipment".

**Options.**

| Option | Result |
| ------ | ------ |
| **One axis for all lines, and the total must agree (chosen)** | 42 more active companies get a trailing free cash flow, 10 of them among the 1,000 with the highest revenue. None loses it |
| Each line picks its own axis | More combinations can agree by chance. Not measured |
| Take the sum of the members without the proof | Members can overlap or miss a part, and nothing shows it |

**Consequences.**

Measured on 2026-12-27 on the same Notes files as Amendment 2, against the values with Amendment 2:

- 751 values change, at 163 companies. 314 of them were empty before. The filing now confirms 403 others, and 34 take another value.
- The trailing free cash flow changes for 6 active companies. The largest is FTAI Aviation, from -1,056 to -1,098 million USD.
- Eleven filers leave the subtotal without a value, such as PPL, Brunswick, and TriMas. Only Trane Technologies gains a trailing
  value from decision 4.
- **The company page shows no facts behind such a value.** Gold keeps only filed amounts without dimensions, so `line_facts` has no row for it.
- `TRANSFORM_VERSION` goes to 52. The stored values change only after a full replay.

## Amendment 4: The Filer's Own Line "Capital Expenditures" Leaves Out Real Estate

Date: 2026-12-27. Decided by the owner for CBRE on [STA-1109](https://linear.app/state-machine/issue/STA-1109), accessed
2026-12-27. The agent of that ticket chose the rule for all filers. It limits decision 2 and changes the value of CBRE in
Amendment 1.
It also lets the zero replace the value of a real estate line, or of a line below it.

**Reason.** Some filers have a line "Capital expenditures" and a separate line for real estate that they buy or develop. They
call only the first line capital expenditures. Amendment 1 adds both. CBRE has 366 million USD of capital expenditures and 390
million of "Acquisition and development of real estate assets" in 2025, and the sum of 756 million is a figure that CBRE does
not report (0001138118-26-000005).

**Decision.**

1. **The filer's own line decides.** The label of a counted line can be only "Capital expenditures" or "Capital expenditures,
   net". Then the lines next to it that count only through the word `realestate` do not count, and neither do the lines below
   them. If the filer's own line stands below such a line, the rule applies to each line there on its own. The label must
   match as a whole. The real estate lines are purchases of real estate, its development, and deposits on it.
2. **A label that says more does not start the rule.** "Capital expenditures - non-real estate assets" of AvalonBay names only a
   part, so its real estate lines still count (0000915912-26-000004).
3. **The structure of the statement decides, once for the filing.** So the rule also holds in a period where the filer's own line is
   zero or has no value. Real estate below the own line still counts, because the own line holds it. Real estate next to
   the own line does not count in the same filing.
4. **A line with another counted word stays.** A purchase of equipment, software, or oil and gas property next to the line
   still counts, as for Devon Energy in Amendment 1.

**Options.**

| Option | Result |
| ------ | ------ |
| **The filer's own line decides (chosen)** | 25 companies change |
| Count both lines | A figure that the filer does not report |
| Leave out only purchases, and count development | CBRE has one line for both, so its value stays 756 million USD |
| Leave out real estate for every filer | A filer without a line "Capital expenditures" loses its capital spending. Not measured |
| Leave it out only for filers that are not real estate companies | Needs a list of industries, and CBRE has the industry code 6500 for real estate |

**Consequences.**

Measured on 2026-12-27 with a program that ran the pipeline on the Notes files of 2026-02 to 2026-08 and 2026-10:

- 133 of 37,229 values change, at 25 companies. Every new value is lower. No value appears or disappears.
- Most of the 25 are real estate companies. Ventas has 364 million USD in 2025 in place of 2,938 million
  (0000740260-26-000006), and Cousins Properties has 267 million in place of 515 million (0000025232-26-000014).
- **Two real estate companies can differ.** The purchases count for one without a line "Capital expenditures", and not for one with it.
- Development spending leaves the sum too, as for Ventas, with 281 million USD of "Development project expenditures".
- Deposits on real estate leave the sum too. Verisk has 244.1 million in place of 246.8 million (0001437749-26-004452).
- If the 10-K has the line and the 10-Q does not, the derived fourth quarter can be too low. In the reverse case, it can be too high.
- The rule finds a line by its element in all statements of the filing. If one statement has the element below real estate, it does
  not count in another statement either. No measured value shows this case.
- **The two lanes decide alike.** An instance filing gives the labels of every role, and a Notes filing only the label of the
  statement. For 187 companies with a line of real estate, a script compared the Notes filing with the label file of the
  newest instance filing. All 187 give the same decision.
- `TRANSFORM_VERSION` goes to 54. The stored values change only after a full replay.

## Amendment 5: The Names of Power Plants and Energy Systems Count

Date: 2026-12-27. Decided by the agent of [STA-1109](https://linear.app/state-machine/issue/STA-1109), accessed 2026-12-27.
It adds words to decision 2.

**Reason.** No word of the list matched the name of some purchases of power plants. NextEra Energy names them
"Independent power and other investments of NEER", 15,332 million USD in 2025. The rule gave 9,274 million for the other lines. NextEra itself reports a
total of 24,606 million, under its element `CapitalExpendituresIndependentPowerInvestmentsAndNuclearFuelPurchases`, and
that is the sum with this line (0000753308-26-000015). Sunrun had 1.8 million of capital expenditures in 2025, without the
2,498.6 million that it paid for the energy systems that it leases to customers (0001628280-26-012289).

**Decision.** The words `energystorage`, `energysystem`, `independentpower`, and `solarpower` name a counted line.

**Options.**

| Option | Result |
| ------ | ------ |
| **Four words (chosen)** | Three companies change. All nine values of NextEra are the total that NextEra reports |
| Count a line if the filer's own total of capital expenditures holds it | Finds NextEra, but also PBF Energy and Dominion Energy. PBF subtracts insurance proceeds from its total of 2025, but not from its total of 2024 (0001534504-26-000010). Dominion reports its total in the 10-Q of the third quarter, and not in the 10-K. The periods of one company then have different bases |
| Leave the line out | A figure that NextEra does not report |

**Consequences.**

Measured on 2026-12-27 with a program that ran the pipeline on the Notes files of 2026-02 to 2026-08 and 2026-10:

- 19 values of three companies change: NextEra Energy, Sunrun, and Canadian Solar. Every new value is higher. No value appears or
  disappears.
- The free cash flow of these companies is lower by the same amounts. For Canadian Solar, the capital expenditures of 2025
  rise from 962 to 1,391 million USD (0001104659-26-041976).
- **The name decides, not the kind of asset.** A purchase of power plants under a general name still follows its label, so the
  value of American Electric Power in Amendment 2 stays.
- A takeover counts if the name of its element, or the label of a general name, holds one of the four words, such as
  "Acquisition of Acme Energy Systems". Under `PaymentsToAcquireBusinessesNetOfCashAcquired`, it does not count.
  No measured value shows this case.
- A sale whose name does not start with `Proceeds`, such as `SaleOfSolarPowerSystems`, is unclear and stops the zero.
- The line of NextEra also holds "other investments", and the filing does not split them.
- `gold/sql/refresh_mirror.sql` holds the same words, so the mirror also keeps the facts of these lines.
- `TRANSFORM_VERSION` goes to 57. The stored values change only after a full replay.

## Amendment 6: A Filer Can Report Each Line as Cash In or Cash Out

Date: 2026-12-27. Decided by the agent of [STA-850](https://linear.app/state-machine/issue/STA-850), accessed 2026-12-27.
It adds one case to the proof of decision 1.

**Reason.** The 10-K of Sonic Automotive reports its purchases below zero, although its linkbase subtracts them
(0001628280-26-010570). The capital expenditures of 2025 were -149.9 million USD in the release of 2026-12-27, so the free
cash flow was 299.8 million too high. The fourth quarter was -262.5 million, because the 10-Qs report the purchases above
zero.

**Decision.** For some filers, the lines of the investing total add up only without the weights of the linkbase. The sign
of each value then gives the direction of its cash, and the filed sum takes the lines below zero as cash out. If the lines
also add up with the weights, the weights decide. A total that adds up only from its subtotal for continuing operations is no
such proof, because it says nothing about the lines of the subtotal. The case gives a value only if a line is counted, so it
never gives the zero of decision 3.

**Options.** Measured on 2026-12-27 with a program that ran the pipeline on the Notes files `2024q1`, `2026_02`, and `2026_08`.
The program was not committed.

| Option | Result |
| ------ | ------ |
| **The sum without the weights (chosen)** | Changes 7 periods of 3 filings: six of Sonic Automotive (0001043509-24-000022 and 0001628280-26-010570), and a purchase of software of Go Go Buyers (0001842563-26-000013) |
| Turn each value below zero around | Wrong for a refund, such as the 22 thousand USD of Tango Therapeutics (0001193125-26-343424). Its sum adds up as filed |
| Leave the figure empty | Hides a figure that the filing proves |

**Consequences.** `TRANSFORM_VERSION` goes to 62. The stored values change only after a full replay. A filing without a
proven sum, such as most filings before the third quarter of 2013, keeps a value below zero.

## Amendment 7: The Label Can Clear an Unclear Name, but Only in a Gap

Date: 2026-12-27. Decided by the agent of [STA-850](https://linear.app/state-machine/issue/STA-850), accessed 2026-12-27.
It widens Amendment 2, and it limits decision 4 for a filing without a value.

**Reason.** A line with an unclear name stops the zero, and it never counts. For many filers without a trailing free cash
flow, one such line is the only cause. Its label or the rest of its name says what it is:

| Filer | Line | What it is | Filing |
| ----- | ---- | ---------- | ------ |
| CNH | `ExpendituresForPropertyPlantAndEquipmentNetOfAssetsUnderLeaseOrSoldWithBuyBack` | Capital expenditures of 543 million USD in 2025 | 0001567094-26-000006 |
| ACCO Brands | `PaymentsToAcquirePropertyPlantAndEquipmentExcludesAccruedAmount` | Capital expenditures of 17.9 million USD in 2025 | 0001193125-26-098616 |
| Flagstar | `ProceedsFromSalePaymentsToAcquirePropertyPlantAndEquipment`, "Purchases of premises and equipment, net" | Capital expenditures of 66 million USD in 2023 | 0000910073-26-000025 |
| BlackRock Monticello | `PaymentOfOriginationsAndFundingsOfRealEstateLoanInvestments` | Loans | 0001193125-26-209129 |

**Decision.**

1. **If a filing gives no value for a period, the rule reads more about each line with an unclear name.** It then proves the
   sum again. So no present value changes.
2. **A counted word before "net of", "excludes", or "excluding" counts.** The rest of the name says only what the amount leaves
   out.
3. **Otherwise the name and the labels of the filer sort the line with the words for labels.** A counted word counts it. A
   word such as `trustaccount`, `realestateloan`, or `milestone` leaves it out. If two of them disagree, the line stays unclear.
4. **A label that can hide a purchase stays unclear.** This holds for each unclear word of a name, such as "purchase of
   assets", and for words such as "other", "ships", and "miners". Decision 4 still holds for "Other investing activities".
   If one label has a word such as "miners", no second label leaves the line out. A word such as "other" that the name also has
   does not have this effect, unless the label also has a counted word. A label file can repeat the name.
   A label with a counted word that the name lacks also has this effect, such as "purchase of equipment and loans to affiliates".
5. **A label that names a royalty interest does not leave out a line with an unclear name**, because it can be a right to
   minerals. Neither does a label that names only the seller, such as "affiliate".
6. **A word such as "computer", "pipeline", or "tangible" stops the zero, but not a counted word.** So "purchases of computer
   equipment" counts, and "purchase of servers and licenses" stays unclear. A second label that leaves the line out does not
   change this. A second label with a counted word counts the line.

**Options.** Measured on 2026-12-27 with a program that ran the pipeline on the Notes files `2026_02`, `2026_05`, and
`2026_08`. The program was not committed.

| Option | Result |
| ------ | ------ |
| **The label sorts an unclear name only in a gap (chosen)** | 105 values appear in 80 filings, 63 of them a zero. No value changes or disappears |
| The label sorts an unclear name in every filing | In `2026_02` alone, 29 present values change too, measured with an earlier list of words. Some of them get better, such as CleanSpark with its payments for miners (0001193125-26-039538). Each one needs a check against the filing first |
| Leave the figure empty | Hides a figure that the filing proves |

The agent compared each of the 63 zeros with all filed investing lines of its period and their labels. None of these lines
is a purchase of property.

The Notes files hold only the labels of the statements. So the agent also ran 231 filings with their label files. The
exception in decision 4 keeps 5 zeros of 4 filings there, such as the one of 0001933414-26-000144. The agent compared each one
with the investing lines of its filing. None of these lines is a purchase of property.

**Consequences.**

- One filer can have a value with such a line in one period, and a value without it in another. A quarter from the two
  is then wrong. The measurement has one such filer, with 0.3 million USD (0001213900-26-057022).
- The company page shows no filed line for a value that counts only by its label, because `gold` finds the lines by the words
  of their names.
- A filing with a counted line and an unclear line keeps the sum without the unclear line, also if the label names a
  purchase of equipment. Such a value can be too low.
- A business with a counted word in its name, such as "Acme Equipment", counts if the label names it. Amendment 5 accepts
  this for a name.
- A deposit on equipment counts if the label names the equipment, as it does for a clear name.
- If one label has a general word, such as "purchase of assets", a second label can still leave the line out. The zero can
  then be false. The rule accepts this, because many element names hold such a word.
- A label that names a purchase no list knows, next to a word of `other_labels`, gives a false zero. An example is
  "purchase of trucks and licenses". None of the 63 zeros shows this case.
- "Purchases of leased vehicles" stays unclear, because it is the business of a lender such as General Motors Financial
  (0000804269-26-000029).
- `TRANSFORM_VERSION` goes to 69. The stored values change only after a full replay.

## Amendment 8: A Year with None Reported Fits Months of 0

Date: 2026-12-27. Decided by the agent of [STA-850](https://linear.app/state-machine/issue/STA-850), accessed 2026-12-27.
It limits the last sentence of decision 6. In gold, a year with none reported fits earlier months of 0, also if a filing
reports this 0. If a filing reports this 0 and a shorter value with the same start is not 0, the two do not
fit.
[ADR 0173](0173-capital-expenditures-from-the-parts-of-property-and-equipment.md), Amendment 3, holds the
reason and the measurement.

## Amendment 9: A Statement Without an Investing Section Gives a Zero

Date: 2026-12-27. Decided by the agent of [STA-850](https://linear.app/state-machine/issue/STA-850), accessed 2026-12-27.
It widens decision 3. It also makes decision 4 of Amendment 7 more exact: the name also lacks a counted word that it has only inside
another asset, such as "real estate loan", or after "net of".

**Reason.** Decision 3 needs a filed investing total or its lines. A small filer that buys and sells no assets often leaves
the section out, so its calculation linkbase has no such total. Many also file no change in cash, because the shareholder pays
each bill directly and the change is zero. The other flows still prove that nothing is missing.

**Decision.** A period without a value gets 0, with the rule of decision 3, if all of these hold:

1. The operating cash flow, the financing cash flow, and the effect of exchange rates give the net change in cash, within the
   rounding. A flow or a change that the filing does not report counts as zero.
2. The filing has the operating cash flow, and the financing cash flow or the net change in cash. No conflict blocks a value.
3. No investing total and no line below one, at any depth, has a value other than zero. The totals of the continuing and the
   discontinued operations count here too. If one has a value, the section exists and is not proven.
4. No line of the whole statement that can count has a value other than zero, at any depth. The lines of the other
   sections do not count.
5. No element has the name of a payment for a counted line and a value other than zero. Examples are `PurchaseOfMachinery` and
   `PropertyPlantAndEquipmentAdditions`, also in a note.

In conditions 3 to 5, a value that only a member has counts too.

**Measured** on 2026-12-28 on the same Notes files as Amendment 7: 67 values appear in 51 filings. No value changes or
disappears. The agent compared each with the filed cash flows and payments of its period. Examples are Moveix
(0001829126-26-005344), Guochun International (0001765048-26-000012), and NIKA Pharmaceuticals (0001826466-26-000049). Most of the
other filers are blank check companies.

**Limits.**

- If a filer reports no change in cash and its flows do not cancel, the figure stays empty.
- If the investing total has no value and its lines cancel, the figure stays empty, although it is 0. An example is a time
  deposit that the filer buys and sells for the same amount (0001829126-26-005182).
- A purchase that the filer shows only in a text, or under a name without a counted word, does not stop the zero. Neither does a
  name that starts with no word of a payment, such as `EquipmentPurchased`. The balance of the flows still holds then, so the
  filer did not pay for it in cash, or it is inside another flow.
- `TRANSFORM_VERSION` goes to 73. The stored values change only after a full replay.

## Amendment 10: The Word `consideration` Names No Takeover

Date: 2026-12-28. Decided by the agent of [STA-850](https://linear.app/state-machine/issue/STA-850), accessed 2026-12-28.

A label with the word `consideration` no longer says that a line with a general name is another purchase. Only
`contingentconsideration` does. The labels of a filing can also come from its schema. Amendment 3 of
[ADR 0176](0176-investing-sums-from-the-linkbase-of-the-filer.md) holds both decisions, the reasons, and the measurement.

## Amendment 11: A Filer Can Report Only Some Cash Out Below Zero

Date: 2026-12-28. Decided by the agent of [STA-850](https://linear.app/state-machine/issue/STA-850), accessed 2026-12-28.
It adds one case to Amendment 6.

**Reason.** The linkbase of Olin subtracts its purchases. Its 10-K for 2025 reports the capital expenditures above zero, but
another subtracted line below zero (0000074303-26-000027). So the lines add up neither with nor without the weights. The capital
expenditures of 226.3 million USD stay without a proof. The 10-Qs have a proven value of another kind, so the two do
not fit, and Olin has no trailing free cash flow.

**Decision.** If the lines of the investing total add up in neither way, the rule tries a third sum. In it, each subtracted line
lowers the cash by its amount, whatever its sign. The sum must give the filed total. The case gives a value only if a line
is counted.

**Options.** Measured on 2026-12-28 on the same Notes files as Amendment 7.

| Option | Result |
| ------ | ------ |
| **The third sum (chosen)** | Proves 8 periods of 6 filings. All of them keep their amount |
| Search the signs that give the total | Two choices of signs can give the same total, so it is a guess |

**Consequences.**

- The other five filings are 0000750004-26-000022, 0001628280-26-031376, 0000728391-26-000043, 0001193125-26-338401, and
  0001477932-26-005132. The agent added the lines of each of the five by hand. They give the filed total only if each subtracted
  line lowers the cash.
- A refund in a subtracted line stops the proof, because the third sum then misses the total.
- A subtotal that adds up as the filer reports it keeps its weights in the third sum. If not, a net line hides its purchase.
- In a filing outside the measured ones, the third sum can also add a value or change an amount.
- `TRANSFORM_VERSION` goes to 75. The stored values change only after a full replay.

## Amendment 12: The Name of Mine Development Counts

Date: 2026-12-28. Decided by the agent of [STA-850](https://linear.app/state-machine/issue/STA-850), accessed 2026-12-28.
It adds a word to decision 2.

**Reason.** The list has `mineral` and `mining`, but no word matched "mine development". Materion pays for it in a line of its
own, `PaymentsForMineDevelopment`, 26.3 million USD in 2025 (0001104657-26-000011). The rule gave 53.3 million USD for the other
line.

**Decision.** The word `minedevelopment` names a counted line. A shorter word such as `mine` also matches the word
"determined", so it is not in the list.

**Consequences.** Measured on 2026-12-28 with a program that ran the pipeline on the Notes files 2026_02,
2026_05, and 2026_08. The program was not committed.

- 12 values change and one appears, in 6 filings of 4 companies: Materion, DynaResource, Bunker Hill Mining, and Arq. Each of
  the 12 is higher than before. For Materion, 2025 goes from 53.3 to 79.6 million USD.
- The word also sorts the labels of a line with a general or an unclear name (Amendments 2 and 7).
- A name that splits the two words, such as `DevelopmentOfMines`, stays unclear. Next to a counted line, the value is then
  too low. In a gap, a label can still count the line (Amendment 7). No calculation linkbase in the three Notes files has such
  a name.
- `gold/sql/refresh_mirror.sql` holds the same word, so the mirror also keeps the facts of these lines.
- `TRANSFORM_VERSION` goes to 76. The stored values change only after a full replay.

## Options Considered

Measured on 2026-12-25 on the 3,953 filings of the Notes file `2024q1` that are a 10-K, 10-K/A, or 10-KT
and have a full year of operating cash flow.

| Option | Filings with a value |
| ------ | -------------------- |
| The present rules alone | 2,967 (75%) |
| Filed sums, with no zero | 3,329 (84%) |
| **Filed sums, with the zero (chosen)** | 3,830 (97%) |
| Zero for every filing without a value | 3,953 (100%), but 76 have an unclear line and 28 have no proven sum |

- **Filed sums against the present rules.** For 2,819 filings, a script gave both values. In 2,660 they are equal. In
  most of the others, the filed sum is higher, because the present rules miss a line. For Entergy, they give 35 million USD
  and miss 4,441 million of capital improvements (0000065984-24-000012).
- **The zero against the present rules.** Of the filings with a value above 0 today, the script gave one a zero: Alpha
  Pro Tech, with 0.8 million USD. Its purchase of property is a line directly under the change in cash. So the rule also
  sorts the lines of the whole statement.
- **Replace the present rules.** Not chosen here. It changes the values of about 160 of 2,819 filings, and each
  change needs a reason. The filed sum only fills a gap, so no present value changes inside one filing.
- **A list of elements in place of words.** Not measured. In 463 filings with a counted line, the alias list and the
  line total give no value. Their counted lines use 200 elements, and 157 of these occur once. The parts total gives a
  value for some of the 463.

## Consequences

- 123 of the 3,953 filings still have no value, and an empty value is right for them:
  - 76 have an unclear line.
  - 28 have an investing cash flow whose lines do not give it.
  - 7 have only a net line that is cash in.
  - 12 have another reason, such as a statement that does not add up.
- For a real estate company, the purchase of properties counts as capital expenditures. Its free cash flow can be
  far below 0 in a year of growth.
- For a bank or an insurer, the value is right and says little, because its operating cash flow holds the
  business itself.
- **A misleading name can lead to a wrong value.** The cash-out lines of the filings with a proven investing sum and a
  zero used 98 elements. A check of the names found two purchases with a name of cash in, such as
  `ProceedsFromAcquisitionOfPropertyAndEquipment` with 36 million USD (0000950170-24-021154). So a name of cash in
  counts only for a line that is cash in. The words `acquired`, `acquisition`, `invest`, and `lease` alone say nothing
  about a line, so the list does not hold them. It holds `investments`, so a line such as "investments in ships" counts
  as no purchase of property. It also holds `deposit` and `advance`, so a deposit on
  equipment counts as no purchase if its name does not say what it is for.
- An element with `IntellectualProperty` in its name is unclear, because the name also holds `property`. It stops the
  zero, although decision 5 does not ask for that.
- **The rounding can hide a small line.** With 20 lines in millions, a missing line of up to 10 million USD still counts
  as proven. If the linkbase names a purchase and the filing gives it no value, the value can then be a wrong 0.
- **An unclear line can stay unseen.** The rule does not read a line outside a proven investing total that is not 0. It
  also does not read an unclear line below a subtotal that does not add up, if the name of the subtotal is clear.
  The rule skips a line that combines investing and financing, so a purchase in it stays unseen. `2024q1` has no such
  line in a cash flow statement.
- **A net line can make the value too low or too high.** If the filer reports only the net of purchases and sales, and it is cash
  out, the rule counts the net. If the linkbase also proves the purchase and the proceeds below it, the rule counts the
  purchase. The name of the proceeds must start with `Proceeds`. In `2024q1`, this changes one filer: Avis Budget has
  15,458 million USD in place of 7,346 million (0000723612-24-000007). Terreno Realty deducts assumed debts below a
  purchase, not proceeds, so its cash line counts (0001476150-24-000004). Proceeds split a net line even if another
  line below it is unclear or an assumed debt. The value can then be too low or too high.
- **A mixed line can make the value too high.** If one line holds property and intangible assets, and the linkbase does
  not split it into clear lines, the rule counts the whole line.
- **The Notes reader must also keep the group of the whole cash flow statement.** It keeps only the groups with an
  investing total, so decision 1 gives no value for a filing without one until the reader keeps both.
- **A sum that is no cash flow statement can count as one.** If the filing reports no investing total, a measure of the
  filer that starts from the operating cash flow can prove a wrong 0.
- The present rules and the filed sum can count different lines in two filings of one company. Then their kinds
  differ, and the fourth quarter stays empty.

## Open Questions

- 44 of the 2,819 filings have a present value above the filed sum. For example, Williams has 4,313 million USD against
  2,516 million in its cash flow statement (0000107263-24-000019). The present rules read an amount of a note there. A
  ticket must decide if the filed sum goes first.
- How the zero helps the 470 companies of ADR 0176 that report the line only in some periods depends on their quarterly
  reports. The replay shows how many get a trailing value.

## Sources

- `https://www.sec.gov/files/dera/data/financial-statement-notes-data-sets/2024q1_notes.zip`, read on 2026-12-25. The
  scripts and the program that ran the pipeline on this file were not committed.
- `https://www.sec.gov/files/dera/data/financial-statement-notes-data-sets/`, the files `2025_10_notes.zip` to
  `2026_11_notes.zip`, read on 2026-12-27 for Amendments 2 to 5. The program that ran the pipeline on them was not committed.
