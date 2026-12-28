# Connect Claude to the MCP Server

The MCP server gives an AI client our figures of companies that file with the SEC. It runs in dev
only, at `<api address>/mcp`. To get `<api address>`, do step 1 of
["First Apply"](../../deploy/tofu/README.md#first-apply). Then run `tofu output -raw api_url` in
`deploy/tofu/`. If you cannot read the state, ask a maintainer.
[The design](../design/mcp.md) describes the tools.

A key belongs to one account. Never write a key into a chat, a ticket, or a file of the repository.

## Create a Key

You need an account whose plan has API access. `get_segments` needs a plan with the full history.

1. Sign in on `https://arkadic.dev`. Then open `https://arkadic.dev/account/api-keys`.
2. Select `Create key`. Enter a name such as `Claude`, then confirm.
3. Copy the key into your password manager. The website never shows it again.

If a person who must not have the key sees it, open the same page. Find the row that shows the first
characters of the key, and select `Revoke`. The key can work for 60 more seconds.

## Connect Claude Code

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

## Connect Claude on the Web

1. Open the settings for connectors, and add a custom connector.
2. Enter the address `<api address>/mcp`. Never put the key into the address.
3. Select the sign-in with an API key, sent as `Authorization: Bearer`. Enter the key alone.
   If the dialog offers no API key, select `No sign-in` and open `Request headers`. Pick
   `authorization`, and enter `Bearer `, then the key. If you do not see `Request headers`, open
   `Advanced`.

On a Team or Enterprise plan, an owner adds the connector, and every member shares its key.

To change the key later, remove the connector and add it again
([Add an unlisted connector](https://claude.com/docs/connectors/custom/add-unlisted), accessed 2026-12-27).
