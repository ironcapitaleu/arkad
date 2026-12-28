-- Table: customers. Inputs: gold.mirror_customer_shares, gold.mirror_filings, gold.mirror_member_labels, gold.statement_periods, gold.companies. Tickets: STA-1093, STA-1137.
-- One row per company, fiscal year, and customer with a share of the total revenue of the company.
-- gold/design/daily_build.md, "Customers", holds the rules. No step guesses who a customer is: `customer_cik` comes from the
-- checked list `listed_companies` only.
WITH
  -- The names of each listed company, as `name_key` below writes them: lower case, with letters and digits only.
  -- A name enters after a check that it stands for the company, a group that the company leads, or a subsidiary. A
  -- name that can mean two companies, such as `United` or `Enterprise`, stays out. So does the old name
  -- `CaesarsEntertainmentCorporation`, because another company filed under it until 2020.
  listed_companies AS (
    SELECT customer_cik, name_key
    FROM UNNEST([
      STRUCT('0001551152' AS customer_cik, ['abbvie', 'abbvieinc', 'abbvieplc'] AS names),
      STRUCT('0001140859' AS customer_cik, [
        'affiliatesofcencorainc', 'amerisourcebergen', 'amerisourcebergencorp', 'amerisourcebergencorporation',
        'cencora', 'cencorainc', 'cencoraincorporation'
      ] AS names),
      STRUCT('0000064803' AS customer_cik, [
        'affiliatesofcvshealthcorporation', 'cvshealth', 'cvshealthcorporation'
      ] AS names),
      STRUCT('0000927653' AS customer_cik, [
        'affiliatesofmckessoncorporation', 'mckesson', 'mckessoncorporation', 'mckessoninc',
        'mckessonspecialtycaredistributioncorporation'
      ] AS names),
      STRUCT('0001652044' AS customer_cik, ['alphabetinc', 'google', 'googleinc', 'googlellc'] AS names),
      STRUCT('0001018724' AS customer_cik, ['amazon', 'amazoncom', 'amazoncominc'] AS names),
      STRUCT('0000006201' AS customer_cik, ['americanairlines', 'americanairlinesinc'] AS names),
      STRUCT('0001023024' AS customer_cik, ['anipharmaceuticalsinc'] AS names),
      STRUCT('0000320193' AS customer_cik, ['apple', 'appleinc'] AS names),
      STRUCT('0000006951' AS customer_cik, ['appliedmaterials', 'appliedmaterialsinc'] AS names),
      STRUCT('0000007536' AS customer_cik, ['arrowelectronics', 'arrowelectronicsinc'] AS names),
      STRUCT('0000732717' AS customer_cik, ['att', 'attandtmobility', 'attinc'] AS names),
      STRUCT('0001067983' AS customer_cik, ['berkshirehathawayinc'] AS names),
      STRUCT('0000875045' AS customer_cik, ['biogen', 'biogeninc'] AS names),
      STRUCT('0000012927' AS customer_cik, ['boeing', 'boeingcompany', 'theboeingcompany'] AS names),
      STRUCT('0001075531' AS customer_cik, ['booking', 'bookingholdings', 'bookingholdingsinc'] AS names),
      STRUCT('0000014272' AS customer_cik, ['bristolmyerssquibb', 'bristolmyerssquibbcompany'] AS names),
      STRUCT('0001332349' AS customer_cik, ['brookdaleseniorliving'] AS names),
      STRUCT('0001590895' AS customer_cik, ['caesarsentertainmentinc'] AS names),
      STRUCT('0000721371' AS customer_cik, ['cardinalhealth', 'cardinalhealthinc'] AS names),
      STRUCT('0001071739' AS customer_cik, ['centene', 'centenecorporation'] AS names),
      STRUCT('0001091667' AS customer_cik, ['chartercommunications', 'chartercommunicationsinc'] AS names),
      STRUCT('0000093410' AS customer_cik, ['chevron', 'chevroncorporation'] AS names),
      STRUCT('0000858877' AS customer_cik, ['ciscosystemsinc'] AS names),
      STRUCT('0000021344' AS customer_cik, ['cocacolacompany', 'thecocacolacompany'] AS names),
      STRUCT('0001166691' AS customer_cik, ['comcast', 'comcastcorporation'] AS names),
      STRUCT('0001163165' AS customer_cik, ['conocophillips'] AS names),
      STRUCT('0001320461' AS customer_cik, ['cooperstandardholdingsinc'] AS names),
      STRUCT('0000909832' AS customer_cik, ['costco', 'costcowholesalecorporation'] AS names),
      STRUCT('0000026172' AS customer_cik, ['cummins', 'cumminsinc'] AS names),
      STRUCT('0000940944' AS customer_cik, ['darden', 'dardenrestaurantsinc'] AS names),
      STRUCT('0000927066' AS customer_cik, ['davitainc'] AS names),
      STRUCT('0000315189' AS customer_cik, ['deereandcompany', 'deerecompany'] AS names),
      STRUCT('0001694426' AS customer_cik, ['delekus', 'delekusholdingsinc'] AS names),
      STRUCT('0000027904' AS customer_cik, ['deltaairlines', 'deltaairlinesinc'] AS names),
      STRUCT('0000029534' AS customer_cik, ['dollargeneral', 'dollargeneralcorporation'] AS names),
      STRUCT('0000935703' AS customer_cik, ['dollartree', 'dollartreeinc'] AS names),
      STRUCT('0001156039' AS customer_cik, ['elevance', 'elevancehealth', 'elevancehealthinc'] AS names),
      STRUCT('0001061219' AS customer_cik, ['enterpriseproductspartnerslp'] AS names),
      STRUCT('0000033185' AS customer_cik, ['equifax', 'equifaxinc'] AS names),
      STRUCT('0000895126' AS customer_cik, ['expandenergy', 'expandenergycorporation'] AS names),
      STRUCT('0001324424' AS customer_cik, ['expedia', 'expediagroupinc', 'expediainc'] AS names),
      -- ExxonMobil Holdings Corp files the reports of the group since November 2026, after Exxon Mobil Corp
      -- (0000034088). Older years link to it too.
      STRUCT('0002115436' AS customer_cik, [
        'exxonmobil', 'exxonmobilcorporate', 'exxonmobilcorporation', 'exxonmobile'
      ] AS names),
      STRUCT('0000037996' AS customer_cik, ['ford', 'fordmotorcompany'] AS names),
      STRUCT('0001932393' AS customer_cik, ['gehc', 'gehealthcare'] AS names),
      STRUCT('0001467858' AS customer_cik, ['generalmotors', 'generalmotorscompany'] AS names),
      STRUCT('0000882095' AS customer_cik, ['gilead', 'gileadsciencesinc', 'gileadsciencesincorporated'] AS names),
      STRUCT('0001000228' AS customer_cik, ['henryscheininc'] AS names),
      STRUCT('0000354950' AS customer_cik, ['homedepot', 'homedepotinc', 'thehomedepot', 'thehomedepotinc'] AS names),
      STRUCT('0000049071' AS customer_cik, ['humana', 'humanainc', 'humanainsurancecompany'] AS names),
      STRUCT('0000879169' AS customer_cik, ['incytecorporation'] AS names),
      STRUCT('0000050863' AS customer_cik, ['intel', 'intelcorporation'] AS names),
      STRUCT('0000056873' AS customer_cik, ['kroger', 'krogerco', 'thekrogerco', 'thekrogercompany'] AS names),
      STRUCT('0000202058' AS customer_cik, ['l3harris', 'l3harristechnologiesinc'] AS names),
      STRUCT('0000707549' AS customer_cik, ['lamresearch', 'lamresearchcorporation'] AS names),
      STRUCT('0000842162' AS customer_cik, ['learcorporation'] AS names),
      STRUCT('0000936468' AS customer_cik, ['lockheed', 'lockheedmartin', 'lockheedmartincorporation'] AS names),
      STRUCT('0000060667' AS customer_cik, ['lowes', 'lowescompaniesinc'] AS names),
      STRUCT('0000018926' AS customer_cik, ['lumentechnologies', 'lumentechnologiesinc'] AS names),
      STRUCT('0001141391' AS customer_cik, ['mastercard', 'mastercardinc'] AS names),
      STRUCT('0000789570' AS customer_cik, ['mgmresortsinternational'] AS names),
      STRUCT('0000789019' AS customer_cik, ['microsoft', 'microsoftcorporation'] AS names),
      STRUCT('0001682852' AS customer_cik, ['modernainc'] AS names),
      STRUCT('0001179929' AS customer_cik, ['molinahealthcareinc'] AS names),
      STRUCT('0001604821' AS customer_cik, ['naterainc'] AS names),
      STRUCT('0001133421' AS customer_cik, ['northrop', 'northropgrumman', 'northropgrummancorporation'] AS names),
      STRUCT('0001045810' AS customer_cik, ['nvidia', 'nvidiacorporation'] AS names),
      STRUCT('0001849056' AS customer_cik, ['oklo', 'okloinc'] AS names),
      STRUCT('0001341439' AS customer_cik, ['oracle', 'oraclecorporation'] AS names),
      STRUCT('0001518621' AS customer_cik, ['orchidislandcapital'] AS names),
      STRUCT('0000075362' AS customer_cik, ['paccar', 'paccarinc'] AS names),
      STRUCT('0001464423' AS customer_cik, ['pennymacmortgageinvestmenttrust'] AS names),
      STRUCT('0000077476' AS customer_cik, ['pepsico', 'pepsicoinc'] AS names),
      STRUCT('0000078003' AS customer_cik, ['pfizer', 'pfizerinc'] AS names),
      STRUCT('0001534701' AS customer_cik, ['phillips66', 'phillips66company', 'phillipssixtysix'] AS names),
      STRUCT('0000080661' AS customer_cik, ['progressivecorporation', 'theprogressivecorporation'] AS names),
      STRUCT('0000101829' AS customer_cik, [
        'raytheontechnologies', 'raytheontechnologiescorporation', 'rtx', 'rtxcompany', 'rtxcorporation'
      ] AS names),
      STRUCT('0000092103' AS customer_cik, ['southerncaliforniaedisoncompany'] AS names),
      STRUCT('0000913760' AS customer_cik, ['stonex', 'stonexgroupinc'] AS names),
      STRUCT('0000027419' AS customer_cik, ['target', 'targetcorporation'] AS names),
      STRUCT('0001177394' AS customer_cik, ['tdsynnex', 'tdsynnexcorporation'] AS names),
      STRUCT('0001001316' AS customer_cik, ['tgtherapeutics', 'tgtherapeuticsinc'] AS names),
      STRUCT('0000109198' AS customer_cik, ['thetjxcompaniesinc', 'tjxcompaniesinc'] AS names),
      STRUCT('0000086312' AS customer_cik, ['thetravelerscompaniesinc'] AS names),
      STRUCT('0000730263' AS customer_cik, ['thorindustriesinc'] AS names),
      STRUCT('0001283699' AS customer_cik, ['tmobile', 'tmobileus', 'tmobileusinc'] AS names),
      STRUCT('0001552033' AS customer_cik, ['transunion'] AS names),
      STRUCT('0000864749' AS customer_cik, ['trimble', 'trimbleinc'] AS names),
      STRUCT('0001020859' AS customer_cik, ['unfi', 'unitednaturalfoodsinc'] AS names),
      STRUCT('0000100517' AS customer_cik, ['unitedairlines', 'unitedairlinesinc'] AS names),
      STRUCT('0000731766' AS customer_cik, [
        'unitedhealthcare', 'unitedhealthgroup', 'unitedhealthgroupinc', 'unitedhealthgroupincorporated'
      ] AS names),
      STRUCT('0001665918' AS customer_cik, ['usfoods', 'usfoodsinc'] AS names),
      STRUCT('0001035002' AS customer_cik, ['valeroenergycorporation'] AS names),
      STRUCT('0000732712' AS customer_cik, [
        'verizon', 'verizoncommunications', 'verizoncommunicationsinc', 'verizonwireless'
      ] AS names),
      STRUCT('0000797721' AS customer_cik, ['viasat', 'viasatinc'] AS names),
      STRUCT('0001792044' AS customer_cik, ['viatris', 'viatrisinc'] AS names),
      STRUCT('0000104169' AS customer_cik, [
        'walmart', 'walmartcustomer', 'walmartinc', 'walmartincandaffiliates', 'walmartincandsubsidiaries',
        'walmartsamsclub', 'walmartstores', 'walmartstoresinc', 'walmartstoresincandaffiliates'
      ] AS names),
      STRUCT('0001616707' AS customer_cik, ['wayfair', 'wayfairinc'] AS names)
    ]) AS company, UNNEST(company.names) AS name_key
  ),
  -- The companies that sell through the store or the marketplace of the filed name. The users of the store buy,
  -- not the company of the store, so these names get no link. Checked in the annual reports of Duolingo for 2025
  -- and of Koss for 2026.
  sales_platforms AS (
    SELECT cik, customer_cik
    FROM UNNEST([
      STRUCT('0001562088' AS cik, '0000320193' AS customer_cik),
      STRUCT('0001562088', '0001652044'),
      STRUCT('0000056701', '0001018724')
    ])
  ),
  -- The first fiscal year in which a listed company files the annual report under its name. Before that year, the
  -- company was a part of another company, or another company filed under the CIK or had the name. A report of an
  -- earlier fiscal year gets no link.
  first_fiscal_years AS (
    SELECT customer_cik, first_fiscal_year
    FROM UNNEST([
      STRUCT('0001932393' AS customer_cik, 2022 AS first_fiscal_year), -- GE HealthCare, from General Electric
      STRUCT('0001534701', 2012), -- Phillips 66, from ConocoPhillips
      STRUCT('0001283699', 2013), -- T-Mobile US, after MetroPCS
      STRUCT('0001849056', 2024), -- Oklo, after AltC Acquisition
      STRUCT('0001023024', 2013), -- ANI Pharmaceuticals, after BioSante Pharmaceuticals
      STRUCT('0001001316', 2012), -- TG Therapeutics, after Manhattan Pharmaceuticals
      STRUCT('0001590895', 2020), -- Caesars Entertainment, after Eldorado Resorts
      STRUCT('0001467858', 2009) -- General Motors, after General Motors Corporation
    ])
  ),
  -- The shares of the fiscal year that an annual report is for, from one silver unit: the instance unit, else the
  -- latest unit. `CustomerA` of one report can be another customer than `CustomerA` of the next report. So a report
  -- gives no share of an earlier year. The Notes files round a period end to the end of a month, so the two dates
  -- can differ by some days.
  report_shares AS (
    SELECT
      customer_share.cik,
      customer_share.filing_id,
      customer_share.member,
      customer_share.share,
      filing.accession_number,
      filing.fiscal_year,
      filing.period_of_report,
      filing.filed,
      filing.accepted
    FROM `${gold}.mirror_customer_shares` AS customer_share
    JOIN `${gold}.mirror_filings` AS filing
      ON filing.filing_id = customer_share.filing_id
      AND filing.cik = customer_share.cik
    WHERE filing.form IN ('10-K', '10-K/A', '10-KT', '10-KT/A', '20-F', '20-F/A', '40-F', '40-F/A')
      -- Some companies tag the limit of 10% itself, as a share of `NoCustomers`. It names no customer.
      AND NOT REGEXP_CONTAINS(customer_share.member, r'^No([A-Z]|neOf)')
      AND ABS(DATE_DIFF(customer_share.period_end, filing.period_of_report, DAY)) <= 15
    QUALIFY RANK() OVER (
      PARTITION BY customer_share.cik, customer_share.filing_id
      ORDER BY IF(customer_share.source = 'instance', 0, 1), customer_share.unit_key DESC
    ) = 1
  ),
  -- The Notes files round the date of a report to the end of a month, so two reports of one fiscal year can have
  -- two dates. The nearest annual period end of the company within 7 days counts, as in `segments.sql`.
  fiscal_year_ends AS (
    SELECT
      reports.cik,
      reports.period_of_report,
      periods.period_end AS fiscal_year_end
    FROM (SELECT DISTINCT cik, period_of_report FROM report_shares) AS reports
    JOIN `${gold}.statement_periods` AS periods
      ON periods.cik = reports.cik
      AND periods.block = 'annual'
      AND ABS(DATE_DIFF(periods.period_end, reports.period_of_report, DAY)) <= 7
    QUALIFY ROW_NUMBER() OVER (
      PARTITION BY reports.cik, reports.period_of_report
      ORDER BY ABS(DATE_DIFF(periods.period_end, reports.period_of_report, DAY)), periods.period_end DESC
    ) = 1
  ),
  -- A report without an annual period end keeps its own date.
  dated_shares AS (
    SELECT
      report_shares.*,
      IFNULL(fiscal_year_ends.fiscal_year_end, report_shares.period_of_report) AS fiscal_year_end
    FROM report_shares
    LEFT JOIN fiscal_year_ends USING (cik, period_of_report)
  ),
  -- The latest report of each fiscal year with a share. An amendment without a share changes nothing.
  latest_shares AS (
    SELECT *
    FROM dated_shares
    QUALIFY RANK() OVER (
      PARTITION BY cik, fiscal_year_end
      ORDER BY filed DESC, accepted DESC, filing_id DESC
    ) = 1
  ),
  -- One share per member. If a report gives a member two different shares, no rule can pick one, so the member has
  -- no row.
  customer_shares AS (
    SELECT
      cik,
      filing_id,
      accession_number,
      fiscal_year,
      fiscal_year_end,
      filed,
      member,
      REGEXP_REPLACE(REGEXP_REPLACE(LOWER(member), r'[^a-z0-9]', ''), r'member$', '') AS name_key,
      -- True if the member is several customers together. It has a count with a rank, such as `TopTenCustomers`, or a
      -- plural, such as `TwoCustomers`. A plural with a number or a letter is one customer, such as `CustomersOne`.
      -- So are `Top1Customer`, `TopTenant`, and a plural in the name of a company, such as `AmericanTireDistributorsInc.`.
      NOT REGEXP_CONTAINS(member, r'^One[A-Z]|^(First|Second|Third)Customer')
        AND (
          REGEXP_CONTAINS(
            member,
            r'Top((Two|Three|Four|Five|Six|Seven|Eight|Nine|Ten|Twenty|Fifty)([^a-z]|$)|[2-9]|[1-9][0-9])'
          )
          OR REGEXP_CONTAINS(
            member,
            r'(Two|Three|Four|Five|Six|Seven|Eight|Nine|Ten|Twenty|Fifty|[0-9])Largest'
          )
          OR (
            REGEXP_CONTAINS(
              member,
              r'(Customers|Clients|Distributors|Wholesalers|Retailers|Dealers|Merchants|Tenants|Borrowers|Purchasers|Payers|Payors)'
            )
            AND NOT REGEXP_CONTAINS(
              REGEXP_REPLACE(member, r'\.?Member$', ''),
              r'(s|Customer|Client)([A-Z]|[0-9]|One|Two|Three|Four|Five|Six|Seven|Eight|Nine|Ten)$|Customer$|(Inc|Incorporated|LLC|Ltd|LP|Corp|Corporation|Co|Company)\.?$'
            )
          )
        ) AS is_group,
      MIN(share) AS share
    FROM latest_shares
    GROUP BY cik, filing_id, accession_number, fiscal_year, fiscal_year_end, filed, member
    HAVING COUNT(DISTINCT latest_shares.share) = 1
  ),
  -- The label of each member in its report. `terseLabel` wins over `label`. A final ` [Member]` or ` [Domain]` is
  -- dropped.
  filed_labels AS (
    SELECT filing_id, member, label
    FROM (
      SELECT
        filing_id,
        member,
        role,
        NULLIF(TRIM(REGEXP_REPLACE(label, r'\s*\[(Member|Domain)\]$', '')), '') AS label
      FROM `${gold}.mirror_member_labels`
    )
    WHERE label IS NOT NULL
    QUALIFY ROW_NUMBER() OVER (PARTITION BY filing_id, member ORDER BY role = 'terseLabel' DESC) = 1
  )
SELECT
  customer_shares.cik,
  customer_shares.fiscal_year,
  customer_shares.fiscal_year_end,
  customer_shares.member,
  -- The filed label, else the words of the member without a final `Member`, split as in `share_counts.sql`.
  COALESCE(
    filed_labels.label,
    REGEXP_REPLACE(
      REGEXP_REPLACE(
        REGEXP_REPLACE(REGEXP_REPLACE(customer_shares.member, r'\.?Member$', ''), r'([a-z])([A-Z])', r'\1 \2'),
        r'([A-Z])([A-Z][a-z])',
        r'\1 \2'
      ),
      r'([A-Za-z])([0-9])',
      r'\1 \2'
    )
  ) AS name,
  customer_shares.share,
  -- Null if the name is not on the list, or if gold holds no company with this CIK.
  companies.cik AS customer_cik,
  customer_shares.accession_number,
  customer_shares.filed,
  customer_shares.is_group
FROM customer_shares
LEFT JOIN filed_labels USING (filing_id, member)
-- A company never links to itself.
LEFT JOIN listed_companies
  ON listed_companies.name_key = customer_shares.name_key
  AND listed_companies.customer_cik != customer_shares.cik
LEFT JOIN sales_platforms
  ON sales_platforms.cik = customer_shares.cik
  AND sales_platforms.customer_cik = listed_companies.customer_cik
LEFT JOIN first_fiscal_years
  ON first_fiscal_years.customer_cik = listed_companies.customer_cik
LEFT JOIN `${gold}.companies` AS companies
  ON companies.cik = listed_companies.customer_cik
  AND sales_platforms.cik IS NULL
  AND (
    first_fiscal_years.customer_cik IS NULL
    OR customer_shares.fiscal_year >= first_fiscal_years.first_fiscal_year
  )
-- A report can name one customer with two members, such as `USGovernment` and `UnitedStatesGovernment` of Kratos. If the
-- shares are equal and the names differ only in the spelling, one row stays: a row with a link first, then the longer
-- member.
QUALIFY ROW_NUMBER() OVER (
  PARTITION BY
    customer_shares.cik,
    customer_shares.filing_id,
    customer_shares.share,
    REPLACE(customer_shares.name_key, 'unitedstates', 'us')
  ORDER BY companies.cik IS NULL, LENGTH(customer_shares.member) DESC, customer_shares.member
) = 1
