# Trek's Google sign-in

Gmail, Calendar, Drive, Docs, Sheets and Slides sign in as **Trek's own Google client**, so
people press "Sign in with Google" and never make a Cloud project. "Use your own client" stays
as an option on each connection's page, for organisations that let in only their own apps.

## The client

- Google Cloud project **Trek ADE** (`trek-desktop-app`, number 794610601631), owned by the
  developer account that holds Trek's other cloud setup.
- OAuth client: Desktop app "Trek desktop app". Its id is
  `trek_core::mcp_catalog::GOOGLE_TREK_CLIENT_ID` (public by design).
- Google still wants the Desktop client's "secret" at token exchange, even with PKCE (it is not
  secret for an installed app, per Google's own docs). It is **never in the repo**: release
  builds read the GitHub secret `TREK_GOOGLE_CLIENT_SECRET` at compile time
  (`option_env!`, set in `release.yml` and `release-windows.yml`). A build without it (a source
  build, `cargo run`) has no Trek client and asks for the person's own, as before.
- Sign-in is PKCE S256 with a loopback redirect (`http://127.0.0.1:<port>/callback`) in the
  system browser: `trek_agents::mcp_oauth`.
- Microsoft 365 (Outlook and the rest) needs none of this: Softeria's server signs in with its
  own registered public client by device code.

## Consent screen and verification (state on 11 December 2026)

- Audience: External, **In production, unverified**. Until verification passes, Google shows
  "Google hasn't verified this app" (people choose Advanced, then "Go to Trek") and caps the
  app at **100 users for its lifetime**. One is used (the developer account's own test).
- Branding: verified and published (name "Trek", homepage, privacy and terms on
  trekdesktop.com, domain verified in Search Console through Cloudflare).
- Scopes: non-sensitive `calendar.calendarlist.readonly`, `calendar.events.freebusy`,
  `drive.file`; sensitive `calendar.events`, `calendar.events.readonly`, `documents`,
  `spreadsheets`, `presentations`; restricted `drive.readonly`, `gmail.readonly`,
  `gmail.compose`, `gmail.modify`.

### What Google still requires

1. **A demo video on YouTube** showing the consent screen (with the unverified warning) and each
   scope in use in Trek, for the one OAuth client. The Data Access form won't save without its
   link, so the submission can't start before it exists.
2. **The privacy policy's Google section live** at trekdesktop.com/privacy/#google-and-microsoft-accounts
   (the Limited Use statement). It deploys with the site from main.
3. For the **restricted** scopes (Gmail, `drive.readonly`): a yearly **CASA** security assessment
   (Tier 2, by an authorised lab) after Google's review, before restricted access is approved.
   Dropping those scopes (Gmail entirely, Drive to `drive.file`) would avoid CASA; sensitive
   scopes alone need only the review.

### Justifications for the form

Features chosen: Drive "Drive productivity"; Gmail "Email productivity".

**Sensitive (Calendar, Docs, Sheets, Slides).** Trek is a desktop app (macOS, Windows) where a
person runs AI coding and work agents on their own computer. When the user connects Google
Calendar, Docs, Sheets or Slides in Trek's Connections settings, Trek signs them in and hands the
token to Google's own Workspace MCP servers, so an agent the user is chatting with can do what
the user asks: read and create calendar events (calendar.events, calendar.events.readonly), and
read and edit the documents, spreadsheets and presentations the user names (documents,
spreadsheets, presentations). Every action is started by the user's request in the chat and
shown to them; nothing runs in the background. Narrower scopes don't cover these tools: the
Workspace MCP servers require these scopes to read and edit existing files the user points to,
not only files Trek created. Tokens stay on the user's computer (system keychain); Trek has no
server that receives Google data.

**Drive.** Trek is a desktop app where a person works with AI agents on their own computer. When
the user connects Google Drive in Trek's Connections settings, Trek signs them in and hands the
token to Google's own Drive MCP server, so an agent the user is chatting with can find and read
the files the user asks about (for example "summarise the design doc in my Drive") and save new
files (drive.file). drive.readonly is needed because the user asks about files they already have,
which Trek didn't create and which a file picker can't offer inside an agent conversation; Trek
never deletes or shares files. Each read is started by the user's request in the chat and shown
to them. Tokens stay on the user's computer (system keychain); Trek has no server that receives
Drive data, and no Google data is used to train AI models.

**Gmail.** Trek is a desktop app where a person works with AI agents on their own computer. When
the user connects Gmail in Trek's Connections settings, Trek signs them in and hands the token to
Google's own Gmail MCP server, so an agent the user is chatting with can do what the user asks:
search and read their mail (gmail.readonly), draft replies for the user to review and send
(gmail.compose), and label or archive messages the user names (gmail.modify). Every action is
started by the user's request in the chat and shown to them; nothing runs in the background, and
nothing is sent without the user. Narrower scopes don't cover reading existing mail or labelling
it. Tokens stay on the user's computer (system keychain); Trek has no server that receives Gmail
data, doesn't keep mail, and no Google data is used to train AI models.
