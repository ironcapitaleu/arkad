# Connect Claude to the MCP Server

The MCP server gives an AI client our figures of companies that file with the SEC. It runs in dev
only, at `<api address>/mcp`. `<api address>` is the output `api_url` of `deploy/tofu/`.
[The design](../design/mcp.md) describes the tools.

A key belongs to one account. Never write a key or a login token into a chat, a ticket, or a file of
the repository.

## Create a Key

You need a computer with a browser and a shell, and an account whose plan has API access.
`get_segments` needs a plan with the full history. The website cannot create a key yet, so a request
creates the key.

1. Sign in on `https://arkadic.dev`.
2. Open the developer tools of the browser on that page, then the console. Run this line. It copies
   the login token of your session, which ends after a short time.

   ```js
   copy(JSON.parse(localStorage.getItem(Object.keys(localStorage).find((key) => key.endsWith("-auth-token")))).access_token)
   ```

3. Run this command in a shell, paste the token, and press Enter. The shell does not show the token,
   and its history does not hold it.

   ```bash
   read -rs LOGIN_TOKEN
   ```

4. Create the key.

   ```bash
   curl -sS -X POST "<api address>/v1/account/api-keys" \
     -H "Authorization: Bearer $LOGIN_TOKEN" \
     -H "Content-Type: application/json" \
     -d '{ "name": "Claude" }'
   ```

   If the answer is `401`, the token ended. Do steps 1 to 3 again.

5. Copy the value of `data.key` into your password manager. The server never shows it again.
6. Close the shell, so it forgets the token.

If a person who must not have the key sees it, revoke it with a fresh login token. `data.key_id` of
step 4 names the key:

```bash
curl -sS -X POST "<api address>/v1/account/api-keys/<key_id>/revoke" \
  -H "Authorization: Bearer $LOGIN_TOKEN"
```

## Connect Claude Code

Run this command, paste the key, and press Enter.

```bash
read -rs ARKADIC_API_KEY
```

Then add the server. Claude Code stores the key in its configuration on your computer.

```bash
claude mcp add --transport http arkadic "<api address>/mcp" \
  --header "Authorization: Bearer $ARKADIC_API_KEY"
```

`/mcp` in Claude Code shows the server and its three tools.

## Connect Claude on the Web

1. Open the settings for connectors, and add a custom connector.
2. Enter the address `<api address>/mcp`. Never put the key into the address.
3. Select the sign-in with an API key, sent as `Authorization: Bearer`. Enter the key alone.
   If the dialog shows `Request headers` instead, pick `authorization`, and enter `Bearer `, then the
   key.

On a Team or Enterprise plan, an owner adds the connector, and every member shares its key.

To change the key later, remove the connector and add it again
([Add an unlisted connector](https://claude.com/docs/connectors/custom/add-unlisted), accessed 2026-12-27).
