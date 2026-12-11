# Integration logos

One tile per server in `trek_core::mcp_catalog`, named by its `id` (`linear.svg`,
`monday.png`), drawn by Settings › Connections and its integrations sheet. Each is a whole
tile with its own background, so it reads the same on every theme.

Where they come from:

- **`.svg` on a brand colour** (Linear, GitHub, Stripe, …): the mark from
  [Simple Icons](https://simpleicons.org) 16.39 (CC0), on the brand colour Simple Icons
  records for it, in white or near-black by contrast.
  Google Cloud's own servers (Cloud Run, GKE, Cloud SQL, Cloud Logging, Firestore) share the
  Google Cloud mark; the MCP project's reference servers (Memory, Time, Sequential
  Thinking) share the Model Context Protocol mark.
- **Password managers** (Settings › Connections › Password managers, and their cards under
  Security & identity in the sheet): `1password.svg` is Simple Icons' 1Password mark on its
  brand colour, as above; Bitwarden and Bitwarden Secrets Manager share `bitwarden.svg`.
- **No tile**: a server whose maker publishes no mark under a licence Trek can use shows its
  initial (the sheet's fallback) rather than an invented logo.
- **Other `.svg`** (Apify, Context7, Customer.io, Exa, Granola, Jam, Manicule, Mux,
  Semgrep, Tavily): the vendor's own icon from its website, framed on a tile where it has none.
- **`.png`**: the vendor's own square icon, from its website or its official GitHub
  organisation's avatar, for vendors that publish no vector icon.

These logos are trademarks of their owners. Trek shows them only to identify the service a
server connects to (nominative use); no affiliation or endorsement is implied, and an owner
may ask for theirs to be removed or replaced at any time.
