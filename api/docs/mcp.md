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
| API key | Claude Code, and each client that cannot sign in |

Both ways count toward the same daily limit of the account. The plan of the account must have API
access. `get_segments` needs a plan with the full history.

## Connect With a Sign-In

You need an account on `https://arkadic.dev`. The sign-in is on if the
[OAuth server](../../deploy/README.md#switch-on-the-oauth-server) of the environment is on and
`API_PUBLIC_URL` has a value.

In Claude:

1. Open the settings for connectors, and add a custom connector.
2. Enter the address `<api address>/mcp`. Leave the fields for a client ID and a secret empty.
3. Select `Connect`. Sign in to Arkadic, then select `Allow`.

In ChatGPT:

1. Open the settings for apps and connectors, and turn on the developer mode in the advanced settings.
2. Create a connector with the address `<api address>/mcp` and the authentication `OAuth`.
3. Connect it. Sign in to Arkadic, then select `Allow`.

If the client does not use the tools on its own, name Arkadic in the question.

On the page with `Allow`, check the name and the host of the client. The client can then call `/mcp` and
read the profile of your account, such as the email address. It cannot change the account, and it
cannot read, create, or revoke an API key.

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
