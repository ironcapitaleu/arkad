# Connect an AI Client to the MCP Server

The MCP server gives an AI client our figures of companies that file with the SEC. It runs in dev
only, at `<api address>/mcp`. To get `<api address>`, do step 1 of
["First Apply"](../../deploy/tofu/README.md#first-apply). Then run `tofu output -raw api_url` in
`deploy/tofu/`. If you cannot read the state, ask a maintainer.
[The design](../design/mcp.md) describes the tools.

A client can connect in two ways:

| Way | Use it for |
| --- | ---------- |
| Sign-in | Claude and ChatGPT. The person signs in to Arkadic and needs no key |
| API key | Claude Code, Claude on the web if you do not want to sign in, and each client that cannot sign in |

Both ways share the daily limit and the per-minute limit of the account. The plan of the account must
have API access. `get_segments` needs a plan with the full history.

## Connect With a Sign-In

You need an account on `https://arkadic.dev`. The sign-in works if a maintainer completed every step of
["Switch On the OAuth Server"](../../deploy/README.md#switch-on-the-oauth-server) for the environment.

At the end, Arkadic shows a page with `Allow`. Select `Allow` only if both conditions hold. Otherwise,
close the page.

- You started this connection yourself, with the address `<api address>/mcp`.
- The page shows the name and the host of the client that you connect.

The menu names in the steps can change without notice.

In Claude:

1. Open the settings for connectors, and add a custom connector.
2. Enter the address `<api address>/mcp`. Leave the fields for a client ID and a secret empty.
3. If the dialog shows `Continue`, select it. Then select `Add`, then `Connect`.
4. Sign in to Arkadic, check the page, then select `Allow`.

On a Team or Enterprise plan, an owner adds the connector. Each member then selects `Connect` and signs
in with their own account
([Add an unlisted connector](https://claude.com/docs/connectors/custom/add-unlisted), accessed 2026-12-28).

In ChatGPT:

1. Open the settings for apps and connectors.
2. In the advanced settings, turn on the developer mode.
3. Create a connector with the address `<api address>/mcp` and the authentication `OAuth`.
4. Connect it. Sign in to Arkadic, check the page, then select `Allow`.

If the client does not use the tools on its own, name Arkadic in the question.

A connected client can call `/mcp` and read the profile of your account, such as the email address. It
cannot change the account, and it cannot read, create, or revoke an API key.

To end the access, disconnect the connector in the client. In Claude:

1. Open your connectors.
2. Select the connector, then select `Disconnect`
   ([Manage or disconnect a connector](https://claude.com/docs/connectors/getting-started#manage-or-disconnect-a-connector),
   accessed 2026-12-28).

On a Team or Enterprise plan, `Remove` ends the access of every member
([Remove a connector](https://claude.com/docs/connectors/custom/add-unlisted#remove-a-connector),
accessed 2026-12-28). After a disconnect or a removal, the last token of the client can work for one more
hour.

The website has no list of the clients that you allowed. If you allowed the wrong client, disconnecting
is not enough, because a foreign client can keep its access. Send a maintainer the name and the host
that the page showed, and the time when you selected `Allow`. The maintainer deletes the client in
Supabase, under "Authentication", then "OAuth Apps". The client then loses its access to the account of
every person who allowed it. Its last token can work for one more hour.

## Create a Key

A key belongs to one account. Never write a key into a chat, a ticket, or a file of the repository.

1. Sign in on `https://arkadic.dev`. Then open `https://arkadic.dev/account/api-keys`.
2. Select `Create key`. Enter a name such as `Claude`, then confirm.
3. Copy the key into your password manager. The website never shows it again.

If a person who must not have the key sees it, open the same page. Find the row that shows the first
characters of the key, and select `Revoke`. The key can work for 60 more seconds.

## Connect Claude Code With a Key

Run this command. Then copy the key from your password manager, paste it, and press Enter.

```bash
read -rs ARKADIC_API_KEY
```

Then add the server. Claude Code stores the key in its configuration on your computer.

```bash
claude mcp add --transport http --scope user arkadic "<api address>/mcp" \
  --header "Authorization: Bearer $ARKADIC_API_KEY"
```

`/mcp` in Claude Code shows the server and its three tools.

To change the key later, run `claude mcp remove --scope user arkadic`. Then do this section again with
the new key.

## Connect Claude on the Web With a Key

1. Open the settings for connectors, and add a custom connector.
2. Enter the address `<api address>/mcp`. Never put the key into the address.
3. Select the sign-in with an API key, sent as `Authorization: Bearer`. Enter the key alone.
   If the dialog offers no API key, select `No sign-in` and open `Request headers`. Pick
   `authorization`, and enter `Bearer `, then the key. If you do not see `Request headers`, open
   `Advanced`.

On a Team or Enterprise plan, an owner adds the connector, and every member shares its key.

To change the key later, remove the connector and add it again
([Add an unlisted connector](https://claude.com/docs/connectors/custom/add-unlisted), accessed 2026-12-27).

## Several Companies at Once

Ask for the financials of up to 10 companies in one question, such as "Compare the revenue of Apple,
Microsoft, and NVIDIA". The client can get them with one call. Each company counts as one call toward
the limits of your plan, also one that fails. If your plan allows fewer than 10 calls per minute or
per day, one call can have only that many companies.
If your account has fewer calls left than your list has companies, ask for fewer companies.

If one company fails, you still get the others. The answer names the company and the reason, so the
client can correct it and ask for this company only.

Segments still need one call per company.

## Old Figures

For some companies, our latest figures are years old. An answer then starts its notes with "These
figures are old" and names the end of the latest period. If the client shows such figures without
this note, ask it for the notes of the answer.

## Companies We Do Not Cover

If no company in our list has the ticker or the CIK that you give, the answer says "We do not cover"
and repeats it. Companies with a similar name can follow. They are other companies, so the client must
not use their figures.

The tools read a short name in capital letters, such as `APPLE`, as a ticker. The right company can then
be one of the companies that follow.

The tools cannot search by LEI, ISIN, FIGI, or CUSIP. If you have only one of these, ask with the ticker
or the name of the company.
