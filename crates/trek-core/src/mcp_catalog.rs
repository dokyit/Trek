//! Well-known remote MCP servers, for Settings › Connections and its integrations sheet to add in
//! one click. Every address here is the one its vendor's own documentation gives (`docs`), and
//! was asked what it wants (a sign-in, a token, nothing) on 2026-12-05: each one that signs in
//! answered 401, described its sign-in (RFC 9728, RFC 8414, PKCE S256), and registered Trek as a
//! client the way `trek_agents::mcp_oauth` does; each open one listed its tools to nobody in
//! particular. Nothing in this list is a guess.
//!
//! Left out, and why (2026-12-05): Figma, Canva, Asana, Box, HubSpot, Slack, Smartsheet, Plaid
//! take only clients their vendor registered by hand (or no PKCE, or no OAuth metadata), so
//! Trek can't sign in to them; PayPal's documented addresses answer 404. Figma is reached
//! through Claude Code and Codex instead (Settings › Connections › Apps).
//!
//! Google Workspace (2026-12-05): Google's own servers (`*mcp.googleapis.com/mcp/v1`, GA on
//! 2026-11-24) for Gmail, Drive, Docs, Sheets, Slides and Calendar. Google registers no app by
//! itself, so each signs in as a registered OAuth client ([`Access::OwnClient`], one for all
//! six): Trek's own (2026-12-11, [`GOOGLE_TREK_CLIENT_ID`], in builds given its secret), or one
//! the user makes in Google Cloud, with the steps, as the advanced way. Left out: Forms (Google has no
//! server for it; the open-source `workspace-mcp` calls Forms' API directly, which Google's AI
//! tools terms of 2026-11-24 rule out for agents) and Meet (`meetmcp.googleapis.com` lists no
//! tools).
//!
//! Google Search Console (2026-12-24): Google's own server, live but not in its documentation yet.
//! It lists two tools to anyone, both read-only (the sites, and their search traffic), and its
//! sign-in's metadata (RFC 9728) names the `webmasters` scopes; Trek asks for the read-only one,
//! with the user's own client.
//!
//! Microsoft 365 (2026-12-05): Microsoft's own servers (Work IQ, Agent 365, the Enterprise
//! server) take only work accounts with an admin's consent, an app registered in Entra and
//! Copilot billing, so they aren't listed. Softeria's open-source `ms-365-mcp-server` (MIT,
//! released near daily) runs on this computer with its own registered app, for personal and
//! work accounts alike: Outlook, OneDrive and Excel, and for work or school accounts Teams and
//! SharePoint, each its own server with just its tools ([`Access::DeviceCode`]: Trek runs its
//! sign-in, a code entered at microsoft.com). Left out: Word and PowerPoint, which no server
//! edits (their files only go up and down through OneDrive).
//!
//! Google Colab (2026-12-13): Google's own connector (`github.com/googlecolab/colab-mcp`,
//! Apache-2.0) has no release and no package (the `colab-mcp` on PyPI is someone else's), so it
//! runs from its repository as its README says, but held to the commit whose source was read
//! (b9ab389, 2026-04-01) and, its dependencies being open ranges, to what PyPI had on the day it
//! was tried (`--exclude-newer`; `uvx` doesn't read the repository's lock file). To move it:
//! read the new source, change both, and see [`LateTools`]. What the source does, each tried:
//! - It listens on the loopback alone, on a port the system picks, and opens
//!   `colab.research.google.com/notebooks/empty.ipynb` in the default browser with that port and
//!   a random 128-bit token after the `#`. The page asks (Connect or Cancel) before it connects.
//! - It takes one page at a time, and only with the token and an `Origin` of Colab's two domains:
//!   another website is refused (401 without the token, 403 from elsewhere). A program on this
//!   computer that got hold of the token (it stays in the browser's history, and good until the
//!   connector ends) could make up the origin and stand in for the page: it would be sent what
//!   the agent writes, but not reach the account, which only the page has.
//! - The page gives seven tools, all for the one notebook it shows; none picks the machine, so
//!   the user picks a graphics card in the page. They're there only once it's connected.
//! - Chrome asks before letting the page reach this computer. Safari's engine refuses it.
//!
//! Jupyter (2026-12-13): `jupyter-server-mcp` (BSD-3), the server Jupyter AI's README names as
//! its own and installs. It runs inside the user's JupyterLab, so Trek starts and fetches
//! nothing: the listing is its usual address on this computer. Tried with Jupyter AI 3.3.0 and
//! jupyter-server-mcp 0.4.1: 17 tools, which made a notebook, wrote a cell and ran it. It
//! listens on the loopback alone and refuses another website's `Origin` and `Host`, but asks
//! for no token, so any program on this computer can use it while JupyterLab runs (as it could
//! run Python itself). Its own stdio proxy, which finds the server for the folder it's started
//! in, isn't used: it stops at once in any other folder, Settings' check included.
//!
//! Postgres (2026-12-13): Postgres MCP Pro's last release (0.3.0) needs a version of `pglast`
//! that is gone from PyPI, and `uvx` then takes an old one that can't be held to reading. Its
//! repository is kept up (MIT), so it runs from there, held to the commit that was read
//! (03c9b31, 2026-11-29) and to what PyPI had that day. It reads `DATABASE_URI` and nothing
//! from the folder; it sends nothing anywhere but the database, unless `OPENAI_API_KEY` is set
//! and an agent asks for its `llm` way of tuning indexes. Tried on a database made for it: it
//! listed and read, and refused a delete, a `commit` slipped in before a `drop`, and
//! `pg_read_file`. [`MOVED`] brings along what was added under an older command.
//!
//! The twenty added on 2026-12-13 were each read up on at their maker's documentation and asked
//! the same way. Kaggle and Greptile list their tools to anyone and refuse at the call, so they
//! take a token here (Trek takes an open answer for "no sign-in"). Rootly's address is the one
//! its docs recommend: its other one puts some 280 tools in front of the agent.
//!
//! The rest (2026-12-06): every remote one was asked as Trek asks (`trek_agents::mcp_oauth`'s
//! `listed_servers_let_trek_in_the_way_the_list_says`), and every command is the one its
//! project's README gives, with the runtime it needs ([`RUNTIMES`]). Servers at the user's own
//! address (n8n, Weaviate, Elastic, Snowflake, Databricks) ask for it ([`Goes::Address`]).
//! Left out, and why:
//! - They let in only clients they registered by hand, and say so to Trek (no registration):
//!   Slack, Asana, HubSpot, Zoom, Box, Modal, ngrok, Steel, PagerDuty, ElevenLabs, Checkly,
//!   and Kagi's and MongoDB's hosted servers (their commands are listed instead). Figma turns
//!   registration away (403).
//! - The same, found on 2026-12-13: Discord's hosted server, and CockroachDB (an organisation's
//!   admin must allow each client's address first). PagerDuty, Checkly, Steel, Devin, Overleaf,
//!   Chromatic, Northflank and Sumo Logic now take a client that publishes a page about itself
//!   (a client ID metadata document), which Trek doesn't have yet.
//! - No server of their maker's (2026-12-13): Zotero and Lightning AI (others' projects only);
//!   Modal documents only how to host one there. Stack Overflow's doesn't say how to sign in,
//!   CodeRabbit's sign-in refuses what its own registration gave, and Langfuse takes a pair of
//!   keys as a password.
//! - Salesforce: each org must make an External Client App for the client, with a fixed
//!   callback, and Salesforce doesn't let clients register; a token would last hours.
//! - No sign-in Trek can use: Plaid (client credentials only), Similarweb (its sign-in doesn't
//!   describe itself), Pipedream (its address answers 503), Browserbase (its key goes in the
//!   address, which would leave it in the settings).
//! - No command to run: Telegram (no package; the PyPI name is someone else's), Zendesk,
//!   QuickBooks and Spotify (from source only), Apollo and Storybook (inside one project).
//! - Need a Google OAuth client file and their own first sign-in in a terminal: Google
//!   Analytics, Search Console. Okta signs in on its first start, which a check can't answer.
//! - Superseded: AWS API (AWS says to use the AWS MCP Server, listed, instead).
//! - Already in Trek, so a listing would be a second way to the same thing: Figma (Settings ›
//!   Connections › Apps has its desktop server and its remote one through Claude Code and
//!   Codex) and Paper (Apps); Playwright, Browser MCP and Browser Use (Trek's own browser,
//!   `trek-browser`, drives pages for every agent); Mobile MCP (Trek's Simulator and iPhone
//!   tools); the MCP project's Filesystem, Git and Fetch (every agent reads and writes files,
//!   runs git and fetches pages with its own tools). [`APPS`] and Trek's own servers are kept
//!   apart by a test.

use crate::settings::McpServerConfig;

/// How a listed server lets a client in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    /// A sign-in in the browser (OAuth, with clients registering themselves): Trek does it.
    SignIn,
    /// Nothing: it answers anyone.
    Open,
    /// A token from the user's account, sent as `Authorization: Bearer …`. `from` is the page
    /// that makes one.
    Token { from: &'static str },
    /// A sign-in in the browser as an OAuth client the user made with the vendor (one that
    /// registers no app by itself): `setup` says how, and `scope` is what's asked for.
    OwnClient {
        setup: &'static ClientSetup,
        scope: &'static str,
    },
    /// A server that runs on this computer and signs in itself: Trek runs its `--login`, which
    /// gives a code to enter on the vendor's page.
    DeviceCode,
    /// A server that runs on this computer as the user its vendor's own command line has signed
    /// in (`login`, typed once in a terminal), or with their own credentials.
    Cli { login: &'static str },
    /// A server that runs on this computer and works through a page in the user's browser, as
    /// whoever is signed in there with `account`'s maker.
    Browser { account: &'static str },
}

/// How to make an OAuth client with a vendor, for [`Access::OwnClient`]: one client serves all
/// of that vendor's servers.
#[derive(Debug, PartialEq, Eq)]
pub struct ClientSetup {
    /// Its name in Trek (where the client is kept: `secrets::oauth_client`).
    pub vendor: &'static str,
    /// The vendor's name.
    pub name: &'static str,
    /// The page that makes the client.
    pub console: &'static str,
    /// What to do there, in order.
    pub steps: &'static [&'static str],
    /// For an organisation's account, or anything the steps don't cover.
    pub otherwise: &'static str,
    /// Trek's own client with the vendor, when this build has one: then a sign-in needs nothing
    /// from the user, and their own client is the advanced way.
    pub trek: Option<TrekClient>,
}

/// An OAuth client Trek registered with a vendor itself, for an app on this computer (Google's
/// Desktop app type: it comes back to any port of the loopback, with PKCE). Its ID is public by
/// design. Google still wants the secret at the token exchange, though for such a client it
/// says the secret can't be kept and isn't treated as one; it isn't in the source: release
/// builds get it from the repository's `TREK_GOOGLE_CLIENT_SECRET` (`.github/workflows`), and a
/// build without it has no client of Trek's, only the user's own.
#[derive(Debug, PartialEq, Eq)]
pub struct TrekClient {
    pub id: &'static str,
    pub secret: &'static str,
}

impl ClientSetup {
    /// Trek's own client with this vendor, when this build has one. In a test build there's
    /// none unless the test asks for one ([`with_trek_clients_for_tests`]), whatever the build
    /// was given.
    #[cfg(not(any(test, feature = "test-support")))]
    pub fn trek_client(&'static self) -> Option<&'static TrekClient> {
        self.trek.as_ref()
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn trek_client(&'static self) -> Option<&'static TrekClient> {
        static TEST: TrekClient = TrekClient {
            id: "trek-test.apps.googleusercontent.com",
            secret: "trek-test-secret",
        };
        TREK_CLIENTS_FOR_TESTS
            .with(|on| on.get())
            .then_some(&TEST)
            .filter(|_| std::ptr::eq(self, &GOOGLE))
    }
}

#[cfg(any(test, feature = "test-support"))]
thread_local! {
    static TREK_CLIENTS_FOR_TESTS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Test builds: give Google's Workspace servers a client of Trek's (a stand-in) on this
/// thread, or take it away again.
#[cfg(any(test, feature = "test-support"))]
pub fn with_trek_clients_for_tests(on: bool) {
    TREK_CLIENTS_FOR_TESTS.with(|c| c.set(on));
}

/// `id` with `secret`, when the build was given one.
const fn built_in(id: &'static str, secret: Option<&'static str>) -> Option<TrekClient> {
    match secret {
        Some(secret) if !secret.is_empty() => Some(TrekClient { id, secret }),
        _ => None,
    }
}

/// Trek's Google client: the Desktop app client "Trek desktop app", marked for an AI-powered
/// agent, in the Google Cloud project `trek-desktop-app` (Trek's development account). Its
/// consent screen asks for Workspace's scopes alone, so it signs in to Gmail, Drive, Docs,
/// Sheets, Slides and Calendar; Google Cloud's own servers ([`GOOGLE_CLOUD`]) work in the
/// user's own project and keep their own client.
pub const GOOGLE_TREK_CLIENT_ID: &str =
    "794610601631-cqof5aqg1nvn7b8i5k082quns2ke8nf0.apps.googleusercontent.com";

/// Google Cloud's OAuth clients, as Google's own guide to its Workspace MCP servers gives them
/// (developers.google.com/workspace/guides/configure-mcp-servers): a Desktop app client, which
/// comes back to any port of this computer, marked for an AI-powered agent (without that Google
/// turns its tokens down).
pub static GOOGLE: ClientSetup = ClientSetup {
    vendor: "google",
    name: "Google",
    console: "https://console.cloud.google.com/auth/overview/personal?apis=ws,wsmcp,tasksmcp&clientType=desktop&isAgent=true",
    steps: &[
        "Open Google Cloud's personal setup, and pick a project or create one. A client made there lets in only the Google account that made it.",
        "Name the client and keep \u{201c}Use this client for an AI-powered agent\u{201d} ticked. Agree to the policy and continue: Google turns on the Workspace APIs and their MCP servers, and makes a Desktop app client.",
        "Copy the client's ID and secret into the fields below.",
    ],
    otherwise: "For a Workspace organisation's account: make a Desktop app client at console.cloud.google.com/auth/clients/create, tick \u{201c}Use this client for an AI-powered agent\u{201d}, and turn on each server's two APIs (gmailmcp.googleapis.com and gmail.googleapis.com, and so on for Drive, Docs, Sheets, Slides and Calendar).",
    trek: built_in(
        GOOGLE_TREK_CLIENT_ID,
        option_env!("TREK_GOOGLE_CLIENT_SECRET"),
    ),
};

/// Google Cloud's OAuth clients, for its own MCP servers (BigQuery, Cloud Run, …; their
/// addresses are `https://<service>.googleapis.com/mcp`): the same Desktop app client as
/// Workspace's, so one client serves both, in a project where each server is turned on.
pub static GOOGLE_CLOUD: ClientSetup = ClientSetup {
    vendor: "google",
    name: "Google",
    console: "https://console.cloud.google.com/auth/clients/create",
    steps: &[
        "In the Google Cloud project you work in, make an OAuth client of type Desktop app (the one you made for Google Workspace will do, if it's in that project).",
        "Turn on the product's API in that project, which turns on its MCP server too: gcloud services enable bigquery.googleapis.com --project=PROJECT_ID (or run, logging, container, sqladmin, firestore).",
        "Copy the client's ID and secret into the fields below.",
    ],
    otherwise: "Your Google account needs the MCP Tool User role (roles/mcp.toolUser) in the project, as well as a role for the product itself (BigQuery User, Cloud Run Viewer, and so on).",
    trek: None,
};

/// Google's OAuth clients, for Search Console's own MCP server: the same Desktop app client as the
/// others, in a project with the Search Console API turned on. Trek's client doesn't ask for it.
pub static GOOGLE_SEARCH: ClientSetup = ClientSetup {
    vendor: "google",
    name: "Google",
    console: "https://console.cloud.google.com/auth/clients/create",
    steps: &[
        "In a Google Cloud project of yours, make an OAuth client of type Desktop app (the one you made for Google Workspace or Google Cloud will do).",
        "Turn on the Search Console API in that project: console.cloud.google.com/apis/library/searchconsole.googleapis.com.",
        "Copy the client's ID and secret into the fields below, then sign in with the Google account that has your site in Search Console. On Google's page, tick \u{201c}View Search Console data\u{201d}: it starts unticked.",
    ],
    otherwise: "While the project's consent screen is in testing, add your account as a test user; Google then ends the sign-in after 7 days. Published, it lasts. In a Workspace organisation, choose Internal.",
    trek: None,
};

impl Access {
    /// How it lets Trek in, in a few words.
    pub fn words(self) -> &'static str {
        match self {
            Access::SignIn => "Signs in in your browser",
            Access::Open => "No sign-in needed",
            Access::Token { .. } => "Takes a token from your account",
            Access::OwnClient { .. } => "Signs in with a client you make",
            Access::DeviceCode => "Signs in with a code in your browser",
            Access::Cli { .. } => "Uses your command line's sign-in",
            Access::Browser { .. } => "Uses your browser's sign-in",
        }
    }
}

/// What a listed server is for: the integrations sheet's sections.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Category {
    Code,
    Cloud,
    Databases,
    Ai,
    Docs,
    Browsers,
    Mobile,
    Work,
    Google,
    Microsoft,
    Design,
    Comms,
    Sales,
    Business,
    Analytics,
    Monitoring,
    Security,
    Automation,
    Essentials,
}

impl Category {
    /// Every category, in the sheet's order.
    pub const ALL: [Category; 19] = [
        Category::Code,
        Category::Cloud,
        Category::Databases,
        Category::Ai,
        Category::Docs,
        Category::Browsers,
        Category::Mobile,
        Category::Work,
        Category::Google,
        Category::Microsoft,
        Category::Design,
        Category::Comms,
        Category::Sales,
        Category::Business,
        Category::Analytics,
        Category::Monitoring,
        Category::Security,
        Category::Automation,
        Category::Essentials,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Category::Code => "Code & CI",
            Category::Cloud => "Cloud & infra",
            Category::Databases => "Databases",
            Category::Ai => "AI & search",
            Category::Docs => "Docs & knowledge",
            Category::Browsers => "Browsers & testing",
            Category::Mobile => "Mobile",
            Category::Work => "Work & projects",
            Category::Google => "Google Workspace",
            Category::Microsoft => "Microsoft 365",
            Category::Design => "Design & content",
            Category::Comms => "Comms & meetings",
            Category::Sales => "CRM & support",
            Category::Business => "Payments & finance",
            Category::Analytics => "Analytics & marketing",
            Category::Monitoring => "Monitoring",
            Category::Security => "Security & identity",
            Category::Automation => "Automation",
            Category::Essentials => "Essentials",
        }
    }

    /// The listed servers in it, in the list's order.
    pub fn entries(self) -> impl Iterator<Item = &'static Entry> {
        ENTRIES.iter().filter(move |e| e.category == self)
    }
}

/// One listed server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    /// The name its server gets in Trek (and in agents' tool names: `mcp__linear__…`).
    pub id: &'static str,
    /// Its name as its vendor writes it.
    pub name: &'static str,
    /// Its address; for one that runs on this computer, the command line that starts it.
    pub url: &'static str,
    /// What agents do with it, in a line.
    pub about: &'static str,
    pub access: Access,
    /// The vendor's page that gives `url`.
    pub docs: &'static str,
    pub category: Category,
    /// What else its page says that the user may need: another region's address.
    pub note: Option<&'static str>,
    /// What the user fills in before it's added: a key, a folder, their own server's address.
    pub asks: &'static [Ask],
}

/// Something a listed server needs from the user before it's added.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ask {
    /// What it is, as its field's label.
    pub label: &'static str,
    pub goes: Goes,
    /// An example, shown in the empty field.
    pub hint: &'static str,
    /// A key or a password: kept in the Keychain, and shown as dots.
    pub secret: bool,
    /// It may be left empty.
    pub optional: bool,
}

/// Where what the user fills in goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Goes {
    /// The environment variable the command is started with.
    Env(&'static str),
    /// After the command's words, behind this flag (or as it is, when it's empty).
    Arg(&'static str),
    /// The server's address: one of the user's own (their organisation's, their cluster's).
    /// `url` then shows its shape.
    Address,
    /// A header sent with each request, after `prefix` (`Bearer `).
    Header {
        name: &'static str,
        prefix: &'static str,
    },
}

impl Ask {
    /// A key kept in the Keychain and handed over as the environment variable `var`.
    pub const fn key(label: &'static str, var: &'static str) -> Ask {
        Ask {
            label,
            goes: Goes::Env(var),
            hint: "",
            secret: true,
            optional: false,
        }
    }

    /// A setting handed over as the environment variable `var`.
    pub const fn env(label: &'static str, var: &'static str, hint: &'static str) -> Ask {
        Ask {
            label,
            goes: Goes::Env(var),
            hint,
            secret: false,
            optional: false,
        }
    }

    /// An argument after the command (behind `flag`, unless it's empty).
    pub const fn arg(label: &'static str, flag: &'static str, hint: &'static str) -> Ask {
        Ask {
            label,
            goes: Goes::Arg(flag),
            hint,
            secret: false,
            optional: false,
        }
    }

    /// The address of the user's own server.
    pub const fn address(hint: &'static str) -> Ask {
        Ask {
            label: "Your server's address",
            goes: Goes::Address,
            hint,
            secret: false,
            optional: false,
        }
    }

    /// A token sent as `Authorization: <prefix><token>`.
    pub const fn bearer(label: &'static str, prefix: &'static str) -> Ask {
        Ask {
            label,
            goes: Goes::Header {
                name: "Authorization",
                prefix,
            },
            hint: "",
            secret: true,
            optional: false,
        }
    }

    /// Whether it says which computer the server talks to, and so where a key given along with it
    /// goes.
    pub fn names_host(&self) -> bool {
        match self.goes {
            Goes::Address => true,
            Goes::Env(var) => ["_URL", "_URI", "_ADDR", "_HOST", "_DOMAIN"]
                .iter()
                .any(|end| var.ends_with(end)),
            Goes::Arg(_) | Goes::Header { .. } => false,
        }
    }

    /// Whether it says which program on this computer is run.
    pub fn names_program(&self) -> bool {
        self.goes == Goes::Env("DBT_PATH")
    }

    /// The same, but it may be left empty.
    pub const fn or_not(self) -> Ask {
        Ask {
            optional: true,
            ..self
        }
    }
}

/// What a command that runs on this computer is started with, and where to get it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Runtime {
    /// Its name, as its maker writes it.
    pub name: &'static str,
    /// The program a listed command starts with.
    pub program: &'static str,
    /// The page that installs it.
    pub install: &'static str,
}

/// Every program a listed command starts with.
pub const RUNTIMES: &[Runtime] = &[
    Runtime {
        name: "Node.js",
        program: "npx",
        install: "https://nodejs.org/en/download",
    },
    Runtime {
        name: "uv",
        program: "uvx",
        install: "https://docs.astral.sh/uv/getting-started/installation/",
    },
    Runtime {
        name: "Docker",
        program: "docker",
        install: "https://docs.docker.com/desktop/",
    },
    Runtime {
        name: "Bun",
        program: "bunx",
        install: "https://bun.sh/docs/installation",
    },
    Runtime {
        name: "flyctl",
        program: "fly",
        install: "https://fly.io/docs/flyctl/install/",
    },
    Runtime {
        name: "Xcode",
        program: "xcrun",
        install: "https://developer.apple.com/xcode/",
    },
];

/// The ones Settings › Connections shows beside the user's own, before the whole list.
/// What Settings › Connections › Apps connects (by its name and address), which the list must
/// not offer again.
pub const APPS: &[(&str, &str)] = &[
    ("paper", crate::paper::URL),
    ("figma", crate::settings::FIGMA_DESKTOP_URL),
    ("figma", crate::settings::FIGMA_REMOTE_URL),
];

pub const FEATURED: [&str; 6] = ["linear", "notion", "github", "sentry", "stripe", "supabase"];

pub const ENTRIES: &[Entry] = &[
    Entry {
        id: "github",
        name: "GitHub",
        url: "https://api.githubcopilot.com/mcp/",
        about: "Work with repositories, issues, pull requests and workflows.",
        access: Access::Token {
            from: "https://github.com/settings/personal-access-tokens",
        },
        docs: "https://github.com/github/github-mcp-server",
        category: Category::Code,
        asks: &[Ask::bearer("Personal access token", "Bearer ")],
        note: None,
    },
    Entry {
        id: "gitlab",
        name: "GitLab",
        url: "https://gitlab.com/api/v4/mcp",
        about: "Work with projects, issues, merge requests and pipelines on GitLab.com.",
        access: Access::SignIn,
        docs: "https://docs.gitlab.com/user/model_context_protocol/mcp_server/",
        category: Category::Code,
        asks: &[],
        note: Some("For a GitLab of your own, add the server at your instance's /api/v4/mcp."),
    },
    Entry {
        id: "sentry",
        name: "Sentry",
        url: "https://mcp.sentry.dev/mcp",
        about: "Search errors, look into performance and triage issues.",
        access: Access::SignIn,
        docs: "https://mcp.sentry.dev",
        category: Category::Monitoring,
        asks: &[],
        note: None,
    },
    Entry {
        id: "vercel",
        name: "Vercel",
        url: "https://mcp.vercel.com",
        about: "See deployments, read build logs and search Vercel's docs.",
        access: Access::SignIn,
        docs: "https://vercel.com/docs/agent-resources/vercel-mcp",
        category: Category::Cloud,
        asks: &[],
        note: None,
    },
    Entry {
        id: "netlify",
        name: "Netlify",
        url: "https://mcp.netlify.com/mcp",
        about: "Create, deploy and manage sites, forms and environment variables.",
        access: Access::SignIn,
        docs: "https://docs.netlify.com/build/build-with-ai/netlify-mcp-server/",
        category: Category::Cloud,
        asks: &[],
        note: None,
    },
    Entry {
        id: "cloudflare",
        name: "Cloudflare",
        url: "https://mcp.cloudflare.com/mcp",
        about: "Work with your account through Cloudflare's API.",
        access: Access::SignIn,
        docs: "https://developers.cloudflare.com/agents/model-context-protocol/cloudflare/servers-for-cloudflare/",
        category: Category::Cloud,
        asks: &[],
        note: None,
    },
    Entry {
        id: "render",
        name: "Render",
        url: "https://mcp.render.com/mcp",
        about: "Create services and databases, and read their logs and metrics.",
        access: Access::Token {
            from: "https://dashboard.render.com/u/settings#api-keys",
        },
        docs: "https://render.com/docs/mcp-server",
        category: Category::Cloud,
        asks: &[Ask::bearer("API key", "Bearer ")],
        note: None,
    },
    Entry {
        id: "railway",
        name: "Railway",
        url: "https://mcp.railway.com",
        about: "Deploy projects, manage services and variables, and read logs.",
        access: Access::SignIn,
        docs: "https://docs.railway.com/reference/mcp-server",
        category: Category::Cloud,
        asks: &[],
        note: None,
    },
    Entry {
        id: "heroku",
        name: "Heroku",
        url: "https://mcp.heroku.com/mcp",
        about: "Manage apps, dynos, add-ons and logs on Heroku.",
        access: Access::SignIn,
        docs: "https://devcenter.heroku.com/articles/heroku-remote-mcp-server",
        category: Category::Cloud,
        asks: &[],
        note: None,
    },
    Entry {
        id: "digitalocean",
        name: "DigitalOcean",
        url: "https://mcp.digitalocean.com/mcp",
        about: "Manage apps, droplets, databases and more across DigitalOcean.",
        access: Access::SignIn,
        docs: "https://docs.digitalocean.com/reference/mcp/configure-mcp/",
        category: Category::Cloud,
        asks: &[],
        note: None,
    },
    Entry {
        id: "supabase",
        name: "Supabase",
        url: "https://mcp.supabase.com/mcp",
        about: "Manage projects, run SQL and read logs.",
        access: Access::SignIn,
        docs: "https://supabase.com/docs/guides/ai-tools/mcp",
        category: Category::Databases,
        asks: &[],
        note: None,
    },
    Entry {
        id: "neon",
        name: "Neon",
        url: "https://mcp.neon.tech/mcp",
        about: "Create Postgres projects and branches, run SQL and plan migrations.",
        access: Access::SignIn,
        docs: "https://neon.com/docs/ai/neon-mcp-server",
        category: Category::Databases,
        asks: &[],
        note: None,
    },
    Entry {
        id: "prisma",
        name: "Prisma",
        url: "https://mcp.prisma.io/mcp",
        about: "Create and manage Prisma Postgres databases and backups.",
        access: Access::SignIn,
        docs: "https://www.prisma.io/docs/postgres/integrations/mcp-server",
        category: Category::Databases,
        asks: &[],
        note: None,
    },
    Entry {
        id: "planetscale",
        name: "PlanetScale",
        url: "https://mcp.pscale.dev/mcp/planetscale",
        about: "Query databases, read schemas and look into slow queries.",
        access: Access::SignIn,
        docs: "https://planetscale.com/docs/connect/mcp",
        category: Category::Databases,
        asks: &[],
        note: None,
    },
    Entry {
        id: "buildkite",
        name: "Buildkite",
        url: "https://mcp.buildkite.com/mcp",
        about: "Read pipelines, builds, jobs and logs, and start builds.",
        access: Access::SignIn,
        docs: "https://buildkite.com/docs/apis/mcp-server/remote/configuring-ai-tools",
        category: Category::Code,
        asks: &[],
        note: None,
    },
    Entry {
        id: "semgrep",
        name: "Semgrep",
        url: "https://semgrep.dev/api/mcp",
        about: "Scan code for security issues and read your Semgrep findings.",
        access: Access::SignIn,
        docs: "https://docs.semgrep.dev/mcp/authentication",
        category: Category::Code,
        asks: &[],
        note: None,
    },
    Entry {
        id: "launchdarkly",
        name: "LaunchDarkly",
        url: "https://mcp.launchdarkly.com/mcp",
        about: "Create, change and clean up feature flags.",
        access: Access::SignIn,
        docs: "https://launchdarkly.com/docs/home/getting-started/mcp-hosted",
        category: Category::Code,
        asks: &[],
        note: None,
    },
    Entry {
        id: "jam",
        name: "Jam",
        url: "https://mcp.jam.dev/mcp",
        about: "Read bug reports with their console logs, network calls and steps.",
        access: Access::SignIn,
        docs: "https://jam.dev/docs/debug-a-jam/mcp",
        category: Category::Code,
        asks: &[],
        note: None,
    },
    Entry {
        id: "mux",
        name: "Mux",
        url: "https://mcp.mux.com",
        about: "Upload and manage video and live streams, and read their analytics.",
        access: Access::SignIn,
        docs: "https://www.mux.com/docs/integrations/mcp-server",
        category: Category::Design,
        asks: &[],
        note: None,
    },
    Entry {
        id: "context7",
        name: "Context7",
        url: "https://mcp.context7.com/mcp",
        about: "Current documentation and examples for the libraries you use.",
        access: Access::Open,
        docs: "https://context7.com/docs/resources/all-clients",
        category: Category::Docs,
        asks: &[],
        note: None,
    },
    Entry {
        id: "deepwiki",
        name: "DeepWiki",
        url: "https://mcp.deepwiki.com/mcp",
        about: "Ask questions about any public GitHub repository.",
        access: Access::Open,
        docs: "https://docs.devin.ai/work-with-devin/deepwiki-mcp",
        category: Category::Docs,
        asks: &[],
        note: None,
    },
    Entry {
        id: "microsoftlearn",
        name: "Microsoft Learn",
        url: "https://learn.microsoft.com/api/mcp",
        about: "Search and read Microsoft's official documentation and code samples.",
        access: Access::Open,
        docs: "https://learn.microsoft.com/en-us/training/support/mcp",
        category: Category::Docs,
        asks: &[],
        note: None,
    },
    Entry {
        id: "awsknowledge",
        name: "AWS Knowledge",
        url: "https://knowledge-mcp.global.api.aws",
        about: "Search AWS documentation, and check what's offered in each region.",
        access: Access::Open,
        docs: "https://awslabs.github.io/mcp/servers/aws-knowledge-mcp-server",
        category: Category::Docs,
        asks: &[],
        note: None,
    },
    Entry {
        id: "cloudflaredocs",
        name: "Cloudflare Docs",
        url: "https://docs.mcp.cloudflare.com/mcp",
        about: "Search Cloudflare's developer documentation.",
        access: Access::Open,
        docs: "https://developers.cloudflare.com/agents/model-context-protocol/cloudflare/servers-for-cloudflare/",
        category: Category::Docs,
        asks: &[],
        note: None,
    },
    Entry {
        id: "huggingface",
        name: "Hugging Face",
        url: "https://huggingface.co/mcp",
        about: "Look up models, datasets and Spaces on the Hugging Face Hub.",
        access: Access::Open,
        docs: "https://huggingface.co/docs/hub/hf-mcp-server",
        category: Category::Ai,
        asks: &[],
        note: None,
    },
    Entry {
        id: "exa",
        name: "Exa",
        url: "https://mcp.exa.ai/mcp",
        about: "Search the web and read pages, made for agents.",
        access: Access::Open,
        docs: "https://docs.exa.ai/reference/exa-mcp",
        category: Category::Ai,
        asks: &[],
        note: None,
    },
    Entry {
        id: "tavily",
        name: "Tavily",
        url: "https://mcp.tavily.com/mcp/",
        about: "Search the web, and extract and crawl pages.",
        access: Access::SignIn,
        docs: "https://docs.tavily.com/documentation/mcp",
        category: Category::Ai,
        asks: &[],
        note: None,
    },
    Entry {
        id: "apify",
        name: "Apify",
        url: "https://mcp.apify.com",
        about: "Run Apify's ready-made scrapers and crawlers, and read their results.",
        access: Access::SignIn,
        docs: "https://docs.apify.com/platform/integrations/mcp",
        category: Category::Ai,
        asks: &[],
        note: None,
    },
    Entry {
        id: "linear",
        name: "Linear",
        url: "https://mcp.linear.app/mcp",
        about: "Find, create and update issues, projects and comments.",
        access: Access::SignIn,
        docs: "https://linear.app/docs/mcp",
        category: Category::Work,
        asks: &[],
        note: None,
    },
    Entry {
        id: "notion",
        name: "Notion",
        url: "https://mcp.notion.com/mcp",
        about: "Read and edit the pages and databases you can reach.",
        access: Access::SignIn,
        docs: "https://developers.notion.com/guides/mcp/get-started-with-mcp",
        category: Category::Work,
        asks: &[],
        note: None,
    },
    Entry {
        id: "atlassian",
        name: "Atlassian",
        url: "https://mcp.atlassian.com/v2/mcp",
        about: "Search and update Jira issues and Confluence pages.",
        access: Access::SignIn,
        docs: "https://support.atlassian.com/atlassian-ai-gateway/docs/get-started-with-the-atlassian-remote-mcp-server/",
        category: Category::Work,
        asks: &[],
        note: None,
    },
    Entry {
        id: "monday",
        name: "monday.com",
        url: "https://mcp.monday.com/mcp",
        about: "Read and update boards, items and updates in monday.com.",
        access: Access::SignIn,
        docs: "https://developer.monday.com/api-reference/docs/compatible-mcp-clients",
        category: Category::Work,
        asks: &[],
        note: None,
    },
    Entry {
        id: "clickup",
        name: "ClickUp",
        url: "https://mcp.clickup.com/mcp",
        about: "Find, create and update tasks, docs and comments.",
        access: Access::SignIn,
        docs: "https://developer.clickup.com/docs/connect-an-ai-assistant-to-clickups-mcp-server",
        category: Category::Work,
        asks: &[],
        note: None,
    },
    Entry {
        id: "airtable",
        name: "Airtable",
        url: "https://mcp.airtable.com/mcp",
        about: "Read and change records, tables and bases.",
        access: Access::SignIn,
        docs: "https://support.airtable.com/docs/using-the-airtable-mcp-server",
        category: Category::Work,
        asks: &[],
        note: None,
    },
    Entry {
        id: "todoist",
        name: "Todoist",
        url: "https://ai.todoist.net/mcp",
        about: "Add, find and complete tasks and projects.",
        access: Access::SignIn,
        docs: "https://www.todoist.com/help/articles/connect-todoist-to-an-ai-assistant-xMSzFfHng",
        category: Category::Work,
        asks: &[],
        note: None,
    },
    Entry {
        id: "plane",
        name: "Plane",
        url: "https://mcp.plane.so/http/mcp",
        about: "Work with projects, work items, cycles and modules in Plane.",
        access: Access::SignIn,
        docs: "https://developers.plane.so/dev-tools/mcp-server",
        category: Category::Work,
        asks: &[],
        note: None,
    },
    Entry {
        id: "dropbox",
        name: "Dropbox",
        url: "https://mcp.dropbox.com/mcp",
        about: "Search, read and organise your Dropbox files.",
        access: Access::SignIn,
        docs: "https://help.dropbox.com/integrations/connect-dropbox-mcp-server",
        category: Category::Work,
        asks: &[],
        note: None,
    },
    Entry {
        id: "guru",
        name: "Guru",
        url: "https://mcp.api.getguru.com/mcp",
        about: "Search your team's verified knowledge and answer from it.",
        access: Access::SignIn,
        docs: "https://help.getguru.com/docs/connecting-gurus-mcp-server",
        category: Category::Docs,
        asks: &[],
        note: None,
    },
    Entry {
        id: "calcom",
        name: "Cal.com",
        url: "https://mcp.cal.com/mcp",
        about: "See availability, and book, move and cancel meetings.",
        access: Access::SignIn,
        docs: "https://cal.com/docs/mcp-server",
        category: Category::Work,
        asks: &[],
        note: None,
    },
    Entry {
        id: "zapier",
        name: "Zapier",
        url: "https://mcp.zapier.com/api/v1/connect",
        about: "Run actions in the thousands of apps your Zapier account connects.",
        access: Access::SignIn,
        docs: "https://docs.zapier.com/mcp/get-started/connect/other",
        category: Category::Automation,
        asks: &[],
        note: None,
    },
    Entry {
        id: "webflow",
        name: "Webflow",
        url: "https://mcp.webflow.com/mcp",
        about: "Edit sites, pages and CMS collections in Webflow.",
        access: Access::SignIn,
        docs: "https://developers.webflow.com/mcp/reference/getting-started",
        category: Category::Design,
        asks: &[],
        note: Some(
            "For a workspace hosted in the EU, add the server at https://mcp.eu.webflow.com/mcp.",
        ),
    },
    Entry {
        id: "framer",
        name: "Framer",
        url: "https://mcp.framer.com/mcp",
        about: "Read and edit Framer projects: pages, components and CMS.",
        access: Access::SignIn,
        docs: "https://www.framer.com/developers/mcp",
        category: Category::Design,
        asks: &[],
        note: None,
    },
    Entry {
        id: "wix",
        name: "Wix",
        url: "https://mcp.wix.com/mcp",
        about: "Build and manage Wix sites, and search Wix's docs.",
        access: Access::SignIn,
        docs: "https://dev.wix.com/docs/sdk/articles/use-the-wix-mcp/about-the-wix-mcp",
        category: Category::Design,
        asks: &[],
        note: None,
    },
    Entry {
        id: "miro",
        name: "Miro",
        url: "https://mcp.miro.com/",
        about: "Read boards and make diagrams, docs and tables on them.",
        access: Access::SignIn,
        docs: "https://developers.miro.com/docs/connecting-miro-mcp-to-ai-coding-tools",
        category: Category::Design,
        asks: &[],
        note: None,
    },
    Entry {
        id: "lucid",
        name: "Lucid",
        url: "https://mcp.lucid.app/mcp",
        about: "Find, read and make diagrams in Lucidchart and Lucidspark.",
        access: Access::SignIn,
        docs: "https://help.lucid.co/hc/en-us/articles/42578801807508",
        category: Category::Design,
        asks: &[],
        note: None,
    },
    Entry {
        id: "gamma",
        name: "Gamma",
        url: "https://mcp.gamma.app/mcp",
        about: "Make presentations, documents and web pages in Gamma.",
        access: Access::SignIn,
        docs: "https://developers.gamma.app/docs/mcp",
        category: Category::Design,
        asks: &[],
        note: None,
    },
    Entry {
        id: "sanity",
        name: "Sanity",
        url: "https://mcp.sanity.io",
        about: "Query and edit content, and work with schemas and releases.",
        access: Access::SignIn,
        docs: "https://www.sanity.io/docs/compute-and-ai/mcp-server",
        category: Category::Design,
        asks: &[],
        note: None,
    },
    Entry {
        id: "contentful",
        name: "Contentful",
        url: "https://mcp.contentful.com/mcp",
        about: "Read and edit entries, assets and content types.",
        access: Access::SignIn,
        docs: "https://www.contentful.com/developers/docs/tools/mcp-server/",
        category: Category::Design,
        asks: &[],
        note: Some(
            "For a space hosted in the EU, add the server at https://mcp.eu.contentful.com/mcp.",
        ),
    },
    Entry {
        id: "stripe",
        name: "Stripe",
        url: "https://mcp.stripe.com",
        about: "Look up customers, payments and products, and search Stripe's docs.",
        access: Access::SignIn,
        docs: "https://docs.stripe.com/mcp",
        category: Category::Business,
        asks: &[],
        note: None,
    },
    Entry {
        id: "square",
        name: "Square",
        url: "https://mcp.squareup.com/mcp",
        about: "Work with payments, orders, catalog and customers in Square.",
        access: Access::SignIn,
        docs: "https://developer.squareup.com/docs/mcp",
        category: Category::Business,
        asks: &[],
        note: None,
    },
    Entry {
        id: "mercury",
        name: "Mercury",
        url: "https://mcp.mercury.com/mcp",
        about: "Read your Mercury accounts, balances and transactions.",
        access: Access::SignIn,
        docs: "https://docs.mercury.com/docs/connecting-mercury-mcp",
        category: Category::Business,
        asks: &[],
        note: None,
    },
    Entry {
        id: "ramp",
        name: "Ramp",
        url: "https://mcp.ramp.com/mcp",
        about: "Look into spend, cards, bills and reimbursements in Ramp.",
        access: Access::SignIn,
        docs: "https://docs.ramp.com/developer-api/v1/ramp-mcp",
        category: Category::Business,
        asks: &[],
        note: None,
    },
    Entry {
        id: "dodopayments",
        name: "Dodo Payments",
        url: "https://mcp.dodopayments.com/mcp",
        about: "Manage products, payments, subscriptions and customers.",
        access: Access::SignIn,
        docs: "https://docs.dodopayments.com/developer-resources/mcp-server",
        category: Category::Business,
        asks: &[],
        note: None,
    },
    Entry {
        id: "attio",
        name: "Attio",
        url: "https://mcp.attio.com/mcp",
        about: "Search and update people, companies and deals in your CRM.",
        access: Access::SignIn,
        docs: "https://docs.attio.com/mcp/overview",
        category: Category::Sales,
        asks: &[],
        note: None,
    },
    Entry {
        id: "close",
        name: "Close",
        url: "https://mcp.close.com/mcp",
        about: "Find and update leads, contacts and opportunities in Close.",
        access: Access::SignIn,
        docs: "https://developer.close.com/mcp",
        category: Category::Sales,
        asks: &[],
        note: None,
    },
    Entry {
        id: "grafana",
        name: "Grafana",
        url: "https://mcp.grafana.com/mcp",
        about: "Query dashboards, metrics, logs and alerts in Grafana Cloud.",
        access: Access::SignIn,
        docs: "https://grafana.com/docs/grafana-cloud/ai-tools/mcp-servers/cloud-mcp/",
        category: Category::Monitoring,
        asks: &[],
        note: None,
    },
    Entry {
        id: "datadog",
        name: "Datadog",
        url: "https://mcp.datadoghq.com/v1/mcp",
        about: "Search logs, metrics, traces, monitors and incidents.",
        access: Access::SignIn,
        docs: "https://docs.datadoghq.com/mcp_server/setup/",
        category: Category::Monitoring,
        asks: &[],
        note: Some(
            "This is Datadog's US1 site. For another site (EU, US3, US5, AP1, …), add the server at that site's address.",
        ),
    },
    Entry {
        id: "posthog",
        name: "PostHog",
        url: "https://mcp.posthog.com/mcp",
        about: "Query product analytics, and manage feature flags and experiments.",
        access: Access::SignIn,
        docs: "https://posthog.com/docs/model-context-protocol",
        category: Category::Analytics,
        asks: &[],
        note: None,
    },
    Entry {
        id: "axiom",
        name: "Axiom",
        url: "https://mcp.axiom.co/mcp",
        about: "Query your event data and logs with APL.",
        access: Access::SignIn,
        docs: "https://axiom.co/docs/console/intelligence/mcp-server",
        category: Category::Monitoring,
        asks: &[],
        note: None,
    },
    Entry {
        id: "amplitude",
        name: "Amplitude",
        url: "https://mcp.amplitude.com/mcp",
        about: "Search and query charts, dashboards, experiments and cohorts.",
        access: Access::SignIn,
        docs: "https://amplitude.com/docs/amplitude-ai/amplitude-mcp",
        category: Category::Analytics,
        asks: &[],
        note: None,
    },
    Entry {
        id: "mixpanel",
        name: "Mixpanel",
        url: "https://mcp.mixpanel.com/mcp",
        about: "Query events, funnels and retention, and read your reports.",
        access: Access::SignIn,
        docs: "https://docs.mixpanel.com/docs/features/mcp",
        category: Category::Analytics,
        asks: &[],
        note: None,
    },
    Entry {
        id: "honeycomb",
        name: "Honeycomb",
        url: "https://mcp.honeycomb.io/mcp",
        about: "Query traces and events, and read boards, SLOs and triggers.",
        access: Access::SignIn,
        docs: "https://docs.honeycomb.io/integrations/mcp/configuration-guide/",
        category: Category::Monitoring,
        asks: &[],
        note: Some(
            "For a team in Honeycomb's EU region, add the server at https://mcp.eu1.honeycomb.io/mcp.",
        ),
    },
    Entry {
        id: "newrelic",
        name: "New Relic",
        url: "https://mcp.newrelic.com/mcp/",
        about: "Query telemetry with NRQL, and look into alerts and entities.",
        access: Access::SignIn,
        docs: "https://docs.newrelic.com/docs/agentic-ai/mcp/setup/",
        category: Category::Monitoring,
        asks: &[],
        note: Some(
            "For New Relic's EU region, add the server at https://mcp.eu.newrelic.com/mcp/.",
        ),
    },
    Entry {
        id: "incidentio",
        name: "incident.io",
        url: "https://mcp.incident.io/mcp",
        about: "Look into incidents, alerts and on-call schedules.",
        access: Access::SignIn,
        docs: "https://docs.incident.io/ai/remote-mcp",
        category: Category::Monitoring,
        asks: &[],
        note: None,
    },
    Entry {
        id: "intercom",
        name: "Intercom",
        url: "https://mcp.intercom.com/mcp",
        about: "Search conversations, contacts and help articles.",
        access: Access::SignIn,
        docs: "https://developers.intercom.com/docs/guides/mcp",
        category: Category::Sales,
        asks: &[],
        note: None,
    },
    Entry {
        id: "resend",
        name: "Resend",
        url: "https://mcp.resend.com/mcp",
        about: "Send email, and manage domains, contacts and broadcasts.",
        access: Access::SignIn,
        docs: "https://resend.com/docs/knowledge-base/mcp-server",
        category: Category::Comms,
        asks: &[],
        note: None,
    },
    Entry {
        id: "granola",
        name: "Granola",
        url: "https://mcp.granola.ai/mcp",
        about: "Search your meeting notes and transcripts.",
        access: Access::SignIn,
        docs: "https://docs.granola.ai/help-center/sharing/integrations/mcp",
        category: Category::Comms,
        asks: &[],
        note: None,
    },
    Entry {
        id: "fireflies",
        name: "Fireflies",
        url: "https://api.fireflies.ai/mcp",
        about: "Search meeting transcripts, summaries and action items.",
        access: Access::SignIn,
        docs: "https://docs.fireflies.ai/getting-started/mcp-configuration",
        category: Category::Comms,
        asks: &[],
        note: None,
    },
    Entry {
        id: "searchconsole",
        name: "Search Console",
        url: "https://searchconsole.googleapis.com/mcp",
        about: "Your sites' clicks, searches and pages in Google Search, for SEO.",
        access: Access::OwnClient {
            setup: &GOOGLE_SEARCH,
            scope: "https://www.googleapis.com/auth/webmasters.readonly",
        },
        docs: "https://developers.google.com/webmaster-tools",
        category: Category::Analytics,
        asks: &[],
        note: None,
    },
    Entry {
        id: "manicule",
        name: "Manicule",
        url: "https://api.manicule.com/mcp",
        about: "See how AI models describe and recommend your product, and improve it.",
        access: Access::SignIn,
        docs: "https://manicule.com/connect.md",
        category: Category::Analytics,
        asks: &[],
        note: None,
    },
    Entry {
        id: "gmail",
        name: "Gmail",
        url: "https://gmailmcp.googleapis.com/mcp/v1",
        about: "Search, read and draft mail, and sort it with labels.",
        access: Access::OwnClient {
            setup: &GOOGLE,
            scope: "https://www.googleapis.com/auth/gmail.modify",
        },
        docs: "https://developers.google.com/workspace/guides/configure-mcp-servers",
        category: Category::Google,
        asks: &[],
        note: None,
    },
    Entry {
        id: "googledrive",
        name: "Google Drive",
        url: "https://drivemcp.googleapis.com/mcp/v1",
        about: "Find, read and create files in your Drive.",
        access: Access::OwnClient {
            setup: &GOOGLE,
            scope: "https://www.googleapis.com/auth/drive.readonly https://www.googleapis.com/auth/drive.file",
        },
        docs: "https://developers.google.com/workspace/guides/configure-mcp-servers",
        category: Category::Google,
        asks: &[],
        note: None,
    },
    Entry {
        id: "googledocs",
        name: "Google Docs",
        url: "https://docsmcp.googleapis.com/mcp/v1",
        about: "Read documents and write into them.",
        access: Access::OwnClient {
            setup: &GOOGLE,
            scope: "https://www.googleapis.com/auth/documents",
        },
        docs: "https://developers.google.com/workspace/guides/configure-mcp-servers",
        category: Category::Google,
        asks: &[],
        note: None,
    },
    Entry {
        id: "googlesheets",
        name: "Google Sheets",
        url: "https://sheetsmcp.googleapis.com/mcp/v1",
        about: "Read and update spreadsheets, their sheets and cells.",
        access: Access::OwnClient {
            setup: &GOOGLE,
            scope: "https://www.googleapis.com/auth/spreadsheets",
        },
        docs: "https://developers.google.com/workspace/guides/configure-mcp-servers",
        category: Category::Google,
        asks: &[],
        note: None,
    },
    Entry {
        id: "googleslides",
        name: "Google Slides",
        url: "https://slidesmcp.googleapis.com/mcp/v1",
        about: "Read presentations and build slides.",
        access: Access::OwnClient {
            setup: &GOOGLE,
            scope: "https://www.googleapis.com/auth/presentations",
        },
        docs: "https://developers.google.com/workspace/guides/configure-mcp-servers",
        category: Category::Google,
        asks: &[],
        note: None,
    },
    Entry {
        id: "googlecalendar",
        name: "Google Calendar",
        url: "https://calendarmcp.googleapis.com/mcp/v1",
        about: "See your calendars, find free time and manage events.",
        access: Access::OwnClient {
            setup: &GOOGLE,
            scope: "https://www.googleapis.com/auth/calendar.calendarlist.readonly https://www.googleapis.com/auth/calendar.events",
        },
        docs: "https://developers.google.com/workspace/guides/configure-mcp-servers",
        category: Category::Google,
        asks: &[],
        note: None,
    },
    Entry {
        id: "outlook",
        name: "Outlook",
        url: "npx -y @softeria/ms-365-mcp-server --preset outlook",
        about: "Read and send mail, and manage your calendar and contacts.",
        access: Access::DeviceCode,
        docs: "https://github.com/Softeria/ms-365-mcp-server",
        category: Category::Microsoft,
        asks: &[],
        note: None,
    },
    Entry {
        id: "onedrive",
        name: "OneDrive",
        url: "npx -y @softeria/ms-365-mcp-server --preset onedrive",
        about: "Find, upload, move and share files in OneDrive.",
        access: Access::DeviceCode,
        docs: "https://github.com/Softeria/ms-365-mcp-server",
        category: Category::Microsoft,
        asks: &[],
        note: None,
    },
    Entry {
        id: "excel",
        name: "Excel",
        url: "npx -y @softeria/ms-365-mcp-server --preset excel",
        about: "Read and edit workbooks in OneDrive: ranges, tables, charts.",
        access: Access::DeviceCode,
        docs: "https://github.com/Softeria/ms-365-mcp-server",
        category: Category::Microsoft,
        asks: &[],
        note: None,
    },
    Entry {
        id: "teams",
        name: "Teams",
        url: "npx -y @softeria/ms-365-mcp-server --org-mode --preset teams",
        about: "Read and send chats and channel messages, and plan meetings.",
        access: Access::DeviceCode,
        docs: "https://github.com/Softeria/ms-365-mcp-server",
        category: Category::Microsoft,
        asks: &[],
        note: Some("For a work or school account only: its admin may need to approve the app."),
    },
    Entry {
        id: "sharepoint",
        name: "SharePoint",
        url: "npx -y @softeria/ms-365-mcp-server --org-mode --enabled-tools sharepoint",
        about: "Search sites, and read and edit their lists and items.",
        access: Access::DeviceCode,
        docs: "https://github.com/Softeria/ms-365-mcp-server",
        category: Category::Microsoft,
        asks: &[],
        note: Some("For a work or school account only: its admin may need to approve the app."),
    },
    Entry {
        id: "customerio",
        name: "Customer.io",
        url: "https://mcp.customer.io/mcp",
        about: "Work with campaigns, segments, people and messaging metrics.",
        access: Access::SignIn,
        docs: "https://docs.customer.io/ai/mcp-server/",
        category: Category::Analytics,
        asks: &[],
        note: None,
    },
    Entry {
        id: "braintrust",
        name: "Braintrust",
        url: "https://api.braintrust.dev/mcp",
        about: "Query experiments, logs and evals of your AI app.",
        access: Access::SignIn,
        docs: "https://docs.braintrust.dev/integrations/developer-tools/mcp",
        category: Category::Ai,
        note: None,
        asks: &[],
    },
    Entry {
        id: "brightdata",
        name: "Bright Data",
        url: "https://mcp.brightdata.com/mcp",
        about: "Search the web and scrape pages without being blocked.",
        access: Access::SignIn,
        docs: "https://github.com/brightdata/brightdata-mcp",
        category: Category::Ai,
        note: None,
        asks: &[],
    },
    Entry {
        id: "fal",
        name: "fal",
        url: "https://mcp.fal.ai/mcp-relay",
        about: "Run fal's image, video and audio models.",
        access: Access::SignIn,
        docs: "https://fal.ai/docs/documentation/setting-up/mcp",
        category: Category::Ai,
        note: None,
        asks: &[],
    },
    Entry {
        id: "firecrawl",
        name: "Firecrawl",
        url: "https://mcp.firecrawl.dev/v2/mcp-oauth",
        about: "Scrape, crawl and search the web into clean Markdown.",
        access: Access::SignIn,
        docs: "https://docs.firecrawl.dev/mcp-server",
        category: Category::Ai,
        note: None,
        asks: &[],
    },
    Entry {
        id: "jina",
        name: "Jina AI",
        url: "https://mcp.jina.ai/v1",
        about: "Read pages as Markdown and search the web or arXiv.",
        access: Access::Open,
        docs: "https://github.com/jina-ai/MCP",
        category: Category::Ai,
        note: Some("An API key from jina.ai, added as a Bearer header, raises its limits."),
        asks: &[],
    },
    Entry {
        id: "perplexity",
        name: "Perplexity",
        url: "https://api.perplexity.ai/mcp",
        about: "Ask the web and get answers with sources.",
        access: Access::SignIn,
        docs: "https://docs.perplexity.ai/docs/getting-started/integrations/mcp-server",
        category: Category::Ai,
        note: None,
        asks: &[],
    },
    Entry {
        id: "replicate",
        name: "Replicate",
        url: "https://mcp.replicate.com/mcp",
        about: "Find and run models on Replicate.",
        access: Access::SignIn,
        docs: "https://replicate.com/docs/reference/mcp",
        category: Category::Ai,
        note: None,
        asks: &[],
    },
    Entry {
        id: "vapi",
        name: "Vapi",
        url: "https://mcp.vapi.ai/mcp",
        about: "Build and manage voice agents, calls and phone numbers.",
        access: Access::SignIn,
        docs: "https://docs.vapi.ai/sdk/mcp-server",
        category: Category::Ai,
        note: None,
        asks: &[],
    },
    Entry {
        id: "algolia",
        name: "Algolia",
        url: "https://mcp.algolia.com/mcp",
        about: "Search your indices and read analytics and settings.",
        access: Access::SignIn,
        docs: "https://www.algolia.com/doc/guides/model-context-protocol/productivity-mcp",
        category: Category::Ai,
        note: Some("An admin turns it on for the application first."),
        asks: &[],
    },
    Entry {
        id: "ahrefs",
        name: "Ahrefs",
        url: "https://api.ahrefs.com/mcp/mcp",
        about: "Look up backlinks, keywords and site metrics.",
        access: Access::SignIn,
        docs: "https://docs.ahrefs.com/en/mcp/docs/introduction",
        category: Category::Analytics,
        note: None,
        asks: &[],
    },
    Entry {
        id: "bitly",
        name: "Bitly",
        url: "https://api-ssl.bitly.com/v4/mcp",
        about: "Shorten links and read their clicks.",
        access: Access::SignIn,
        docs: "https://dev.bitly.com/bitly-mcp/",
        category: Category::Analytics,
        note: None,
        asks: &[],
    },
    Entry {
        id: "buffer",
        name: "Buffer",
        url: "https://mcp.buffer.com/mcp",
        about: "Draft, schedule and review social posts.",
        access: Access::SignIn,
        docs: "https://developers.buffer.com/guides/mcp-setup.html",
        category: Category::Analytics,
        note: None,
        asks: &[],
    },
    Entry {
        id: "hex",
        name: "Hex",
        url: "https://app.hex.tech/mcp",
        about: "Search projects and ask questions of your data in Hex.",
        access: Access::SignIn,
        docs: "https://learn.hex.tech/docs/api-integrations/mcp-server",
        category: Category::Analytics,
        note: Some("For a Hex of your own, add the server at your Hex address's /mcp."),
        asks: &[],
    },
    Entry {
        id: "kit",
        name: "Kit",
        url: "https://app.kit.com/mcp",
        about: "Manage subscribers, tags, broadcasts and sequences.",
        access: Access::SignIn,
        docs: "https://developers.kit.com/mcp/kit-mcp",
        category: Category::Analytics,
        note: None,
        asks: &[],
    },
    Entry {
        id: "semrush",
        name: "Semrush",
        url: "https://mcp.semrush.com/v2/mcp",
        about: "Research keywords, domains and competitors.",
        access: Access::SignIn,
        docs: "https://developer.semrush.com/api/v3/introduction/semrush-mcp/",
        category: Category::Analytics,
        note: None,
        asks: &[],
    },
    Entry {
        id: "wordpresscom",
        name: "WordPress.com",
        url: "https://public-api.wordpress.com/wpcom/v2/mcp/v1",
        about: "Write posts and manage your WordPress.com sites.",
        access: Access::SignIn,
        docs: "https://developer.wordpress.com/docs/mcp/",
        category: Category::Design,
        note: None,
        asks: &[],
    },
    Entry {
        id: "make",
        name: "Make",
        url: "https://mcp.make.com",
        about: "Run and build Make scenarios.",
        access: Access::SignIn,
        docs: "https://developers.make.com/mcp-server",
        category: Category::Automation,
        note: None,
        asks: &[],
    },
    Entry {
        id: "pulumi",
        name: "Pulumi",
        url: "https://mcp.ai.pulumi.com/mcp",
        about: "Look at stacks, resources and deployments in Pulumi Cloud.",
        access: Access::SignIn,
        docs: "https://www.pulumi.com/docs/ai/guides/set-up-mcp-server/",
        category: Category::Cloud,
        note: None,
        asks: &[],
    },
    Entry {
        id: "gitguardian",
        name: "GitGuardian",
        url: "https://mcp.gitguardian.com/mcp",
        about: "Scan for leaked secrets and work through incidents.",
        access: Access::SignIn,
        docs: "https://github.com/GitGuardian/ggmcp",
        category: Category::Security,
        note: Some(
            "For GitGuardian's EU region, add the server at https://mcp.eu1.gitguardian.com/mcp.",
        ),
        asks: &[],
    },
    Entry {
        id: "postman",
        name: "Postman",
        url: "https://mcp.postman.com/mcp",
        about: "Work with your collections, environments and APIs.",
        access: Access::SignIn,
        docs: "https://learning.postman.com/docs/reference/postman-api/postman-mcp-server/overview/",
        category: Category::Code,
        note: Some("For Postman's EU region, add the server at https://mcp.eu.postman.com/mcp."),
        asks: &[],
    },
    Entry {
        id: "socket",
        name: "Socket",
        url: "https://mcp.socket.dev/",
        about: "Check open-source packages for supply-chain risk.",
        access: Access::SignIn,
        docs: "https://docs.socket.dev/docs/remote-socket-mcp",
        category: Category::Security,
        note: None,
        asks: &[],
    },
    Entry {
        id: "pipedrive",
        name: "Pipedrive",
        url: "https://mcp.pipedrive.ai/mcp",
        about: "Work with deals, contacts and activities.",
        access: Access::SignIn,
        docs: "https://www.pipedrive.com/en/features/mcp-server",
        category: Category::Sales,
        note: None,
        asks: &[],
    },
    Entry {
        id: "appwrite",
        name: "Appwrite",
        url: "https://mcp.appwrite.io/",
        about: "Manage Appwrite projects, databases, storage and users.",
        access: Access::SignIn,
        docs: "https://appwrite.io/docs/tooling/ai/mcp-servers",
        category: Category::Databases,
        note: None,
        asks: &[],
    },
    Entry {
        id: "clickhouse",
        name: "ClickHouse",
        url: "https://mcp.clickhouse.cloud/mcp",
        about: "Query your ClickHouse Cloud services.",
        access: Access::SignIn,
        docs: "https://clickhouse.com/docs/products/cloud/features/ai-ml/mcp/remote-mcp",
        category: Category::Databases,
        note: None,
        asks: &[],
    },
    Entry {
        id: "instantdb",
        name: "InstantDB",
        url: "https://mcp.instantdb.com/mcp",
        about: "Manage Instant apps, their schema and permissions.",
        access: Access::SignIn,
        docs: "https://www.instantdb.com/docs/using-llms",
        category: Category::Databases,
        note: None,
        asks: &[],
    },
    Entry {
        id: "motherduck",
        name: "MotherDuck",
        url: "https://api.motherduck.com/mcp",
        about: "Query DuckDB databases in MotherDuck.",
        access: Access::SignIn,
        docs: "https://motherduck.com/docs/sql-reference/mcp/",
        category: Category::Databases,
        note: None,
        asks: &[],
    },
    Entry {
        id: "upstash",
        name: "Upstash",
        url: "https://mcp.upstash.com/mcp",
        about: "Manage Upstash Redis databases and run commands.",
        access: Access::SignIn,
        docs: "https://upstash.com/docs/redis/sdks/mcp",
        category: Category::Databases,
        note: None,
        asks: &[],
    },
    Entry {
        id: "canva",
        name: "Canva",
        url: "https://mcp.canva.com/mcp",
        about: "Create, search and edit designs in Canva.",
        access: Access::SignIn,
        docs: "https://www.canva.com/help/mcp-agent-setup/",
        category: Category::Design,
        note: None,
        asks: &[],
    },
    Entry {
        id: "cloudinary",
        name: "Cloudinary",
        url: "https://asset-management.mcp.cloudinary.com/mcp",
        about: "Upload, search, transform and organise media.",
        access: Access::SignIn,
        docs: "https://cloudinary.com/documentation/cloudinary_llm_mcp",
        category: Category::Design,
        note: None,
        asks: &[],
    },
    Entry {
        id: "mapbox",
        name: "Mapbox",
        url: "https://mcp.mapbox.com/mcp",
        about: "Geocode places, find routes and draw static maps.",
        access: Access::SignIn,
        docs: "https://github.com/mapbox/mcp-server",
        category: Category::Design,
        note: None,
        asks: &[],
    },
    Entry {
        id: "readwise",
        name: "Readwise",
        url: "https://mcp2.readwise.io/mcp",
        about: "Search your highlights and Reader documents.",
        access: Access::SignIn,
        docs: "https://readwise.io/mcp",
        category: Category::Docs,
        note: None,
        asks: &[],
    },
    Entry {
        id: "ref",
        name: "Ref",
        url: "https://api.ref.tools/mcp",
        about: "Search up-to-date docs for APIs and libraries.",
        access: Access::SignIn,
        docs: "https://docs.ref.tools/context/install/index",
        category: Category::Docs,
        note: None,
        asks: &[],
    },
    Entry {
        id: "supermemory",
        name: "Supermemory",
        url: "https://mcp.supermemory.ai/mcp",
        about: "Save and recall memories across your agents.",
        access: Access::SignIn,
        docs: "https://supermemory.ai/docs/supermemory-mcp/mcp",
        category: Category::Docs,
        note: None,
        asks: &[],
    },
    Entry {
        id: "grepapp",
        name: "grep.app",
        url: "https://mcp.grep.app",
        about: "Search code across a million public GitHub repositories.",
        access: Access::Open,
        docs: "https://vercel.com/blog/grep-a-million-github-repositories-via-mcp",
        category: Category::Docs,
        note: None,
        asks: &[],
    },
    Entry {
        id: "openaidocs",
        name: "OpenAI docs",
        url: "https://developers.openai.com/mcp",
        about: "Search OpenAI's developer documentation.",
        access: Access::Open,
        docs: "https://developers.openai.com/learn/docs-mcp",
        category: Category::Docs,
        note: None,
        asks: &[],
    },
    Entry {
        id: "twiliodocs",
        name: "Twilio docs",
        url: "https://mcp.twilio.com/docs",
        about: "Search Twilio's documentation.",
        access: Access::Open,
        docs: "https://www.twilio.com/docs/ai/mcp",
        category: Category::Docs,
        note: None,
        asks: &[],
    },
    Entry {
        id: "clerk",
        name: "Clerk",
        url: "https://mcp.clerk.com/mcp",
        about: "Get Clerk SDK snippets and answers from its docs.",
        access: Access::Open,
        docs: "https://clerk.com/docs/guides/ai/mcp/clerk-mcp-server",
        category: Category::Security,
        note: None,
        asks: &[],
    },
    Entry {
        id: "expo",
        name: "Expo",
        url: "https://mcp.expo.dev/mcp",
        about: "Run EAS builds and submissions, and search Expo's docs.",
        access: Access::SignIn,
        docs: "https://docs.expo.dev/eas/ai/mcp/",
        category: Category::Mobile,
        note: None,
        asks: &[],
    },
    Entry {
        id: "betterstack",
        name: "Better Stack",
        url: "https://mcp.betterstack.com",
        about: "Query logs and metrics, and look at monitors and incidents.",
        access: Access::SignIn,
        docs: "https://betterstack.com/docs/getting-started/integrations/mcp/",
        category: Category::Monitoring,
        note: Some("For read-only access, add the server at https://mcp.betterstack.com/readonly."),
        asks: &[],
    },
    Entry {
        id: "rootly",
        name: "Rootly",
        url: "https://mcp.rootly.com/mcp-codemode",
        about: "Work with incidents, on-call schedules and alerts in Rootly.",
        access: Access::SignIn,
        docs: "https://docs.rootly.com/integrations/mcp-server",
        category: Category::Monitoring,
        note: None,
        asks: &[],
    },
    Entry {
        id: "logfire",
        name: "Logfire",
        url: "https://logfire-us.pydantic.dev/mcp",
        about: "Query traces, logs and metrics in Pydantic Logfire.",
        access: Access::SignIn,
        docs: "https://pydantic.dev/docs/logfire/guides/mcp-server/",
        category: Category::Monitoring,
        note: Some(
            "For Logfire's EU region, add the server at https://logfire-eu.pydantic.dev/mcp.",
        ),
        asks: &[],
    },
    Entry {
        id: "vanta",
        name: "Vanta",
        url: "https://mcp.vanta.com/mcp",
        about: "Review compliance tests, controls and documents.",
        access: Access::SignIn,
        docs: "https://developer.vanta.com/docs/vanta-mcp",
        category: Category::Security,
        note: None,
        asks: &[],
    },
    Entry {
        id: "statsig",
        name: "Statsig",
        url: "https://api.statsig.com/v3/mcp",
        about: "Look into feature gates, experiments and metrics in Statsig.",
        access: Access::SignIn,
        docs: "https://docs.statsig.com/integrations/mcp/overview",
        category: Category::Analytics,
        note: Some(
            "Sign-in makes a personal API key, which your organisation's owner must allow. It can do what you can.",
        ),
        asks: &[],
    },
    Entry {
        id: "mermaid",
        name: "Mermaid",
        url: "https://mcp.mermaid.ai/mcp",
        about: "Check and draw Mermaid diagrams, and keep them in your account.",
        access: Access::SignIn,
        docs: "https://mermaid.ai/docs/ai/mcp-server",
        category: Category::Design,
        note: Some("A free Mermaid account will do."),
        asks: &[],
    },
    Entry {
        id: "paddle",
        name: "Paddle",
        url: "https://mcp.paddle.com/mcp",
        about: "Manage products, prices, customers and subscriptions.",
        access: Access::SignIn,
        docs: "https://developer.paddle.com/sdks/ai/paddle-mcp",
        category: Category::Business,
        note: None,
        asks: &[],
    },
    Entry {
        id: "paypal",
        name: "PayPal",
        url: "https://mcp.paypal.com/mcp",
        about: "Create invoices, orders and refunds, and read transactions.",
        access: Access::SignIn,
        docs: "https://developer.paypal.com/ai-tools/mcp-server",
        category: Category::Business,
        note: None,
        asks: &[],
    },
    Entry {
        id: "polar",
        name: "Polar",
        url: "https://mcp.polar.sh/mcp/polar-mcp",
        about: "Manage products, customers, orders and subscriptions.",
        access: Access::SignIn,
        docs: "https://polar.sh/docs/integrate/mcp",
        category: Category::Business,
        note: Some(
            "For Polar's sandbox, add the server at https://mcp.polar.sh/mcp/polar-sandbox.",
        ),
        asks: &[],
    },
    Entry {
        id: "productboard",
        name: "Productboard",
        url: "https://mcp.productboard.com",
        about: "Read and organise notes, features and insights.",
        access: Access::SignIn,
        docs: "https://developer.productboard.com/reference/mcp-server",
        category: Category::Work,
        note: Some("An admin turns it on under Settings › Integrations first."),
        asks: &[],
    },
    Entry {
        id: "retool",
        name: "Retool",
        url: "https://mcp.retool.com/mcp",
        about: "Find and work with your Retool apps, workflows and data.",
        access: Access::SignIn,
        docs: "https://docs.retool.com/org-users/guides/mcp",
        category: Category::Work,
        note: None,
        asks: &[],
    },
    Entry {
        id: "workos",
        name: "WorkOS",
        url: "https://mcp.workos.com/mcp",
        about: "Manage users, organisations and SSO in WorkOS.",
        access: Access::SignIn,
        docs: "https://workos.com/docs/mcp",
        category: Category::Security,
        note: None,
        asks: &[],
    },
    Entry {
        id: "browserstack",
        name: "BrowserStack",
        url: "https://mcp.browserstack.com/mcp",
        about: "Test on real browsers and devices, and run test suites.",
        access: Access::SignIn,
        docs: "https://github.com/browserstack/mcp-server",
        category: Category::Browsers,
        note: None,
        asks: &[],
    },
    Entry {
        id: "claudedocs",
        name: "Claude docs",
        url: "https://platform.claude.com/docs/mcp",
        about: "Search Anthropic's Claude Platform documentation.",
        access: Access::Open,
        docs: "https://code.claude.com/docs/en/mcp",
        category: Category::Docs,
        note: None,
        asks: &[],
    },
    Entry {
        id: "bigquery",
        name: "BigQuery",
        url: "https://bigquery.googleapis.com/mcp",
        about: "Query datasets and look at tables and jobs.",
        access: Access::OwnClient {
            setup: &GOOGLE_CLOUD,
            scope: "https://www.googleapis.com/auth/bigquery",
        },
        docs: "https://docs.cloud.google.com/mcp/supported-products",
        category: Category::Databases,
        note: None,
        asks: &[],
    },
    Entry {
        id: "cloudsql",
        name: "Cloud SQL",
        url: "https://sqladmin.googleapis.com/mcp",
        about: "Manage Cloud SQL instances and databases.",
        access: Access::OwnClient {
            setup: &GOOGLE_CLOUD,
            scope: "https://www.googleapis.com/auth/cloudsql",
        },
        docs: "https://docs.cloud.google.com/mcp/supported-products",
        category: Category::Databases,
        note: None,
        asks: &[],
    },
    Entry {
        id: "firestore",
        name: "Firestore",
        url: "https://firestore.googleapis.com/mcp",
        about: "Read and write Firestore documents.",
        access: Access::OwnClient {
            setup: &GOOGLE_CLOUD,
            scope: "https://www.googleapis.com/auth/cloud-platform",
        },
        docs: "https://docs.cloud.google.com/mcp/supported-products",
        category: Category::Databases,
        note: None,
        asks: &[],
    },
    Entry {
        id: "cloudrun",
        name: "Cloud Run",
        url: "https://run.googleapis.com/mcp",
        about: "Deploy and manage Cloud Run services.",
        access: Access::OwnClient {
            setup: &GOOGLE_CLOUD,
            scope: "https://www.googleapis.com/auth/run",
        },
        docs: "https://docs.cloud.google.com/mcp/supported-products",
        category: Category::Cloud,
        note: None,
        asks: &[],
    },
    Entry {
        id: "gke",
        name: "GKE",
        url: "https://container.googleapis.com/mcp",
        about: "Look at and manage Kubernetes Engine clusters.",
        access: Access::OwnClient {
            setup: &GOOGLE_CLOUD,
            scope: "https://www.googleapis.com/auth/container",
        },
        docs: "https://docs.cloud.google.com/mcp/supported-products",
        category: Category::Cloud,
        note: None,
        asks: &[],
    },
    Entry {
        id: "gcplogging",
        name: "Cloud Logging",
        url: "https://logging.googleapis.com/mcp",
        about: "Search and read your Google Cloud logs.",
        access: Access::OwnClient {
            setup: &GOOGLE_CLOUD,
            scope: "https://www.googleapis.com/auth/logging.admin",
        },
        docs: "https://docs.cloud.google.com/mcp/supported-products",
        category: Category::Monitoring,
        note: None,
        asks: &[],
    },
    Entry {
        id: "revenuecat",
        name: "RevenueCat",
        url: "https://mcp.revenuecat.ai/mcp",
        about: "Look at subscriptions, products, offerings and charts.",
        access: Access::Token {
            from: "https://app.revenuecat.com/",
        },
        docs: "https://www.revenuecat.com/docs/tools/mcp",
        category: Category::Mobile,
        note: None,
        asks: &[Ask::bearer("Secret API key (v2)", "Bearer ")],
    },
    Entry {
        id: "tinybird",
        name: "Tinybird",
        url: "https://mcp.tinybird.co",
        about: "Query your Tinybird data sources and endpoints.",
        access: Access::Token {
            from: "https://cloud.tinybird.co/tokens",
        },
        docs: "https://www.tinybird.co/docs/forward/query-data/mcp",
        category: Category::Databases,
        note: None,
        asks: &[Ask::bearer("Token", "Bearer ")],
    },
    Entry {
        id: "circleci",
        name: "CircleCI",
        url: "https://mcp.circleci.com/v1/mcp",
        about: "Find failed builds, read their logs and rerun workflows.",
        access: Access::SignIn,
        docs: "https://github.com/CircleCI-Public/mcp-server-circleci",
        category: Category::Code,
        note: None,
        asks: &[],
    },
    Entry {
        id: "claudecodedocs",
        name: "Claude Code docs",
        url: "https://code.claude.com/docs/mcp",
        about: "Search the Claude Code documentation.",
        access: Access::Open,
        docs: "https://code.claude.com/docs/en/mcp-quickstart",
        category: Category::Docs,
        note: None,
        asks: &[],
    },
    Entry {
        id: "n8n",
        name: "n8n",
        url: "https://<your-instance>/mcp-server/http",
        about: "Run the workflows your n8n instance offers to agents.",
        access: Access::Token {
            from: "https://docs.n8n.io/connect/connect-to-n8n-mcp-server",
        },
        docs: "https://docs.n8n.io/connect/connect-to-n8n-mcp-server",
        category: Category::Automation,
        note: Some(
            "Turn it on in your instance's Settings › Instance-level MCP, which shows its address and token.",
        ),
        asks: &[
            Ask::address("https://n8n.example.com/mcp-server/http"),
            Ask::bearer("Its MCP token", "Bearer "),
        ],
    },
    Entry {
        id: "weaviate",
        name: "Weaviate",
        url: "https://<your-cluster>/v1/mcp",
        about: "Search and manage collections in your Weaviate vector database.",
        access: Access::Token {
            from: "https://docs.weaviate.io/weaviate/configuration/mcp-server",
        },
        docs: "https://docs.weaviate.io/weaviate/configuration/mcp-server",
        category: Category::Databases,
        note: Some("Weaviate 1.37.1 or later, started with MCP_SERVER_ENABLED=true."),
        asks: &[
            Ask::address("https://my-cluster.weaviate.cloud/v1/mcp"),
            Ask::bearer("API key", "Bearer "),
        ],
    },
    Entry {
        id: "elastic",
        name: "Elastic",
        url: "https://<your-kibana>/api/agent_builder/mcp",
        about: "Search your Elasticsearch data through Kibana's Agent Builder.",
        access: Access::Token {
            from: "https://www.elastic.co/docs/explore-analyze/ai-features/agent-builder/mcp-server",
        },
        docs: "https://www.elastic.co/docs/explore-analyze/ai-features/agent-builder/mcp-server",
        category: Category::Databases,
        note: None,
        asks: &[
            Ask::address(
                "https://my-deployment.kb.us-east-1.aws.elastic.cloud/api/agent_builder/mcp",
            ),
            Ask::bearer("API key", "ApiKey "),
        ],
    },
    Entry {
        id: "snowflake",
        name: "Snowflake",
        url: "https://<account>.snowflakecomputing.com/api/v2/databases/<db>/schemas/<schema>/mcp-servers/<name>",
        about: "Query Snowflake through an MCP server you create in it.",
        access: Access::Token {
            from: "https://docs.snowflake.com/en/user-guide/snowflake-cortex/cortex-agents-mcp",
        },
        docs: "https://docs.snowflake.com/en/user-guide/snowflake-cortex/cortex-agents-mcp",
        category: Category::Databases,
        note: Some("Create the server in Snowflake first, with CREATE MCP SERVER."),
        asks: &[
            Ask::address(
                "https://myorg-myaccount.snowflakecomputing.com/api/v2/databases/DB/schemas/PUBLIC/mcp-servers/MY_SERVER",
            ),
            Ask::bearer("Programmatic access token", "Bearer "),
        ],
    },
    Entry {
        id: "databricks",
        name: "Databricks",
        url: "https://<your-workspace>/api/2.0/mcp/sql",
        about: "Run SQL, Genie and vector search in your Databricks workspace.",
        access: Access::Token {
            from: "https://docs.databricks.com/aws/en/agents/mcp-tools/built-in-mcp-services",
        },
        docs: "https://docs.databricks.com/aws/en/agents/mcp-tools/built-in-mcp-services",
        category: Category::Databases,
        note: Some(
            "Genie, Vector Search and Unity Catalog functions have their own addresses under /api/2.0/mcp/.",
        ),
        asks: &[
            Ask::address("https://dbc-1234.cloud.databricks.com/api/2.0/mcp/sql"),
            Ask::bearer("Personal access token", "Bearer "),
        ],
    },
    Entry {
        id: "brave",
        name: "Brave Search",
        url: "npx -y @brave/brave-search-mcp-server --transport stdio",
        about: "Search the web, news, images and videos with Brave.",
        access: Access::Token {
            from: "https://api-dashboard.search.brave.com/app/keys",
        },
        docs: "https://github.com/brave/brave-search-mcp-server",
        category: Category::Ai,
        note: None,
        asks: &[Ask::key("API key", "BRAVE_API_KEY")],
    },
    Entry {
        id: "kagi",
        name: "Kagi",
        url: "uvx --python 3.13 kagimcp",
        about: "Search the web with Kagi and summarise pages.",
        access: Access::Token {
            from: "https://kagi.com/settings/api",
        },
        docs: "https://github.com/kagisearch/kagimcp",
        category: Category::Ai,
        note: None,
        asks: &[Ask::key("API key", "KAGI_API_KEY")],
    },
    Entry {
        id: "googlecolab",
        name: "Google Colab",
        url: "uvx --exclude-newer 2026-12-13 git+https://github.com/googlecolab/colab-mcp@b9ab3899e0f1fa493390b1fd6d54aa2e464ecdf1",
        about: "Run notebooks on Colab's machines and graphics cards.",
        access: Access::Browser { account: "Google" },
        docs: "https://github.com/googlecolab/colab-mcp",
        category: Category::Ai,
        note: Some(
            "When an agent uses it, a new Colab page opens in your browser and asks to connect to a local Colab MCP server. Click Connect, then Allow if Chrome asks about other apps on this device, within a minute, and keep the page open while the agent works. It needs Chrome: Safari blocks the connection. The page is a scratchpad: Copy to Drive keeps it. You pick a graphics card in the page's Runtime menu; which ones you get, and for how long, depends on your Google plan.",
        ),
        asks: &[],
    },
    Entry {
        id: "jupyter",
        name: "Jupyter",
        url: "http://localhost:3001/mcp",
        about: "Read, edit and run the notebooks open in your own JupyterLab.",
        access: Access::Open,
        docs: "https://github.com/jupyter-ai-contrib/jupyter-server-mcp",
        category: Category::Ai,
        note: Some(
            "It's part of Jupyter AI: install jupyter-ai beside JupyterLab, start JupyterLab, then add this. Agents run cells in your own kernels, so keep JupyterLab open in a browser while they work. If you gave its server another port than 3001, add it as a custom server at that address.",
        ),
        asks: &[],
    },
    Entry {
        id: "kaggle",
        name: "Kaggle",
        url: "https://www.kaggle.com/mcp",
        about: "Find datasets, models and competitions, and save and run notebooks.",
        access: Access::Token {
            from: "https://www.kaggle.com/settings",
        },
        docs: "https://www.kaggle.com/docs/mcp",
        category: Category::Ai,
        note: Some(
            "Kaggle is free. The token acts as you: agents can also make notebooks and datasets, and enter competitions. Kaggle shows its tools even to a wrong token, so if an agent is refused, make a new one.",
        ),
        asks: &[Ask::bearer("API token", "Bearer ")],
    },
    Entry {
        id: "wandb",
        name: "Weights & Biases",
        url: "https://mcp.withwandb.com/mcp",
        about: "Look into training runs, sweeps and Weave traces, and compare them.",
        access: Access::Token {
            from: "https://wandb.ai/authorize",
        },
        docs: "https://github.com/wandb/wandb-mcp-server",
        category: Category::Ai,
        note: Some(
            "The key acts as you: agents can also write reports and log results. For a W&B on your company's own servers, add its address as a custom server.",
        ),
        asks: &[Ask::bearer("API key", "Bearer ")],
    },
    Entry {
        id: "langsmith",
        name: "LangSmith",
        url: "https://api.smith.langchain.com/mcp",
        about: "Look into traces, prompts, datasets and experiments of your AI apps.",
        access: Access::SignIn,
        docs: "https://docs.langchain.com/langsmith/langsmith-remote-mcp",
        category: Category::Ai,
        note: Some(
            "This is the US region. For another region, add its own address as a custom server: eu.api.smith.langchain.com/mcp, or apac, aws or azure in place of eu.",
        ),
        asks: &[],
    },
    Entry {
        id: "openrouter",
        name: "OpenRouter",
        url: "https://mcp.openrouter.ai/mcp",
        about: "Compare models, prices and providers, and try one with a prompt.",
        access: Access::SignIn,
        docs: "https://openrouter.ai/docs/guides/overview/mcp-server",
        category: Category::Ai,
        note: Some(
            "Looking things up is free. Trying a model or making a picture spends your OpenRouter credit: the key it makes at sign-in has a $10 limit, which you can change there, and lasts 7 days, so you sign in again each week.",
        ),
        asks: &[],
    },
    Entry {
        id: "roboflow",
        name: "Roboflow",
        url: "https://mcp.roboflow.com/mcp",
        about: "Label images, train vision models and build workflows.",
        access: Access::SignIn,
        docs: "https://docs.roboflow.com/agents/mcp-server",
        category: Category::Ai,
        note: Some(
            "Trek asks for all the access Roboflow offers, which its sign-in page lists, for the workspace you choose there. Training and running models spends your workspace's credits.",
        ),
        asks: &[],
    },
    Entry {
        id: "wolfram",
        name: "Wolfram",
        url: "https://agenttools.wolfram.com/mcp",
        about: "Work out maths exactly, run Wolfram Language and ask Wolfram|Alpha.",
        access: Access::Open,
        docs: "https://support.wolfram.com/75237",
        category: Category::Ai,
        note: Some(
            "Free. It runs on Wolfram's servers, so what an agent asks or runs is sent there.",
        ),
        asks: &[],
    },
    Entry {
        id: "parallel",
        name: "Parallel",
        url: "https://mcp.parallel.ai/mcp",
        about: "Search the web and read pages, made for agents.",
        access: Access::Open,
        docs: "https://docs.parallel.ai/integrations/mcp/quickstart",
        category: Category::Ai,
        note: Some("Free without an account, at lower limits."),
        asks: &[],
    },
    Entry {
        id: "pinecone",
        name: "Pinecone",
        url: "npx -y @pinecone-database/mcp",
        about: "Search Pinecone's docs, and manage and query your vector indexes.",
        access: Access::Token {
            from: "https://app.pinecone.io/",
        },
        docs: "https://docs.pinecone.io/guides/agents/mcp-server",
        category: Category::Ai,
        note: Some("Needs Node.js 22 or later."),
        asks: &[Ask::key("API key", "PINECONE_API_KEY")],
    },
    Entry {
        id: "qdrant",
        name: "Qdrant",
        url: "uvx --python 3.13 mcp-server-qdrant",
        about: "Store and find memories in a Qdrant vector collection.",
        access: Access::Open,
        docs: "https://github.com/qdrant/mcp-server-qdrant",
        category: Category::Ai,
        note: None,
        asks: &[
            Ask::env("Qdrant address", "QDRANT_URL", "http://localhost:6333"),
            Ask::key("API key", "QDRANT_API_KEY").or_not(),
            Ask::env("Collection", "COLLECTION_NAME", "memories").or_not(),
        ],
    },
    Entry {
        id: "meilisearch",
        name: "Meilisearch",
        url: "uvx -n meilisearch-mcp",
        about: "Manage indexes, documents and searches in Meilisearch.",
        access: Access::Open,
        docs: "https://github.com/meilisearch/meilisearch-mcp",
        category: Category::Ai,
        note: None,
        asks: &[
            Ask::env(
                "Meilisearch address",
                "MEILI_HTTP_ADDR",
                "http://localhost:7700",
            )
            .or_not(),
            Ask::key("Master key", "MEILI_MASTER_KEY").or_not(),
        ],
    },
    Entry {
        id: "runpod",
        name: "Runpod",
        url: "https://mcp.runpod.io/",
        about: "Start and manage GPU machines, endpoints and storage.",
        access: Access::SignIn,
        docs: "https://docs.runpod.io/get-started/mcp-servers",
        category: Category::Cloud,
        note: Some(
            "What it starts costs money until it's stopped: Runpod bills your account for Pods, endpoints and storage.",
        ),
        asks: &[],
    },
    Entry {
        id: "triggerdev",
        name: "Trigger.dev",
        url: "https://mcp.trigger.dev/mcp",
        about: "Look into background runs, errors and queues, and replay them.",
        access: Access::SignIn,
        docs: "https://trigger.dev/docs/mcp-remote",
        category: Category::Cloud,
        note: Some(
            "Your organisation's owners can decide what it may do, and which changes Trigger.dev asks about first.",
        ),
        asks: &[],
    },
    Entry {
        id: "aws",
        name: "AWS",
        url: "uvx mcp-proxy-for-aws-cli@latest https://aws-mcp.us-east-1.api.aws/mcp",
        about: "Call any AWS API and search AWS docs, as your AWS profile.",
        access: Access::Cli { login: "aws login" },
        docs: "https://docs.aws.amazon.com/aws-mcp/latest/userguide/getting-started-aws-mcp-server.html",
        category: Category::Cloud,
        note: Some(
            "Needs the AWS CLI 2.32 or later. Other regions: us-west-2, eu-central-1, eu-west-1 and more, in the address.",
        ),
        asks: &[],
    },
    Entry {
        id: "azure",
        name: "Azure",
        url: "npx -y @azure/mcp@latest server start",
        about: "Work with your Azure resources, storage, databases and more.",
        access: Access::Cli { login: "az login" },
        docs: "https://learn.microsoft.com/en-us/azure/developer/azure-mcp-server/get-started",
        category: Category::Cloud,
        note: Some("Needs the Azure CLI, signed in."),
        asks: &[],
    },
    Entry {
        id: "azuredevops",
        name: "Azure DevOps",
        url: "npx -y @azure-devops/mcp --authentication azcli",
        about: "Work with Azure DevOps boards, repos, pipelines and wikis.",
        access: Access::Cli { login: "az login" },
        docs: "https://learn.microsoft.com/en-us/azure/devops/mcp-server/mcp-server-overview",
        category: Category::Code,
        note: Some("Needs the Azure CLI, signed in."),
        asks: &[Ask::arg("Organization", "", "my-organization")],
    },
    Entry {
        id: "gcloud",
        name: "Google Cloud CLI",
        url: "npx -y @google-cloud/gcloud-mcp",
        about: "Run gcloud commands on your Google Cloud projects.",
        access: Access::Cli {
            login: "gcloud auth login",
        },
        docs: "https://github.com/googleapis/gcloud-mcp",
        category: Category::Cloud,
        note: Some("Needs the gcloud CLI, signed in."),
        asks: &[],
    },
    Entry {
        id: "docker",
        name: "Docker",
        url: "docker mcp gateway run",
        about: "Reach the MCP servers you turned on in Docker's MCP Toolkit.",
        access: Access::Open,
        docs: "https://docs.docker.com/ai/mcp-catalog-and-toolkit/toolkit/",
        category: Category::Cloud,
        note: Some(
            "Turn on the MCP Toolkit in Docker Desktop 4.59 or later, and pick its servers there.",
        ),
        asks: &[],
    },
    Entry {
        id: "flyio",
        name: "Fly.io",
        url: "fly mcp server",
        about: "Launch, deploy and manage your Fly.io apps and machines.",
        access: Access::Cli {
            login: "fly auth login",
        },
        docs: "https://fly.io/docs/flyctl/mcp-server/",
        category: Category::Cloud,
        note: None,
        asks: &[],
    },
    Entry {
        id: "kubernetes",
        name: "Kubernetes",
        url: "npx -y kubernetes-mcp-server@latest",
        about: "Look at and manage your Kubernetes clusters' resources.",
        access: Access::Cli {
            login: "kubectl config use-context NAME",
        },
        docs: "https://github.com/containers/kubernetes-mcp-server",
        category: Category::Cloud,
        note: Some("Uses your kubeconfig (~/.kube/config)."),
        asks: &[],
    },
    Entry {
        id: "terraform",
        name: "Terraform",
        url: "docker run -i --rm -e TFE_TOKEN hashicorp/terraform-mcp-server:1.4.1",
        about: "Look up providers and modules, and work with HCP Terraform.",
        access: Access::Open,
        docs: "https://developer.hashicorp.com/terraform/mcp-server",
        category: Category::Cloud,
        note: None,
        asks: &[Ask::key("HCP Terraform token", "TFE_TOKEN").or_not()],
    },
    Entry {
        id: "argocd",
        name: "Argo CD",
        url: "npx -y argocd-mcp@latest stdio",
        about: "Look at and sync your Argo CD applications.",
        access: Access::Token {
            from: "https://argo-cd.readthedocs.io/en/stable/user-guide/commands/argocd_account_generate-token/",
        },
        docs: "https://github.com/argoproj-labs/mcp-for-argocd",
        category: Category::Cloud,
        note: None,
        asks: &[
            Ask::env(
                "Argo CD address",
                "ARGOCD_BASE_URL",
                "https://argocd.example.com",
            ),
            Ask::key("API token", "ARGOCD_API_TOKEN"),
        ],
    },
    Entry {
        id: "blacksmith",
        name: "Blacksmith",
        url: "https://mcp.blacksmith.sh/mcp",
        about: "Find out why CI jobs failed or ran slowly, from their logs and tests.",
        access: Access::SignIn,
        docs: "https://docs.blacksmith.sh/blacksmith-mcp/overview",
        category: Category::Code,
        note: Some(
            "For GitHub organisations whose CI runs on Blacksmith. You choose read-only, or read and write, at sign-in.",
        ),
        asks: &[],
    },
    Entry {
        id: "greptile",
        name: "Greptile",
        url: "https://api.greptile.com/mcp",
        about: "Read Greptile's code reviews, start new ones and set their rules.",
        access: Access::Token {
            from: "https://app.greptile.com/",
        },
        docs: "https://www.greptile.com/docs/mcp/setup",
        category: Category::Code,
        note: Some(
            "It takes your organisation's API key. Greptile shows its tools even to a wrong key, so if an agent is refused, check the key.",
        ),
        asks: &[Ask::bearer("Organisation API key", "Bearer ")],
    },
    Entry {
        id: "codacy",
        name: "Codacy",
        url: "npx -y @codacy/codacy-mcp",
        about: "Read code quality issues and run Codacy's analysis.",
        access: Access::Token {
            from: "https://app.codacy.com/account/access-management",
        },
        docs: "https://github.com/codacy/codacy-mcp-server",
        category: Category::Code,
        note: None,
        asks: &[Ask::key("Account token", "CODACY_ACCOUNT_TOKEN")],
    },
    Entry {
        id: "nx",
        name: "Nx",
        url: "npx -y nx-mcp@latest",
        about: "Understand an Nx workspace's projects, tasks and generators.",
        access: Access::Open,
        docs: "https://github.com/nrwl/nx-console",
        category: Category::Code,
        note: None,
        asks: &[Ask::arg(
            "Workspace folder",
            "",
            "/Users/you/Projects/my-workspace",
        )],
    },
    Entry {
        id: "sonarqube",
        name: "SonarQube",
        url: "docker run --init --pull=always -i --rm -e SONARQUBE_TOKEN -e SONARQUBE_ORG -e SONARQUBE_URL sonarsource/sonarqube-mcp",
        about: "Read code issues, hotspots and quality gates.",
        access: Access::Token {
            from: "https://docs.sonarsource.com/sonarqube-cloud/managing-your-account/managing-tokens/",
        },
        docs: "https://github.com/SonarSource/sonarqube-mcp-server",
        category: Category::Code,
        note: Some("For SonarQube Server, give its address; leave it empty for SonarQube Cloud."),
        asks: &[
            Ask::key("Token", "SONARQUBE_TOKEN"),
            Ask::env("Organization (Cloud)", "SONARQUBE_ORG", "my-org").or_not(),
            Ask::env(
                "Server address",
                "SONARQUBE_URL",
                "https://sonarqube.example.com",
            )
            .or_not(),
        ],
    },
    Entry {
        id: "snyk",
        name: "Snyk",
        url: "npx -y snyk@latest mcp -t stdio",
        about: "Scan code, dependencies and containers for vulnerabilities.",
        access: Access::Cli {
            login: "npx snyk auth",
        },
        docs: "https://docs.snyk.io/agent-security/agentic-security-with-snyk-studio/getting-started-with-snyk-studio",
        category: Category::Security,
        note: None,
        asks: &[],
    },
    Entry {
        id: "auth0",
        name: "Auth0",
        url: "npx -y @auth0/auth0-mcp-server run",
        about: "Manage Auth0 applications, APIs, actions and logs.",
        access: Access::Cli {
            login: "npx @auth0/auth0-mcp-server init",
        },
        docs: "https://auth0.com/docs/get-started/auth0-mcp-server",
        category: Category::Security,
        note: None,
        asks: &[],
    },
    Entry {
        id: "doppler",
        name: "Doppler",
        url: "npx -y @dopplerhq/mcp-server",
        about: "Read and manage secrets, projects and configs in Doppler.",
        access: Access::Token {
            from: "https://docs.doppler.com/docs/service-tokens",
        },
        docs: "https://docs.doppler.com/docs/mcp",
        category: Category::Security,
        note: None,
        asks: &[Ask::key("Token", "DOPPLER_TOKEN")],
    },
    Entry {
        id: "infisical",
        name: "Infisical",
        url: "npx -y @infisical/mcp",
        about: "Read and manage secrets and projects in Infisical.",
        access: Access::Token {
            from: "https://infisical.com/docs/documentation/platform/identities/universal-auth",
        },
        docs: "https://github.com/Infisical/infisical-mcp-server",
        category: Category::Security,
        note: None,
        asks: &[
            Ask::env("Client ID", "INFISICAL_UNIVERSAL_AUTH_CLIENT_ID", ""),
            Ask::key("Client secret", "INFISICAL_UNIVERSAL_AUTH_CLIENT_SECRET"),
            Ask::env(
                "Infisical address",
                "INFISICAL_HOST_URL",
                "https://app.infisical.com",
            )
            .or_not(),
        ],
    },
    Entry {
        id: "discord",
        name: "Discord",
        url: "docker run --rm -i -e DISCORD_TOKEN -e DISCORD_GUILD_ID saseq/discord-mcp:latest",
        about: "Read and send messages, and manage channels, as your bot.",
        access: Access::Token {
            from: "https://discord.com/developers/applications",
        },
        docs: "https://github.com/SaseQ/discord-mcp",
        category: Category::Comms,
        note: Some("A community project, not Discord's own."),
        asks: &[
            Ask::key("Bot token", "DISCORD_TOKEN"),
            Ask::env("Server (guild) ID", "DISCORD_GUILD_ID", "").or_not(),
        ],
    },
    Entry {
        id: "mailgun",
        name: "Mailgun",
        url: "npx -y @mailgun/mcp-server",
        about: "Send email and read delivery stats with Mailgun.",
        access: Access::Token {
            from: "https://app.mailgun.com/settings/api_security",
        },
        docs: "https://github.com/mailgun/mailgun-mcp-server",
        category: Category::Comms,
        note: None,
        asks: &[
            Ask::key("API key", "MAILGUN_API_KEY"),
            Ask::env("Region", "MAILGUN_API_REGION", "us or eu").or_not(),
        ],
    },
    Entry {
        id: "postmark",
        name: "Postmark",
        url: "npx -y @activecampaign/postmark-mcp",
        about: "Send email and read delivery stats with Postmark.",
        access: Access::Token {
            from: "https://account.postmarkapp.com/servers",
        },
        docs: "https://github.com/ActiveCampaign/postmark-mcp",
        category: Category::Comms,
        note: None,
        asks: &[
            Ask::key("Server token", "POSTMARK_SERVER_TOKEN"),
            Ask::env("Sender email", "DEFAULT_SENDER_EMAIL", "you@example.com"),
            Ask::env("Message stream", "DEFAULT_MESSAGE_STREAM", "outbound"),
        ],
    },
    Entry {
        id: "postgres",
        name: "Postgres",
        url: "uvx --python 3.13 --exclude-newer 2026-12-13 git+https://github.com/crystaldba/postgres-mcp@03c9b31684c178dff0a4139811626411083cebf6 --access-mode=restricted",
        about: "Query Postgres safely, and tune indexes and health.",
        access: Access::Token {
            from: "https://github.com/crystaldba/postgres-mcp",
        },
        docs: "https://github.com/crystaldba/postgres-mcp",
        category: Category::Databases,
        note: Some("Postgres MCP Pro, a community project; read-only as listed."),
        asks: &[Ask::key("Connection string", "DATABASE_URI")],
    },
    Entry {
        id: "mongodb",
        name: "MongoDB",
        url: "npx -y mongodb-mcp-server@latest --readOnly",
        about: "Query MongoDB collections and look at Atlas clusters.",
        access: Access::Token {
            from: "https://www.mongodb.com/docs/manual/reference/connection-string/",
        },
        docs: "https://www.mongodb.com/docs/mcp-server/get-started/",
        category: Category::Databases,
        note: Some("Read-only as listed."),
        asks: &[Ask::key("Connection string", "MDB_MCP_CONNECTION_STRING")],
    },
    Entry {
        id: "mysql",
        name: "MySQL",
        url: "npx -y @benborla29/mcp-server-mysql",
        about: "Query MySQL databases, read-only.",
        access: Access::Token {
            from: "https://github.com/benborla/mcp-server-mysql",
        },
        docs: "https://github.com/benborla/mcp-server-mysql",
        category: Category::Databases,
        note: Some("A community project."),
        asks: &[
            Ask::env("Host", "MYSQL_HOST", "127.0.0.1").or_not(),
            Ask::env("Port", "MYSQL_PORT", "3306").or_not(),
            Ask::env("User", "MYSQL_USER", "root").or_not(),
            Ask::key("Password", "MYSQL_PASS"),
            Ask::env("Database", "MYSQL_DB", "").or_not(),
        ],
    },
    Entry {
        id: "redis",
        name: "Redis",
        url: "uvx --from redis-mcp-server@latest redis-mcp-server",
        about: "Read and write Redis keys, hashes, streams and more.",
        access: Access::Open,
        docs: "https://github.com/redis/mcp-redis",
        category: Category::Databases,
        note: None,
        asks: &[
            Ask::env("Host", "REDIS_HOST", "localhost"),
            Ask::env("Port", "REDIS_PORT", "6379").or_not(),
            Ask::env("User", "REDIS_USERNAME", "default").or_not(),
            Ask::key("Password", "REDIS_PWD").or_not(),
        ],
    },
    Entry {
        id: "neo4j",
        name: "Neo4j",
        url: "uvx mcp-neo4j-cypher@0.6.0 --transport stdio",
        about: "Read a Neo4j graph's schema and run Cypher queries.",
        access: Access::Token {
            from: "https://neo4j.com/developer/genai-ecosystem/model-context-protocol-mcp/",
        },
        docs: "https://github.com/neo4j-contrib/mcp-neo4j",
        category: Category::Databases,
        note: None,
        asks: &[
            Ask::env("Address", "NEO4J_URI", "neo4j://localhost:7687"),
            Ask::env("User", "NEO4J_USERNAME", "neo4j"),
            Ask::key("Password", "NEO4J_PASSWORD"),
        ],
    },
    Entry {
        id: "firebase",
        name: "Firebase",
        url: "npx -y firebase-tools@latest mcp",
        about: "Work with Firebase Auth, Firestore, Storage and more.",
        access: Access::Cli {
            login: "npx firebase-tools login",
        },
        docs: "https://firebase.google.com/docs/ai-assistance/mcp-server",
        category: Category::Databases,
        note: None,
        asks: &[],
    },
    Entry {
        id: "convex",
        name: "Convex",
        url: "npx -y convex@latest mcp start",
        about: "Look at tables and functions, and run queries on Convex.",
        access: Access::Cli {
            login: "npx convex login",
        },
        docs: "https://docs.convex.dev/ai/convex-mcp-server",
        category: Category::Databases,
        note: None,
        asks: &[],
    },
    Entry {
        id: "dbt",
        name: "dbt",
        url: "uvx dbt-mcp",
        about: "Run and understand a dbt project's models and lineage.",
        access: Access::Open,
        docs: "https://docs.getdbt.com/docs/dbt-ai/setup-local-mcp",
        category: Category::Databases,
        note: None,
        asks: &[
            Ask::env(
                "Project folder",
                "DBT_PROJECT_DIR",
                "/Users/you/Projects/my-dbt-project",
            ),
            Ask::env("dbt executable", "DBT_PATH", "/opt/homebrew/bin/dbt"),
        ],
    },
    Entry {
        id: "chromedevtools",
        name: "Chrome DevTools",
        url: "npx -y chrome-devtools-mcp@latest",
        about: "Debug pages in Chrome: performance, network and console.",
        access: Access::Open,
        docs: "https://github.com/ChromeDevTools/chrome-devtools-mcp",
        category: Category::Browsers,
        note: Some("Needs Google Chrome."),
        asks: &[],
    },
    Entry {
        id: "xcode",
        name: "Xcode",
        url: "xcrun mcpbridge",
        about: "Build, test and preview with Xcode's own tools.",
        access: Access::Open,
        docs: "https://developer.apple.com/documentation/xcode/giving-external-agents-access-to-xcode",
        category: Category::Mobile,
        note: Some(
            "Turn on Xcode › Settings › Intelligence › Allow External Agents to Use Xcode Tools.",
        ),
        asks: &[],
    },
    Entry {
        id: "mobilebuild",
        name: "MobileBuildMCP",
        url: "npx -y mobilebuildmcp@latest mcp",
        about: "Build, run and test iOS and macOS apps with xcodebuild.",
        access: Access::Open,
        docs: "https://github.com/getsentry/MobileBuildMCP",
        category: Category::Mobile,
        note: Some("Formerly XcodeBuildMCP. Needs Xcode 16 or later."),
        asks: &[],
    },
    Entry {
        id: "shopifydev",
        name: "Shopify Dev",
        url: "npx -y @shopify/dev-mcp@latest",
        about: "Search Shopify's docs and check GraphQL and Liquid code.",
        access: Access::Open,
        docs: "https://shopify.dev/docs/apps/build/devmcp",
        category: Category::Business,
        note: None,
        asks: &[],
    },
    Entry {
        id: "xero",
        name: "Xero",
        url: "npx -y @xeroapi/xero-mcp-server@latest",
        about: "Work with invoices, contacts, accounts and reports in Xero.",
        access: Access::Token {
            from: "https://developer.xero.com/app/manage",
        },
        docs: "https://github.com/XeroAPI/xero-mcp-server",
        category: Category::Business,
        note: Some("Uses a Xero Custom Connection app."),
        asks: &[
            Ask::env("Client ID", "XERO_CLIENT_ID", ""),
            Ask::key("Client secret", "XERO_CLIENT_SECRET"),
        ],
    },
    Entry {
        id: "shortcut",
        name: "Shortcut",
        url: "https://mcp.shortcut.com/mcp",
        about: "Work with stories, epics, iterations and docs in Shortcut.",
        access: Access::SignIn,
        docs: "https://www.shortcut.com/help/integrations/mcp-server",
        category: Category::Work,
        note: Some("You choose what it may do at sign-in: only read, or also write."),
        asks: &[],
    },
    Entry {
        id: "trello",
        name: "Trello",
        url: "npx -y @delorenj/mcp-server-trello",
        about: "Work with Trello boards, lists and cards.",
        access: Access::Token {
            from: "https://trello.com/power-ups/admin",
        },
        docs: "https://github.com/delorenj/mcp-server-trello",
        category: Category::Work,
        note: Some("A community project."),
        asks: &[
            Ask::key("API key", "TRELLO_API_KEY"),
            Ask::key("Token", "TRELLO_TOKEN"),
        ],
    },
    Entry {
        id: "freshdesk",
        name: "Freshdesk",
        url: "uvx --python 3.13 --with mcp~=1.0 freshdesk-mcp",
        about: "Read and update Freshdesk tickets, contacts and companies.",
        access: Access::Token {
            from: "https://support.freshdesk.com/support/solutions/articles/215517",
        },
        docs: "https://github.com/effytech/freshdesk_mcp",
        category: Category::Sales,
        note: Some("A community project."),
        asks: &[
            Ask::key("API key", "FRESHDESK_API_KEY"),
            Ask::env(
                "Freshdesk domain",
                "FRESHDESK_DOMAIN",
                "yourcompany.freshdesk.com",
            ),
        ],
    },
    Entry {
        id: "svelte",
        name: "Svelte",
        url: "https://mcp.svelte.dev/mcp",
        about: "Svelte and SvelteKit's documentation, and a check of Svelte code.",
        access: Access::Open,
        docs: "https://svelte.dev/docs/ai/remote-setup",
        category: Category::Docs,
        note: Some("The check sends the component's code to Svelte's server."),
        asks: &[],
    },
    Entry {
        id: "nuxt",
        name: "Nuxt",
        url: "https://nuxt.com/mcp",
        about: "Nuxt's documentation, modules and deployment guides.",
        access: Access::Open,
        docs: "https://nuxt.com/docs/4.x/guide/ai/mcp",
        category: Category::Docs,
        note: None,
        asks: &[],
    },
    Entry {
        id: "astrodocs",
        name: "Astro Docs",
        url: "https://mcp.docs.astro.build/mcp",
        about: "Search Astro's documentation.",
        access: Access::Open,
        docs: "https://docs.astro.build/en/guides/build-with-ai/",
        category: Category::Docs,
        note: None,
        asks: &[],
    },
    Entry {
        id: "langchaindocs",
        name: "LangChain Docs",
        url: "https://docs.langchain.com/mcp",
        about: "Search LangChain, LangGraph and LangSmith's documentation.",
        access: Access::Open,
        docs: "https://docs.langchain.com/use-these-docs",
        category: Category::Docs,
        note: None,
        asks: &[],
    },
    Entry {
        id: "obsidian",
        name: "Obsidian",
        url: "uvx mcp-obsidian",
        about: "Read, search and edit notes in your Obsidian vault.",
        access: Access::Token {
            from: "https://github.com/coddingtonbear/obsidian-local-rest-api",
        },
        docs: "https://github.com/MarkusPfundstein/mcp-obsidian",
        category: Category::Docs,
        note: Some(
            "Needs Obsidian open, with the Local REST API community plugin. A community project.",
        ),
        asks: &[Ask::key("Local REST API key", "OBSIDIAN_API_KEY")],
    },
    Entry {
        id: "memory",
        name: "Memory",
        url: "npx -y @modelcontextprotocol/server-memory",
        about: "Keep a knowledge graph of what agents learn, across chats.",
        access: Access::Open,
        docs: "https://github.com/modelcontextprotocol/servers",
        category: Category::Essentials,
        note: None,
        asks: &[Ask::env(
            "Memory file",
            "MEMORY_FILE_PATH",
            "/Users/you/.agent-memory.jsonl",
        )
        .or_not()],
    },
    Entry {
        id: "sequentialthinking",
        name: "Sequential Thinking",
        url: "npx -y @modelcontextprotocol/server-sequential-thinking",
        about: "Think a problem through in steps that can be revised.",
        access: Access::Open,
        docs: "https://github.com/modelcontextprotocol/servers",
        category: Category::Essentials,
        note: None,
        asks: &[],
    },
    Entry {
        id: "time",
        name: "Time",
        url: "uvx mcp-server-time",
        about: "Tell the time and convert between time zones.",
        access: Access::Open,
        docs: "https://github.com/modelcontextprotocol/servers",
        category: Category::Essentials,
        note: None,
        asks: &[],
    },
];

/// Commands a listed server had before, which stopped working: what its package needs left PyPI
/// or never had the version, or it broke on a newer Python. `(its id, the command it had)`.
const MOVED: &[(&str, &str)] = &[
    ("kagi", "uvx kagimcp"),
    ("qdrant", "uvx mcp-server-qdrant"),
    (
        "terraform",
        "docker run -i --rm -e TFE_TOKEN hashicorp/terraform-mcp-server:1.5.0",
    ),
    ("postgres", "uvx postgres-mcp --access-mode=restricted"),
    ("freshdesk", "uvx freshdesk-mcp"),
];

/// Give each of `servers` that was added from this list, under a command that has since stopped
/// working, the command that works. Its name, keys and the rest stay. One the user named or
/// wrote differently is theirs and is left alone.
pub fn bring_up_to_date(servers: &mut [McpServerConfig]) {
    for server in servers.iter_mut().filter(|s| !s.is_http()) {
        let moved = MOVED
            .iter()
            .any(|(id, old)| server.name == *id && command_is(old, &server.summary(), false));
        if let Some(entry) = by_id(&server.name).filter(|_| moved) {
            let now = entry.server();
            server.command = now.command;
            server.args = now.args;
        }
    }
}

/// The same address, whatever its case or last slash.
fn same_url(a: &str, b: &str) -> bool {
    a.trim()
        .trim_end_matches('/')
        .eq_ignore_ascii_case(b.trim().trim_end_matches('/'))
}

/// The same command line, however it's quoted or spaced.
/// Whether the command line `line` is `listed`, or `listed` followed by more (what the user
/// added: a folder, an organisation) when `more` is allowed.
fn command_is(listed: &str, line: &str, more: bool) -> bool {
    match (
        crate::mcp::split_words(listed),
        crate::mcp::split_words(line),
    ) {
        (Ok(a), Ok(b)) if more => b.len() >= a.len() && b[..a.len()] == a[..],
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

/// The listed server at `url` (an address, or a command line as `McpServerConfig::summary`
/// gives it), if it is one. One at the user's own address is found by [`of`].
pub fn at(url: &str) -> Option<&'static Entry> {
    ENTRIES.iter().find(|e| match e.runs_here() {
        false => !e.asks_address() && same_url(e.url, url),
        true => command_is(e.url, url, e.takes_args()),
    })
}

/// The listed server `server` is, if it's one.
pub fn of(server: &McpServerConfig) -> Option<&'static Entry> {
    ENTRIES.iter().find(|e| e.is(server))
}

/// What kind of connection `server` is, for what a bot may do with it: the listed integration's
/// id, or for any other that's a mailbox ([`crate::staff::mail_kind`]).
pub fn kind_of(server: &McpServerConfig) -> Option<&'static str> {
    of(server).map(|e| e.id).or_else(|| {
        let env: Vec<&str> = server.env.iter().map(|v| v.name.as_str()).collect();
        crate::staff::mail_kind(server.url.as_deref(), &server.command, &server.args, &env)
    })
}

/// A command whose tools come only once one of them (`opens`) has connected it to something:
/// what a session needs to work with it.
///
/// The server says when they come (`notifications/tools/list_changed`), which Claude Code,
/// OpenCode and Trek's own agent act on (tried 2026-12-13 with Claude Code 2.1.346 and OpenCode
/// 1.19.6). Codex doesn't (0.177.3: its `mcp_tool_list_changed` is unfinished and off), and an
/// agent over ACP may not, so `trek-mcp filter --late` stands in front and gives those two tools
/// that reach the late ones.
#[derive(Debug, PartialEq, Eq)]
pub struct LateTools {
    /// The tool that connects it.
    pub opens: &'static str,
    /// What an agent should know before calling that: added to its description.
    pub note: &'static str,
    /// How long one call may take: it answers when the work is done.
    pub call_secs: u64,
    /// How long its first start may take, which fetches it.
    pub first_start_secs: u64,
    /// The environment it's started with, besides the user's.
    pub env: &'static [(&'static str, &'static str)],
}

/// Google Colab's connector.
pub static COLAB: LateTools = LateTools {
    opens: "open_colab_browser_connection",
    note: "Before calling this, tell the user that a new Colab page is about to open in their browser, that they should click Connect in the box that asks to connect to a local Colab MCP server (not the Connect at the top right, which is for the machine), then Allow if Chrome asks for access to other apps and services on this device, and that the page has to stay open while you work: closing it ends the connection. It waits a minute for them. The page has to be in Chrome (Safari blocks the connection; its address can be pasted into Chrome) and signed in to Google. If this answers false, nobody connected in time and that page can't be connected any more: ask the user before calling it again, as each call opens another page. Once it answers true, the notebook's tools are there (add_code_cell, run_code_cell, get_cells and more). You can't pick the machine: if the work needs a graphics card, ask the user to choose one in the page under Runtime > Change runtime type before you run anything, then check with nvidia-smi. Which cards there are, and for how long, depends on their Google plan. A cell's call answers when the cell is done and is given up after an hour: start longer work in the background from a cell and look in on it from later ones. Colab's machine is wiped when it disconnects, so save what matters. The page itself is a scratchpad Colab doesn't save either: the user keeps it with Copy to Drive.",
    call_secs: 60 * 60,
    first_start_secs: 120,
    // FastMCP, which it's built on, reads settings from a `.env` in the folder it's started in:
    // the project's, which could point its job queue at someone else's server. It's given no
    // file to read (on Windows that's a path to nothing, which does as well). Nor does it ask
    // PyPI for a newer FastMCP at each start.
    env: &[
        ("FASTMCP_ENV_FILE", "/dev/null"),
        ("FASTMCP_CHECK_FOR_UPDATES", "off"),
    ],
};

/// What a session needs for `server`, if its tools come late: Colab's connector, as listed or
/// as its README has it.
pub fn late_tools(server: &McpServerConfig) -> Option<&'static LateTools> {
    (!server.is_http()
        && server
            .args
            .iter()
            .any(|a| a.contains("github.com/googlecolab/colab-mcp")))
    .then_some(&COLAB)
}

impl Entry {
    /// The server as it's added: on, at its address, with nothing else yet (a sign-in or a
    /// token comes after).
    pub fn server(&self) -> McpServerConfig {
        match self.runs_here() {
            false => McpServerConfig::http(self.id, self.url, vec![]),
            true => McpServerConfig::parse(self.id, self.url)
                .unwrap_or_else(|| McpServerConfig::stdio(self.id, self.url, vec![])),
        }
    }

    /// The server as it's added with what the user filled in for [`Entry::asks`], in that
    /// order (an empty one left out). Its keys are still in it: `stash_secrets` moves them to
    /// the Keychain before it's saved.
    pub fn server_with(&self, values: &[String]) -> McpServerConfig {
        let mut server = self.server();
        for (ask, value) in self.asks.iter().zip(values) {
            let value = value.trim();
            if value.is_empty() {
                continue;
            }
            match ask.goes {
                Goes::Env(name) => server.env.push(crate::settings::McpEnvVar {
                    name: name.to_string(),
                    value: value.to_string(),
                    secret: false,
                }),
                Goes::Arg(flag) => {
                    if !flag.is_empty() {
                        server.args.push(flag.to_string());
                    }
                    server.args.push(value.to_string());
                }
                Goes::Address => server.url = Some(value.to_string()),
                Goes::Header { name, prefix } => server.headers.push(crate::settings::McpHeader {
                    name: name.to_string(),
                    value: format!("{prefix}{value}"),
                    secret: false,
                }),
            }
        }
        server
    }

    /// Whether it runs on this computer (a command), not at an address.
    pub fn runs_here(&self) -> bool {
        !crate::settings::is_mcp_url(self.url)
    }

    /// Whether it's at an address of the user's own, which they give.
    pub fn asks_address(&self) -> bool {
        self.asks.iter().any(|a| a.goes == Goes::Address)
    }

    /// Whether its command takes more from the user (a folder, an organisation).
    fn takes_args(&self) -> bool {
        self.asks.iter().any(|a| matches!(a.goes, Goes::Arg(_)))
    }

    /// What its command is started with, for one that runs on this computer.
    pub fn runtime(&self) -> Option<&'static Runtime> {
        let program = self.url.split_whitespace().next()?;
        self.runs_here()
            .then(|| RUNTIMES.iter().find(|r| r.program == program))
            .flatten()
    }

    /// Whether `server` is this one: at its address, or started by its command; one at the
    /// user's own address by its name.
    pub fn is(&self, server: &McpServerConfig) -> bool {
        if self.asks_address() {
            return server.is_http() && server.name.eq_ignore_ascii_case(self.id);
        }
        match self.runs_here() {
            false => server.url.as_deref().is_some_and(|u| same_url(u, self.url)),
            true => !server.is_http() && command_is(self.url, &server.summary(), self.takes_args()),
        }
    }

    /// Whether `servers` already has it: one at its address (or with its command), or one by
    /// its name (which would be in its way).
    pub fn added(&self, servers: &[McpServerConfig]) -> bool {
        servers
            .iter()
            .any(|s| s.name.eq_ignore_ascii_case(self.id) || self.is(s))
    }

    /// The letter on its tile.
    pub fn letter(&self) -> String {
        self.name.chars().take(1).collect()
    }
}

/// The environment variables that keep a second account of a server that signs in itself
/// (Microsoft's, `Access::DeviceCode`) apart from the first: Softeria's server keeps one token
/// cache for every account on this computer, under one Keychain name, so another account's
/// tokens go to files of its own instead (which its server encrypts), in [`account_dir`].
const OWN_CACHE: [&str; 3] = [
    "MS365_MCP_USE_KEYTAR",
    "MS365_MCP_TOKEN_CACHE_PATH",
    "MS365_MCP_SELECTED_ACCOUNT_PATH",
];

/// Where connection `name`'s own sign-in is kept, when it's another account of a server that
/// signs in itself.
pub fn account_dir(name: &str) -> std::path::PathBuf {
    let safe: String = name
        .chars()
        .map(
            |c| match c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                true => c,
                false => '_',
            },
        )
        .collect();
    crate::paths::data_dir().join("mcp-accounts").join(safe)
}

/// The token cache connection `server` keeps its own sign-in in, if it's another account of a
/// server that signs in itself ([`Entry::another_account`]).
pub fn own_cache(server: &McpServerConfig) -> Option<&str> {
    server
        .env
        .iter()
        .find(|e| e.name == OWN_CACHE[1] && !e.value.is_empty())
        .map(|e| e.value.as_str())
}

/// Delete what connection `server` kept of its own sign-in, if it's another account that kept
/// one ([`Entry::another_account`]) and none of `left` (its account's other services) uses it:
/// its folder goes with it. Only ever a folder of Trek's own ([`account_dir`]).
pub fn forget_account_files(server: &McpServerConfig, left: &[McpServerConfig]) {
    let Some(cache) = own_cache(server) else {
        return;
    };
    if left.iter().any(|s| own_cache(s) == Some(cache)) {
        return;
    }
    let Some(dir) = std::path::Path::new(cache).parent() else {
        return;
    };
    if dir.parent() == account_dir("x").parent() {
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// Whether removing connection `gone` leaves the sign-in that Microsoft's servers share with no
/// connection of its own: `gone` signed in there (a first account, with no files of its own),
/// and none of `left` does.
pub fn last_shared_sign_in(gone: &McpServerConfig, left: &[McpServerConfig]) -> bool {
    let own = |s: &McpServerConfig| own_cache(s).is_some();
    let listed = |s: &McpServerConfig| of(s).is_some_and(|e| e.access == Access::DeviceCode);
    // One the owner added by hand may run the same server: it shares the sign-in too.
    let shares = |s: &McpServerConfig| {
        !own(s) && !s.is_http() && (listed(s) || s.summary().contains("ms-365-mcp-server"))
    };
    listed(gone) && !own(gone) && !left.iter().any(shares)
}

/// Sign the shared sign-in of Microsoft's servers out, by running `server`'s command with
/// `--logout` (it deletes the tokens from its cache). Whether it said it did, within a minute.
pub fn log_out_shared(server: &McpServerConfig) -> bool {
    let program = match crate::detect::is_bare_name(&server.command) {
        true => crate::detect::which_in(crate::detect::login_path(), &server.command)
            .unwrap_or_else(|| server.command.clone().into()),
        false => server.command.clone().into(),
    };
    let mut command = crate::procs::command(&program);
    command
        .args(&server.args)
        .arg("--logout")
        .env("PATH", crate::detect::login_path())
        .envs(server.resolved_env())
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    let Ok(mut child) = command.spawn() else {
        return false;
    };
    let until = std::time::Instant::now() + std::time::Duration::from_secs(60);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) if std::time::Instant::now() < until => {
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return false;
            }
        }
    }
}

impl Entry {
    /// Whether the owner can add another account of it: it signs in, each connection as one
    /// account (Gmail, Google Calendar, Outlook…). One at an address of the user's own, or with
    /// a token or a command line's sign-in, is added as a custom server instead.
    pub fn takes_accounts(&self) -> bool {
        !self.asks_address()
            && self.asks.is_empty()
            && matches!(
                self.access,
                Access::SignIn | Access::OwnClient { .. } | Access::DeviceCode
            )
    }

    /// The connections in `servers` that are accounts of it, in their order.
    pub fn accounts<'a>(
        &'a self,
        servers: &'a [McpServerConfig],
    ) -> impl Iterator<Item = &'a McpServerConfig> + 'a {
        servers.iter().filter(move |s| self.is(s))
    }

    /// Another account of it, to add to `servers`: named by its id and the first number free
    /// (`gmail-2`, `gmail-3`…), at the same address, so it's of the same kind. One that signs
    /// in itself keeps its sign-in apart from the others' ([`account_dir`]).
    pub fn another_account(&self, servers: &[McpServerConfig]) -> McpServerConfig {
        let taken = |n: &str| servers.iter().any(|s| s.name.eq_ignore_ascii_case(n));
        let name = match taken(self.id) {
            false => self.id.to_string(),
            true => (2..)
                .map(|i| format!("{}-{i}", self.id))
                .find(|n| !taken(n))
                .unwrap_or_default(),
        };
        let mut server = self.server();
        server.name = name.clone();
        if self.access == Access::DeviceCode && name != self.id {
            server.env.extend(own_cache_env(&account_dir(&name)));
        }
        server
    }
}

/// The environment that keeps a server's own sign-in in `dir`.
fn own_cache_env(dir: &std::path::Path) -> Vec<crate::settings::McpEnvVar> {
    let values = [
        "0".to_string(),
        dir.join("token-cache.json").display().to_string(),
        dir.join("selected-account.json").display().to_string(),
    ];
    OWN_CACHE
        .iter()
        .zip(values)
        .map(|(name, value)| crate::settings::McpEnvVar {
            name: name.to_string(),
            value,
            secret: false,
        })
        .collect()
}

/// Have `server` (one that signs in itself) use the sign-in `first` keeps: the same account.
pub fn share_cache(server: &mut McpServerConfig, first: &McpServerConfig) {
    server.env.retain(|e| !OWN_CACHE.contains(&e.name.as_str()));
    server.env.extend(
        (first.env.iter())
            .filter(|e| OWN_CACHE.contains(&e.name.as_str()))
            .cloned(),
    );
}

/// The listed servers `servers` doesn't have yet.
pub fn to_add(servers: &[McpServerConfig]) -> Vec<&'static Entry> {
    ENTRIES.iter().filter(|e| !e.added(servers)).collect()
}

/// The listed server named `id`.
pub fn by_id(id: &str) -> Option<&'static Entry> {
    ENTRIES.iter().find(|e| e.id == id)
}

/// The ones Settings › Connections shows before the whole list, in `FEATURED`'s order.
pub fn featured() -> impl Iterator<Item = &'static Entry> {
    FEATURED.iter().filter_map(|id| by_id(id))
}

/// Each listed server's words a search looks in, lowercased once: its name, id, line,
/// category, address and vendor-given note.
fn haystacks() -> &'static [String] {
    static ALL: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| ENTRIES.iter().map(Entry::haystack).collect())
}

impl Entry {
    fn haystack(&self) -> String {
        format!(
            "{} {} {} {} {} {}",
            self.name,
            self.id,
            self.about,
            self.category.name(),
            self.url,
            self.note.unwrap_or_default()
        )
        .to_lowercase()
    }

    /// Whether it's what `query` asks for: every word of it is in its name, its id, its line,
    /// its category's name, its address or its note, whatever the case. Nothing typed matches
    /// everything.
    pub fn matches(&self, query: &str) -> bool {
        let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
        let all = self.haystack();
        words.iter().all(|w| all.contains(w.as_str()))
    }
}

/// The listed servers `query` asks for, in the list's order: those whose name starts with it
/// first.
pub fn search(query: &str) -> Vec<&'static Entry> {
    let q = query.trim().to_lowercase();
    let words: Vec<&str> = q.split_whitespace().collect();
    let mut found: Vec<&'static Entry> = ENTRIES
        .iter()
        .zip(haystacks())
        .filter(|(_, all)| words.iter().all(|w| all.contains(w)))
        .map(|(e, _)| e)
        .collect();
    if !q.is_empty() {
        found.sort_by_key(|e| !e.name.to_lowercase().starts_with(&q));
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Where a key goes and what runs are the person's to say or to see. A setting that comes to
    /// the catalogue is looked at here once: none of these says either.
    #[test]
    fn a_setting_that_says_where_to_or_what_to_run_is_known() {
        let rest: std::collections::BTreeSet<String> = (ENTRIES.iter())
            .flat_map(|e| e.asks)
            .filter(|a| !a.secret && !a.names_host() && !a.names_program())
            .map(|a| match a.goes {
                Goes::Env(name) => name.to_string(),
                _ => format!("{}: {:?}", a.label, a.goes),
            })
            .collect();
        let known = [
            "COLLECTION_NAME",
            "DBT_PROJECT_DIR",
            "DEFAULT_MESSAGE_STREAM",
            "DEFAULT_SENDER_EMAIL",
            "DISCORD_GUILD_ID",
            "INFISICAL_UNIVERSAL_AUTH_CLIENT_ID",
            "MAILGUN_API_REGION",
            "MEMORY_FILE_PATH",
            "MYSQL_DB",
            "MYSQL_PORT",
            "MYSQL_USER",
            "NEO4J_USERNAME",
            "Organization: Arg(\"\")",
            "REDIS_PORT",
            "REDIS_USERNAME",
            "SONARQUBE_ORG",
            "Workspace folder: Arg(\"\")",
            "XERO_CLIENT_ID",
        ];
        assert_eq!(rest.iter().map(String::as_str).collect::<Vec<_>>(), known);
    }

    #[test]
    fn another_account_is_the_same_kind_under_the_next_free_name() {
        let gmail = by_id("gmail").unwrap();
        assert!(gmail.takes_accounts());
        let mut servers = vec![];
        let first = gmail.another_account(&servers);
        assert_eq!(first.name, "gmail");
        servers.push(first);
        let second = gmail.another_account(&servers);
        assert_eq!(second.name, "gmail-2");
        assert_eq!(of(&second).map(|e| e.id), Some("gmail"));
        assert!(second.env.is_empty());
        servers.push(second);
        servers.push(gmail.another_account(&servers));
        assert_eq!(servers[2].name, "gmail-3");
        assert_eq!(gmail.accounts(&servers).count(), 3);
        // One taken away leaves its name free again.
        servers.remove(1);
        assert_eq!(gmail.another_account(&servers).name, "gmail-2");
    }

    #[test]
    fn another_microsoft_account_keeps_its_own_sign_in() {
        let outlook = by_id("outlook").unwrap();
        assert!(outlook.takes_accounts());
        let first = outlook.another_account(&[]);
        assert!(first.env.is_empty(), "the first keeps the usual sign-in");
        let second = outlook.another_account(&[first]);
        assert_eq!(second.name, "outlook-2");
        assert_eq!(of(&second).map(|e| e.id), Some("outlook"));
        let cache = second
            .env
            .iter()
            .find(|e| e.name == "MS365_MCP_TOKEN_CACHE_PATH")
            .unwrap();
        assert!(cache.value.contains("outlook-2"));
        assert!(
            second
                .env
                .iter()
                .any(|e| e.name == "MS365_MCP_USE_KEYTAR" && e.value == "0")
        );
    }

    #[test]
    fn removing_the_last_account_on_the_shared_microsoft_sign_in_signs_it_out() {
        let outlook = by_id("outlook").unwrap();
        let onedrive = by_id("onedrive").unwrap();
        let first = outlook.another_account(&[]);
        let second = outlook.another_account(std::slice::from_ref(&first));
        let drive = onedrive.another_account(&[]);
        // Another on the shared sign-in stays: it isn't signed out.
        assert!(!last_shared_sign_in(
            &first,
            &[second.clone(), drive.clone()]
        ));
        // The last one on it goes: it is, whatever accounts with their own files are left.
        assert!(last_shared_sign_in(&first, std::slice::from_ref(&second)));
        assert!(last_shared_sign_in(&drive, &[]));
        // One with files of its own leaves the shared sign-in alone (its files go instead).
        assert!(!last_shared_sign_in(&second, &[]));
        // Not Microsoft's.
        let gmail = by_id("gmail").unwrap().another_account(&[]);
        assert!(!last_shared_sign_in(&gmail, &[]));
    }

    #[cfg(unix)]
    #[test]
    fn the_shared_sign_in_is_signed_out_by_the_servers_own_command() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("trek-logout-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let said = dir.join("said");
        let script = dir.join("ms-365-mcp-server");
        std::fs::write(
            &script,
            format!("#!/bin/sh\necho \"$*\" > '{}'\n", said.display()),
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let server = McpServerConfig::stdio(
            "outlook",
            &script.display().to_string(),
            vec!["--preset".into(), "outlook".into()],
        );
        assert!(log_out_shared(&server));
        assert_eq!(
            std::fs::read_to_string(&said).unwrap().trim(),
            "--preset outlook --logout"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn only_servers_that_sign_in_take_more_accounts() {
        for e in ENTRIES {
            if e.asks_address()
                || matches!(
                    e.access,
                    Access::Token { .. }
                        | Access::Open
                        | Access::Cli { .. }
                        | Access::Browser { .. }
                )
            {
                assert!(!e.takes_accounts(), "{}", e.id);
            }
        }
    }

    #[test]
    fn every_listed_server_is_one_trek_can_add() {
        let mut ids = std::collections::HashSet::new();
        for e in ENTRIES {
            assert!(ids.insert(e.id), "{} is listed twice", e.id);
            // An address (the shape of one, for a server at the user's own), or a command
            // started with a runtime Trek can name and point to.
            match (e.runs_here(), e.asks_address()) {
                (false, false) => assert!(crate::settings::is_mcp_url(e.url), "{}", e.url),
                (false, true) => {
                    let filled = e.url.replace('<', "x").replace('>', "x");
                    assert!(crate::settings::is_mcp_url(&filled), "{}", e.url);
                    assert!(
                        e.url.contains('<'),
                        "{} shows where the user's part goes",
                        e.id
                    );
                }
                (true, _) => {
                    let runtime = e.runtime();
                    assert!(runtime.is_some(), "{}: {}", e.id, e.url);
                    assert!(runtime.unwrap().install.starts_with("https://"));
                    assert!(
                        crate::settings::McpServerConfig::parse(e.id, e.url).is_some(),
                        "{}",
                        e.url
                    );
                }
            }
            assert!(
                e.runs_here()
                    || !matches!(
                        e.access,
                        Access::DeviceCode | Access::Cli { .. } | Access::Browser { .. }
                    ),
                "{}",
                e.id
            );
            assert!(e.docs.starts_with("https://"), "{}", e.docs);
            assert!(
                !e.docs.contains(char::is_whitespace) && e.docs.len() > "https://x.y".len(),
                "{}",
                e.docs
            );
            // What it asks has a label, and a key is never shown.
            for ask in e.asks {
                assert!(!ask.label.is_empty(), "{}", e.id);
                if let Goes::Env(var) = ask.goes {
                    assert!(
                        var.chars()
                            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_'),
                        "{var}"
                    );
                }
                if matches!(ask.goes, Goes::Header { .. }) {
                    assert!(ask.secret, "{}'s token is a secret", e.id);
                }
            }
            assert!(
                e.asks.iter().filter(|a| a.goes == Goes::Address).count() <= 1,
                "{}",
                e.id
            );
            if let Access::Token { from } = e.access {
                assert!(from.starts_with("https://"), "{}", e.id);
            }
            // A name an agent can put in a tool's name, and a line that fits a row.
            assert!(
                e.id.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()),
                "{}",
                e.id
            );
            assert!(e.about.ends_with('.') && e.about.len() <= 80, "{}", e.about);
            assert!(!e.name.is_empty() && e.name.len() <= 20, "{}", e.name);
            assert!(e.note.is_none_or(|n| n.ends_with('.')), "{}", e.id);
            // Added with every field filled in, it is still this one.
            let filled: Vec<String> = e
                .asks
                .iter()
                .map(|a| match a.goes {
                    Goes::Address => "https://mine.example.com/mcp".to_string(),
                    _ => "x".to_string(),
                })
                .collect();
            let server = e.server_with(&filled);
            assert!(server.enabled && server.is_http() != e.runs_here() && !server.signed_in);
            if !e.asks_address() {
                assert_eq!(at(&server.summary()), Some(e), "{}", e.id);
            }
            assert_eq!(of(&server), Some(e), "{}", e.id);
            assert!(e.is(&server) && e.added(std::slice::from_ref(&server)));
        }
    }

    #[test]
    fn a_server_already_there_is_not_offered_again() {
        let all = ENTRIES.len();
        assert_eq!(to_add(&[]).len(), all);
        // By its address, whatever it's called and however it's written.
        let mine = McpServerConfig::http("tickets", "https://MCP.linear.app/mcp/", vec![]);
        // By its name: adding it would collide.
        let other = McpServerConfig::stdio("Sentry", "npx", vec![]);
        let left = to_add(&[mine, other]);
        assert_eq!(left.len(), all - 2);
        assert!(left.iter().all(|e| e.id != "linear" && e.id != "sentry"));
        assert_eq!(at("https://example.com/mcp"), None);
        assert_eq!(
            at("https://mcp.stripe.com/").map(|e| e.name),
            Some("Stripe")
        );
    }

    #[test]
    fn every_category_has_servers_and_every_featured_one_is_listed() {
        for c in Category::ALL {
            assert!(c.entries().count() >= 2, "{}", c.name());
        }
        let total: usize = Category::ALL.iter().map(|c| c.entries().count()).sum();
        assert_eq!(total, ENTRIES.len());
        assert_eq!(featured().count(), FEATURED.len());
    }

    #[test]
    fn a_search_finds_by_name_line_or_category() {
        assert_eq!(search("").len(), ENTRIES.len());
        assert_eq!(search("  ").len(), ENTRIES.len());
        // By name, whatever the case, a name that starts so coming first.
        assert_eq!(search("LIN")[0].id, "linear");
        // By what it does, or its category.
        assert!(
            search("feature flags")
                .iter()
                .any(|e| e.id == "launchdarkly")
        );
        let monitoring = search("monitoring");
        assert!(monitoring.len() >= Category::Monitoring.entries().count());
        assert!(
            Category::Monitoring
                .entries()
                .all(|e| monitoring.contains(&e))
        );
        // Every word counts.
        assert_eq!(
            search("postgres branches")
                .iter()
                .map(|e| e.id)
                .collect::<Vec<_>>(),
            ["neon"]
        );
        assert!(search("nothing-is-called-this").is_empty());
    }

    /// Google's six and Microsoft's five, each signing in the only way it can, nothing else
    /// listed for either.
    #[test]
    fn google_workspace_and_microsoft_365_are_listed_with_how_each_signs_in() {
        let ids = |c: Category| c.entries().map(|e| e.id).collect::<Vec<_>>();
        assert_eq!(
            ids(Category::Google),
            [
                "gmail",
                "googledrive",
                "googledocs",
                "googlesheets",
                "googleslides",
                "googlecalendar"
            ]
        );
        assert_eq!(
            ids(Category::Microsoft),
            ["outlook", "onedrive", "excel", "teams", "sharepoint"]
        );
        for e in Category::Google.entries() {
            let Access::OwnClient { setup, scope } = e.access else {
                panic!("{} signs in as the user's own Google client", e.id);
            };
            assert_eq!(setup, &GOOGLE);
            assert!(e.url.starts_with("https://") && e.url.ends_with("mcp.googleapis.com/mcp/v1"));
            assert!(
                scope
                    .split(' ')
                    .all(|s| s.starts_with("https://www.googleapis.com/auth/"))
            );
        }
        // Exactly what Google has been told Trek asks for (docs/google-oauth.md): one more is
        // refused there until it's been reviewed, and only Drive reaches the user's files.
        let asked = |id: &str| match by_id(id).unwrap().access {
            Access::OwnClient { scope, .. } => {
                scope.replace("https://www.googleapis.com/auth/", "")
            }
            _ => unreachable!(),
        };
        assert_eq!(asked("gmail"), "gmail.modify");
        assert_eq!(asked("googledrive"), "drive.readonly drive.file");
        assert_eq!(asked("googledocs"), "documents");
        assert_eq!(asked("googlesheets"), "spreadsheets");
        assert_eq!(asked("googleslides"), "presentations");
        assert_eq!(
            asked("googlecalendar"),
            "calendar.calendarlist.readonly calendar.events"
        );
        for e in Category::Microsoft.entries() {
            let server = e.server();
            assert_eq!(server.command, "npx");
            assert_eq!(&server.args[..2], ["-y", "@softeria/ms-365-mcp-server"]);
            // Teams and SharePoint are a work account's; Outlook, OneDrive and Excel anyone's.
            let work = server.args.iter().any(|a| a == "--org-mode");
            assert_eq!(work, e.note.is_some(), "{}", e.id);
        }
        assert_eq!(
            at("npx  -y @softeria/ms-365-mcp-server --preset 'outlook'").map(|e| e.id),
            Some("outlook")
        );
        assert_eq!(at("npx -y @softeria/ms-365-mcp-server --preset mail"), None);
        assert!(
            search("google spreadsheets")
                .iter()
                .any(|e| e.id == "googlesheets")
        );
        assert!(search("microsoft").iter().any(|e| e.id == "teams"));
    }

    /// What the user fills in lands where its server reads it: a key in its environment, a
    /// folder after its command, their own address and token as its address and header.
    #[test]
    fn what_a_server_asks_for_goes_where_it_reads_it() {
        let brave = by_id("brave").unwrap();
        let server = brave.server_with(&["BSA-test".into()]);
        assert_eq!(server.command, "npx");
        assert_eq!(server.env.len(), 1);
        assert_eq!(server.env[0].name, "BRAVE_API_KEY");
        assert_eq!(server.env[0].value, "BSA-test");
        let nx = by_id("nx").unwrap();
        let server = nx.server_with(&["/Users/pat/Projects/shop".into()]);
        assert_eq!(
            server.args,
            ["-y", "nx-mcp@latest", "/Users/pat/Projects/shop"]
        );
        assert_eq!(at(&server.summary()).map(|e| e.id), Some("nx"));
        // An optional one left empty isn't passed.
        let qdrant = by_id("qdrant").unwrap();
        let server = qdrant.server_with(&["http://localhost:6333".into(), "".into(), "".into()]);
        assert_eq!(server.env.len(), 1);
        assert_eq!(server.env[0].name, "QDRANT_URL");
        let n8n = by_id("n8n").unwrap();
        let server = n8n.server_with(&[
            "https://n8n.example.com/mcp-server/http".into(),
            "tok".into(),
        ]);
        assert_eq!(
            server.url.as_deref(),
            Some("https://n8n.example.com/mcp-server/http")
        );
        assert_eq!(server.headers[0].name, "Authorization");
        assert_eq!(server.headers[0].value, "Bearer tok");
        assert_eq!(of(&server).map(|e| e.id), Some("n8n"));
        // Elastic's key goes as ApiKey, not Bearer.
        let elastic = by_id("elastic").unwrap();
        let server = elastic.server_with(&[
            "https://kb.example.com/api/agent_builder/mcp".into(),
            "k".into(),
        ]);
        assert_eq!(server.headers[0].value, "ApiKey k");
        // Someone else's server at that address isn't n8n's because of it.
        let other =
            McpServerConfig::http("mine", "https://n8n.example.com/mcp-server/http", vec![]);
        assert_eq!(of(&other), None);
    }

    /// A server added under a command that has stopped working gets the one that works, and keeps
    /// its keys; one the user wrote themselves is left as it is.
    #[test]
    fn a_command_that_stopped_working_is_replaced() {
        for (id, old) in MOVED {
            let entry = by_id(id).unwrap();
            assert_ne!(entry.url, *old, "{id}");
            let mut added = McpServerConfig::parse(id, old).unwrap();
            added.env.push(crate::settings::McpEnvVar {
                name: "KEPT".into(),
                value: "yes".into(),
                secret: true,
            });
            added.enabled = false;
            let mut servers = [added];
            bring_up_to_date(&mut servers);
            assert_eq!(of(&servers[0]), Some(entry), "{id}");
            assert_eq!(servers[0].env.len(), 1);
            assert!(!servers[0].enabled);
            let once = servers.clone();
            bring_up_to_date(&mut servers);
            assert_eq!(servers, once, "{id}");
        }
        let mut mine = [
            McpServerConfig::parse("postgres", "uvx postgres-mcp --access-mode=unrestricted")
                .unwrap(),
            McpServerConfig::parse("my-search", "uvx kagimcp").unwrap(),
        ];
        let before = mine.clone();
        bring_up_to_date(&mut mine);
        assert_eq!(mine, before);
    }

    /// Postgres runs read-only, from the commit that was read. The ones a newer Python broke
    /// name the Python they work with.
    #[test]
    fn repaired_commands_say_what_they_need() {
        let postgres = by_id("postgres").unwrap().server();
        assert!(postgres.args.contains(&"--access-mode=restricted".into()));
        let from = postgres
            .args
            .iter()
            .find(|a| a.starts_with("git+"))
            .unwrap();
        let (repo, commit) = from.rsplit_once('@').unwrap();
        assert_eq!(repo, "git+https://github.com/crystaldba/postgres-mcp");
        assert!(commit.len() == 40 && commit.chars().all(|c| c.is_ascii_hexdigit()));
        for id in ["postgres", "kagi", "qdrant", "freshdesk"] {
            let args = by_id(id).unwrap().server().args;
            assert_eq!(args[..2], ["--python", "3.13"], "{id}");
        }
    }

    /// Jupyter is at an address on this computer, not a command Trek starts.
    #[test]
    fn jupyter_is_found_at_its_own_address() {
        let jupyter = by_id("jupyter").unwrap();
        assert!(!jupyter.runs_here());
        assert_eq!(jupyter.runtime(), None);
        let server = jupyter.server();
        assert!(server.is_http());
        assert_eq!(of(&server), Some(jupyter));
        assert!(jupyter.note.unwrap().contains("jupyter-ai"));
    }

    /// What people who code look for is found by its name and by what it does.
    #[test]
    fn the_ones_coders_look_for_are_found() {
        for (asked, id) in [
            ("gpu", "runpod"),
            ("notebooks", "kaggle"),
            ("notebooks", "jupyter"),
            ("w&b", "wandb"),
            ("training runs", "wandb"),
            ("traces", "langsmith"),
            ("maths", "wolfram"),
            ("code reviews", "greptile"),
            ("background runs", "triggerdev"),
            ("sveltekit", "svelte"),
            ("diagrams", "mermaid"),
            ("on-call", "rootly"),
        ] {
            assert!(search(asked).iter().any(|e| e.id == id), "{asked}");
        }
    }

    /// Every command says what runs it: Node.js for npx, uv for uvx, Docker, and so on.
    #[test]
    fn every_command_names_its_runtime() {
        assert_eq!(
            by_id("chromedevtools").unwrap().runtime().map(|r| r.name),
            Some("Node.js")
        );
        assert_eq!(by_id("time").unwrap().runtime().map(|r| r.name), Some("uv"));
        assert_eq!(
            by_id("discord").unwrap().runtime().map(|r| r.name),
            Some("Docker")
        );
        assert_eq!(
            by_id("xcode").unwrap().runtime().map(|r| r.name),
            Some("Xcode")
        );
        assert_eq!(by_id("linear").unwrap().runtime(), None);
        for e in ENTRIES.iter().filter(|e| e.runs_here()) {
            assert!(e.runtime().is_some(), "{}", e.id);
        }
    }

    /// The sheet's new sections each hold their kind, and a search finds the new ones by name,
    /// by what they do, and by section.
    #[test]
    fn the_new_integrations_are_found_by_name_job_or_section() {
        let ids = |c: Category| c.entries().map(|e| e.id).collect::<Vec<_>>();
        for (c, has) in [
            (Category::Databases, ["postgres", "mongodb", "bigquery"]),
            (Category::Cloud, ["aws", "kubernetes", "terraform"]),
            (Category::Ai, ["perplexity", "firecrawl", "brave"]),
            (Category::Code, ["github", "circleci", "postman"]),
            (
                Category::Browsers,
                ["chromedevtools", "browserstack", "browserstack"],
            ),
            (
                Category::Essentials,
                ["memory", "time", "sequentialthinking"],
            ),
        ] {
            for id in has {
                assert!(ids(c).contains(&id), "{id} is under {}", c.name());
            }
        }
        assert_eq!(search("chrome devtools")[0].id, "chromedevtools");
        assert_eq!(search("PERPLEX")[0].id, "perplexity");
        assert!(search("kubernetes").iter().any(|e| e.id == "gke"));
        assert!(
            search("vector")
                .iter()
                .any(|e| e.id == "qdrant" || e.id == "weaviate")
        );
        assert!(search("databases").iter().any(|e| e.id == "redis"));
        assert!(search("browser").iter().any(|e| e.id == "browserstack"));
        // Fast enough to run on every key: the whole list, a thousand times, well under a
        // second.
        let started = std::time::Instant::now();
        for _ in 0..1000 {
            assert!(!search("cloud").is_empty());
        }
        assert!(
            started.elapsed() < std::time::Duration::from_secs(1),
            "{:?}",
            started.elapsed()
        );
    }

    /// Colab's connector runs from its repository at the commit that was read, with nothing newer
    /// than the day it was tried, and is known for what it is however it was added.
    #[test]
    fn google_colab_is_held_to_what_was_read() {
        let colab = by_id("googlecolab").unwrap();
        let server = colab.server();
        assert_eq!(server.command, "uvx");
        assert_eq!(server.args[0], "--exclude-newer");
        let (from, commit) = server.args[2].rsplit_once('@').unwrap();
        assert_eq!(from, "git+https://github.com/googlecolab/colab-mcp");
        assert!(commit.len() == 40 && commit.chars().all(|c| c.is_ascii_hexdigit()));
        assert_eq!(colab.runtime().map(|r| r.name), Some("uv"));
        // What the user must know: the page, Connect, keeping it open, the browser, the plan.
        let note = colab.note.unwrap();
        for word in ["Connect", "keep the page open", "Chrome", "Google plan"] {
            assert!(note.contains(word), "{word}");
            assert!(
                word == "keep the page open" || COLAB.note.contains(word),
                "{word}"
            );
        }
        assert!(COLAB.note.contains("stay open"));
        assert_eq!(late_tools(&server), Some(&COLAB));
        let readme = McpServerConfig::stdio(
            "colab-mcp",
            "uvx",
            vec!["git+https://github.com/googlecolab/colab-mcp".into()],
        );
        assert_eq!(late_tools(&readme), Some(&COLAB));
        for e in ENTRIES.iter().filter(|e| e.id != "googlecolab") {
            assert_eq!(late_tools(&e.server()), None, "{}", e.id);
        }
        for asked in ["colab", "notebooks", "graphics card", "google colab"] {
            assert!(
                search(asked).iter().any(|e| e.id == "googlecolab"),
                "{asked}"
            );
        }
    }

    /// Google Cloud's servers sign in as the user's own Google client, asking for what each
    /// server's sign-in says it takes.
    #[test]
    fn google_cloud_signs_in_with_your_own_client() {
        for id in [
            "bigquery",
            "cloudrun",
            "gcplogging",
            "gke",
            "cloudsql",
            "firestore",
        ] {
            let e = by_id(id).unwrap();
            let Access::OwnClient { setup, scope } = e.access else {
                panic!("{id} signs in as the user's own Google client");
            };
            assert_eq!(setup, &GOOGLE_CLOUD);
            assert_eq!(setup.vendor, GOOGLE.vendor, "one client serves both");
            assert!(
                scope.starts_with("https://www.googleapis.com/auth/"),
                "{id}"
            );
            assert!(e.url.ends_with(".googleapis.com/mcp"), "{id}");
        }
    }

    /// Search Console only reads, with the user's own Google client: Trek's never asks for it.
    #[test]
    fn search_console_signs_in_read_only_with_your_own_client() {
        with_trek_clients_for_tests(true);
        let e = by_id("searchconsole").unwrap();
        let Access::OwnClient { setup, scope } = e.access else {
            panic!("signs in as the user's own Google client");
        };
        assert_eq!(setup, &GOOGLE_SEARCH);
        assert_eq!(setup.vendor, GOOGLE.vendor, "one client serves them all");
        assert!(setup.trek_client().is_none());
        assert_eq!(scope, "https://www.googleapis.com/auth/webmasters.readonly");
        for asked in ["search console", "seo", "google search"] {
            assert!(
                search(asked).iter().any(|e| e.id == "searchconsole"),
                "{asked}"
            );
        }
        with_trek_clients_for_tests(false);
    }

    /// Nothing listed is a second way to what Settings › Connections › Apps already connects
    /// (Paper, Figma's desktop and remote servers), by name or by address.
    #[test]
    fn nothing_listed_repeats_an_app() {
        for (name, url) in APPS {
            assert_eq!(by_id(name), None, "{name} is under Apps");
            assert_eq!(at(url), None, "{url} is under Apps");
            for e in ENTRIES {
                assert!(!same_url(e.url, url), "{} repeats {url}", e.id);
                assert!(
                    !e.name.to_lowercase().contains(name),
                    "{} repeats {name}",
                    e.id
                );
            }
        }
        // Nor a name of Trek's own servers (trek-browser and the rest).
        assert!(ENTRIES.iter().all(|e| !e.id.starts_with("trek")));
        // Nor two listings of one address, or of one command.
        let mut seen = std::collections::HashSet::new();
        for e in ENTRIES {
            let key = e.url.trim_end_matches('/').to_lowercase();
            assert!(seen.insert(key), "{} is at an address already listed", e.id);
        }
    }
}
