# Mail Templates of Supabase Auth

The two templates are copies of the export of the frontend
([ADR 0038](../../docs/adr/0038-sign-in-mail-with-code-and-link.md), Amendment 1). The frontend
holds their design, as React components in `src/emails/` of
[ironcapitaleu/frontend](https://github.com/ironcapitaleu/frontend) (accessed 2026-12-21).

| File | Supabase template | Sent to |
| ---- | ----------------- | ------- |
| `confirm-sign-up.html` | "Confirm signup" | An email without an account |
| `magic-link.html` | "Magic link" | An email with an account |

Source: `npm run emails:export` on the branch `dev` of the frontend, commit `ef67f0c`.

Do not edit the files by hand. To change a mail, change the component in the frontend, run the
export there, copy both files of `emails-dist/` here, and update the commit above.

The mails load their images and font from `https://arkadic.com/email/`.
