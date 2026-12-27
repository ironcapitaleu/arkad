# Connect Claude to the MCP Server

The MCP server gives an AI client our figures of companies that file with the SEC. It runs in dev
only, at `<api address>/mcp`. To get `<api address>`, do step 1 of
["First Apply"](../../deploy/tofu/README.md#first-apply). Then run `tofu output -raw api_url` in
`deploy/tofu/`. If you cannot read the state, ask a maintainer.
[The design](../design/mcp.md) describes the tools.

A key belongs to one account. Never write a key or a login token into a chat, a ticket, or a file of
the repository.

## Create a Key

You need a computer with a browser and a shell, and an account whose plan has API access.
`get_segments` needs a plan with the full history. The website cannot create a key, so a request
creates it.

1. Sign in on `https://arkadic.dev`.
2. Open the developer tools of the browser on that page, then the console. Run this line. It copies
   the login token of your session, which ends after a short time. If the browser blocks the paste,
   type the words that it asks for, such as `allow pasting`.

   ```js
   copy(JSON.parse(localStorage.getItem(Object.keys(localStorage).find((key) => key.endsWith("-auth-token")))).access_token)
   ```

3. Type this command in a shell, and press Enter. Do not copy it, because a copy replaces the token
   in the clipboard. Then paste the token, and press Enter. The shell does not show the token, and
   its history does not hold it.

   ```bash
   read -rs LOGIN_TOKEN
   ```

   On macOS, type this command instead. It reads the clipboard, because the terminal can cut a long
   line.

   ```bash
   LOGIN_TOKEN="$(pbpaste)"
   ```

4. Create the key.

   ```bash
   curl -sS -X POST "<api address>/v1/account/api-keys" \
     -H "Authorization: Bearer $LOGIN_TOKEN" \
     -H "Content-Type: application/json" \
     -d '{ "name": "Claude" }'
   ```

   If the answer is `401`, the token expired or is incomplete. Do steps 1 to 3 again.

5. Copy the value of `data.key` into your password manager. The server never shows it again.
6. Close the shell, so it forgets the token.

If a person who must not have the key sees it, revoke it. Do steps 1 to 3 again, then list your
keys. The key to revoke starts with its `display_prefix`, and its `revoked_at` is `null`. Copy its
`key_id`.

```bash
curl -sS "<api address>/v1/account/api-keys" -H "Authorization: Bearer $LOGIN_TOKEN"
```

Then revoke the key. If the command prints nothing, the server revoked it. The key can work for 60
more seconds.

```bash
curl -sS -X POST "<api address>/v1/account/api-keys/<key_id>/revoke" \
  -H "Authorization: Bearer $LOGIN_TOKEN"
```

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
