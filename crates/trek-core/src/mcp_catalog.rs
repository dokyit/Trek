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
//! itself, so each signs in with an OAuth client the user makes in Google Cloud
//! ([`Access::OwnClient`], one for all six, with the steps). Left out: Forms (Google has no
//! server for it; the open-source `workspace-mcp` calls Forms' API directly, which Google's AI
//! tools terms of 2026-11-24 rule out for agents) and Meet (`meetmcp.googleapis.com` lists no
//! tools).
//!
//! Microsoft 365 (2026-12-05): Microsoft's own servers (Work IQ, Agent 365, the Enterprise
//! server) take only work accounts with an admin's consent, an app registered in Entra and
//! Copilot billing, so they aren't listed. Softeria's open-source `ms-365-mcp-server` (MIT,
//! released near daily) runs on this computer with its own registered app, for personal and
//! work accounts alike: Outlook, OneDrive and Excel, and for work or school accounts Teams and
//! SharePoint, each its own server with just its tools ([`Access::DeviceCode`]: Trek runs its
//! sign-in, a code entered at microsoft.com). Left out: Word and PowerPoint, which no server
//! edits (their files only go up and down through OneDrive).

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
}

/// Google Cloud's OAuth clients, as Google's own guide to its Workspace MCP servers gives them
/// (developers.google.com/workspace/guides/configure-mcp-servers): a Desktop app client, which
/// comes back to any port of this computer, marked for an AI-powered agent (without that Google
/// turns its tokens down).
pub static GOOGLE: ClientSetup = ClientSetup {
    vendor: "google",
    name: "Google",
    console: "https://console.cloud.google.com/auth/overview/personal?apis=ws,wsmcp,tasksmcp&clientType=desktop&isAgent=true",
    steps: &[
        "Open Google Cloud's personal setup, and pick a project or create one.",
        "Name the client and keep \u{201c}Use this client for an AI-powered agent\u{201d} ticked. Agree to the policy and continue: Google turns on the Workspace APIs and their MCP servers, and makes a Desktop app client.",
        "Copy the client's ID and secret into the fields below.",
    ],
    otherwise: "For a Workspace organisation's account: make a Desktop app client at console.cloud.google.com/auth/clients/create, tick \u{201c}Use this client for an AI-powered agent\u{201d}, and turn on each server's two APIs (gmailmcp.googleapis.com and gmail.googleapis.com, and so on for Drive, Docs, Sheets, Slides and Calendar).",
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
        }
    }
}

/// What a listed server is for: the integrations sheet's sections.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Category {
    Code,
    Search,
    Work,
    Google,
    Microsoft,
    Design,
    Business,
    Data,
    Comms,
    Marketing,
}

impl Category {
    /// Every category, in the sheet's order.
    pub const ALL: [Category; 10] = [
        Category::Code,
        Category::Search,
        Category::Work,
        Category::Google,
        Category::Microsoft,
        Category::Design,
        Category::Business,
        Category::Data,
        Category::Comms,
        Category::Marketing,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Category::Code => "Code & deploy",
            Category::Search => "Docs & search",
            Category::Work => "Work & docs",
            Category::Google => "Google Workspace",
            Category::Microsoft => "Microsoft 365",
            Category::Design => "Design & content",
            Category::Business => "Payments & business",
            Category::Data => "Data & observability",
            Category::Comms => "Comms & meetings",
            Category::Marketing => "Marketing & SEO",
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
}

/// The ones Settings › Connections shows beside the user's own, before the whole list.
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
        note: Some("For a GitLab of your own, add the server at your instance's /api/v4/mcp."),
    },
    Entry {
        id: "sentry",
        name: "Sentry",
        url: "https://mcp.sentry.dev/mcp",
        about: "Search errors, look into performance and triage issues.",
        access: Access::SignIn,
        docs: "https://mcp.sentry.dev",
        category: Category::Code,
        note: None,
    },
    Entry {
        id: "vercel",
        name: "Vercel",
        url: "https://mcp.vercel.com",
        about: "See deployments, read build logs and search Vercel's docs.",
        access: Access::SignIn,
        docs: "https://vercel.com/docs/agent-resources/vercel-mcp",
        category: Category::Code,
        note: None,
    },
    Entry {
        id: "netlify",
        name: "Netlify",
        url: "https://mcp.netlify.com/mcp",
        about: "Create, deploy and manage sites, forms and environment variables.",
        access: Access::SignIn,
        docs: "https://docs.netlify.com/build/build-with-ai/netlify-mcp-server/",
        category: Category::Code,
        note: None,
    },
    Entry {
        id: "cloudflare",
        name: "Cloudflare",
        url: "https://mcp.cloudflare.com/mcp",
        about: "Work with your account through Cloudflare's API.",
        access: Access::SignIn,
        docs: "https://developers.cloudflare.com/agents/model-context-protocol/cloudflare/servers-for-cloudflare/",
        category: Category::Code,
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
        category: Category::Code,
        note: None,
    },
    Entry {
        id: "railway",
        name: "Railway",
        url: "https://mcp.railway.com",
        about: "Deploy projects, manage services and variables, and read logs.",
        access: Access::SignIn,
        docs: "https://docs.railway.com/reference/mcp-server",
        category: Category::Code,
        note: None,
    },
    Entry {
        id: "heroku",
        name: "Heroku",
        url: "https://mcp.heroku.com/mcp",
        about: "Manage apps, dynos, add-ons and logs on Heroku.",
        access: Access::SignIn,
        docs: "https://devcenter.heroku.com/articles/heroku-remote-mcp-server",
        category: Category::Code,
        note: None,
    },
    Entry {
        id: "digitalocean",
        name: "DigitalOcean",
        url: "https://mcp.digitalocean.com/mcp",
        about: "Manage apps, droplets, databases and more across DigitalOcean.",
        access: Access::SignIn,
        docs: "https://docs.digitalocean.com/reference/mcp/configure-mcp/",
        category: Category::Code,
        note: None,
    },
    Entry {
        id: "supabase",
        name: "Supabase",
        url: "https://mcp.supabase.com/mcp",
        about: "Manage projects, run SQL and read logs.",
        access: Access::SignIn,
        docs: "https://supabase.com/docs/guides/ai-tools/mcp",
        category: Category::Code,
        note: None,
    },
    Entry {
        id: "neon",
        name: "Neon",
        url: "https://mcp.neon.tech/mcp",
        about: "Create Postgres projects and branches, run SQL and plan migrations.",
        access: Access::SignIn,
        docs: "https://neon.com/docs/ai/neon-mcp-server",
        category: Category::Code,
        note: None,
    },
    Entry {
        id: "prisma",
        name: "Prisma",
        url: "https://mcp.prisma.io/mcp",
        about: "Create and manage Prisma Postgres databases and backups.",
        access: Access::SignIn,
        docs: "https://www.prisma.io/docs/postgres/integrations/mcp-server",
        category: Category::Code,
        note: None,
    },
    Entry {
        id: "planetscale",
        name: "PlanetScale",
        url: "https://mcp.pscale.dev/mcp/planetscale",
        about: "Query databases, read schemas and look into slow queries.",
        access: Access::SignIn,
        docs: "https://planetscale.com/docs/connect/mcp",
        category: Category::Code,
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
        note: None,
    },
    Entry {
        id: "mux",
        name: "Mux",
        url: "https://mcp.mux.com",
        about: "Upload and manage video and live streams, and read their analytics.",
        access: Access::SignIn,
        docs: "https://www.mux.com/docs/integrations/mcp-server",
        category: Category::Code,
        note: None,
    },
    Entry {
        id: "context7",
        name: "Context7",
        url: "https://mcp.context7.com/mcp",
        about: "Current documentation and examples for the libraries you use.",
        access: Access::Open,
        docs: "https://context7.com/docs/resources/all-clients",
        category: Category::Search,
        note: None,
    },
    Entry {
        id: "deepwiki",
        name: "DeepWiki",
        url: "https://mcp.deepwiki.com/mcp",
        about: "Ask questions about any public GitHub repository.",
        access: Access::Open,
        docs: "https://docs.devin.ai/work-with-devin/deepwiki-mcp",
        category: Category::Search,
        note: None,
    },
    Entry {
        id: "microsoftlearn",
        name: "Microsoft Learn",
        url: "https://learn.microsoft.com/api/mcp",
        about: "Search and read Microsoft's official documentation and code samples.",
        access: Access::Open,
        docs: "https://learn.microsoft.com/en-us/training/support/mcp",
        category: Category::Search,
        note: None,
    },
    Entry {
        id: "awsknowledge",
        name: "AWS Knowledge",
        url: "https://knowledge-mcp.global.api.aws",
        about: "Search AWS documentation, and check what's offered in each region.",
        access: Access::Open,
        docs: "https://awslabs.github.io/mcp/servers/aws-knowledge-mcp-server",
        category: Category::Search,
        note: None,
    },
    Entry {
        id: "cloudflaredocs",
        name: "Cloudflare Docs",
        url: "https://docs.mcp.cloudflare.com/mcp",
        about: "Search Cloudflare's developer documentation.",
        access: Access::Open,
        docs: "https://developers.cloudflare.com/agents/model-context-protocol/cloudflare/servers-for-cloudflare/",
        category: Category::Search,
        note: None,
    },
    Entry {
        id: "huggingface",
        name: "Hugging Face",
        url: "https://huggingface.co/mcp",
        about: "Look up models, datasets and Spaces on the Hugging Face Hub.",
        access: Access::Open,
        docs: "https://huggingface.co/docs/hub/hf-mcp-server",
        category: Category::Search,
        note: None,
    },
    Entry {
        id: "exa",
        name: "Exa",
        url: "https://mcp.exa.ai/mcp",
        about: "Search the web and read pages, made for agents.",
        access: Access::Open,
        docs: "https://docs.exa.ai/reference/exa-mcp",
        category: Category::Search,
        note: None,
    },
    Entry {
        id: "tavily",
        name: "Tavily",
        url: "https://mcp.tavily.com/mcp/",
        about: "Search the web, and extract and crawl pages.",
        access: Access::SignIn,
        docs: "https://docs.tavily.com/documentation/mcp",
        category: Category::Search,
        note: None,
    },
    Entry {
        id: "apify",
        name: "Apify",
        url: "https://mcp.apify.com",
        about: "Run Apify's ready-made scrapers and crawlers, and read their results.",
        access: Access::SignIn,
        docs: "https://docs.apify.com/platform/integrations/mcp",
        category: Category::Search,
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
        note: None,
    },
    Entry {
        id: "guru",
        name: "Guru",
        url: "https://mcp.api.getguru.com/mcp",
        about: "Search your team's verified knowledge and answer from it.",
        access: Access::SignIn,
        docs: "https://help.getguru.com/docs/connecting-gurus-mcp-server",
        category: Category::Work,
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
        note: None,
    },
    Entry {
        id: "zapier",
        name: "Zapier",
        url: "https://mcp.zapier.com/api/v1/connect",
        about: "Run actions in the thousands of apps your Zapier account connects.",
        access: Access::SignIn,
        docs: "https://docs.zapier.com/mcp/get-started/connect/other",
        category: Category::Work,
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
        note: None,
    },
    Entry {
        id: "attio",
        name: "Attio",
        url: "https://mcp.attio.com/mcp",
        about: "Search and update people, companies and deals in your CRM.",
        access: Access::SignIn,
        docs: "https://docs.attio.com/mcp/overview",
        category: Category::Business,
        note: None,
    },
    Entry {
        id: "close",
        name: "Close",
        url: "https://mcp.close.com/mcp",
        about: "Find and update leads, contacts and opportunities in Close.",
        access: Access::SignIn,
        docs: "https://developer.close.com/mcp",
        category: Category::Business,
        note: None,
    },
    Entry {
        id: "grafana",
        name: "Grafana",
        url: "https://mcp.grafana.com/mcp",
        about: "Query dashboards, metrics, logs and alerts in Grafana Cloud.",
        access: Access::SignIn,
        docs: "https://grafana.com/docs/grafana-cloud/ai-tools/mcp-servers/cloud-mcp/",
        category: Category::Data,
        note: None,
    },
    Entry {
        id: "datadog",
        name: "Datadog",
        url: "https://mcp.datadoghq.com/v1/mcp",
        about: "Search logs, metrics, traces, monitors and incidents.",
        access: Access::SignIn,
        docs: "https://docs.datadoghq.com/mcp_server/setup/",
        category: Category::Data,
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
        category: Category::Data,
        note: None,
    },
    Entry {
        id: "axiom",
        name: "Axiom",
        url: "https://mcp.axiom.co/mcp",
        about: "Query your event data and logs with APL.",
        access: Access::SignIn,
        docs: "https://axiom.co/docs/console/intelligence/mcp-server",
        category: Category::Data,
        note: None,
    },
    Entry {
        id: "amplitude",
        name: "Amplitude",
        url: "https://mcp.amplitude.com/mcp",
        about: "Search and query charts, dashboards, experiments and cohorts.",
        access: Access::SignIn,
        docs: "https://amplitude.com/docs/amplitude-ai/amplitude-mcp",
        category: Category::Data,
        note: None,
    },
    Entry {
        id: "mixpanel",
        name: "Mixpanel",
        url: "https://mcp.mixpanel.com/mcp",
        about: "Query events, funnels and retention, and read your reports.",
        access: Access::SignIn,
        docs: "https://docs.mixpanel.com/docs/features/mcp",
        category: Category::Data,
        note: None,
    },
    Entry {
        id: "honeycomb",
        name: "Honeycomb",
        url: "https://mcp.honeycomb.io/mcp",
        about: "Query traces and events, and read boards, SLOs and triggers.",
        access: Access::SignIn,
        docs: "https://docs.honeycomb.io/integrations/mcp/configuration-guide/",
        category: Category::Data,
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
        category: Category::Data,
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
        category: Category::Data,
        note: None,
    },
    Entry {
        id: "intercom",
        name: "Intercom",
        url: "https://mcp.intercom.com/mcp",
        about: "Search conversations, contacts and help articles.",
        access: Access::SignIn,
        docs: "https://developers.intercom.com/docs/guides/mcp",
        category: Category::Comms,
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
        note: None,
    },
    Entry {
        id: "manicule",
        name: "Manicule",
        url: "https://api.manicule.com/mcp",
        about: "See how AI models describe and recommend your product, and improve it.",
        access: Access::SignIn,
        docs: "https://manicule.com/connect.md",
        category: Category::Marketing,
        note: None,
    },
    Entry {
        id: "gmail",
        name: "Gmail",
        url: "https://gmailmcp.googleapis.com/mcp/v1",
        about: "Search, read and draft mail, and sort it with labels.",
        access: Access::OwnClient {
            setup: &GOOGLE,
            scope: "https://www.googleapis.com/auth/gmail.readonly https://www.googleapis.com/auth/gmail.compose https://www.googleapis.com/auth/gmail.modify",
        },
        docs: "https://developers.google.com/workspace/guides/configure-mcp-servers",
        category: Category::Google,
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
        note: None,
    },
    Entry {
        id: "googledocs",
        name: "Google Docs",
        url: "https://docsmcp.googleapis.com/mcp/v1",
        about: "Read documents and write into them.",
        access: Access::OwnClient {
            setup: &GOOGLE,
            scope: "https://www.googleapis.com/auth/drive.readonly https://www.googleapis.com/auth/drive.file https://www.googleapis.com/auth/documents",
        },
        docs: "https://developers.google.com/workspace/guides/configure-mcp-servers",
        category: Category::Google,
        note: None,
    },
    Entry {
        id: "googlesheets",
        name: "Google Sheets",
        url: "https://sheetsmcp.googleapis.com/mcp/v1",
        about: "Read and update spreadsheets, their sheets and cells.",
        access: Access::OwnClient {
            setup: &GOOGLE,
            scope: "https://www.googleapis.com/auth/drive.readonly https://www.googleapis.com/auth/drive.file https://www.googleapis.com/auth/spreadsheets",
        },
        docs: "https://developers.google.com/workspace/guides/configure-mcp-servers",
        category: Category::Google,
        note: None,
    },
    Entry {
        id: "googleslides",
        name: "Google Slides",
        url: "https://slidesmcp.googleapis.com/mcp/v1",
        about: "Read presentations and build slides.",
        access: Access::OwnClient {
            setup: &GOOGLE,
            scope: "https://www.googleapis.com/auth/drive.readonly https://www.googleapis.com/auth/drive.file https://www.googleapis.com/auth/presentations",
        },
        docs: "https://developers.google.com/workspace/guides/configure-mcp-servers",
        category: Category::Google,
        note: None,
    },
    Entry {
        id: "googlecalendar",
        name: "Google Calendar",
        url: "https://calendarmcp.googleapis.com/mcp/v1",
        about: "See your calendars, find free time and manage events.",
        access: Access::OwnClient {
            setup: &GOOGLE,
            scope: "https://www.googleapis.com/auth/calendar.calendarlist.readonly https://www.googleapis.com/auth/calendar.events.freebusy https://www.googleapis.com/auth/calendar.events.readonly https://www.googleapis.com/auth/calendar.events",
        },
        docs: "https://developers.google.com/workspace/guides/configure-mcp-servers",
        category: Category::Google,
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
        note: Some("For a work or school account only: its admin may need to approve the app."),
    },
    Entry {
        id: "customerio",
        name: "Customer.io",
        url: "https://mcp.customer.io/mcp",
        about: "Work with campaigns, segments, people and messaging metrics.",
        access: Access::SignIn,
        docs: "https://docs.customer.io/ai/mcp-server/",
        category: Category::Marketing,
        note: None,
    },
];

/// The same address, whatever its case or last slash.
fn same_url(a: &str, b: &str) -> bool {
    a.trim()
        .trim_end_matches('/')
        .eq_ignore_ascii_case(b.trim().trim_end_matches('/'))
}

/// The same command line, however it's quoted or spaced.
fn same_command(a: &str, b: &str) -> bool {
    match (crate::mcp::split_words(a), crate::mcp::split_words(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

/// The listed server at `url` (an address, or a command line as `McpServerConfig::summary`
/// gives it), if it is one.
pub fn at(url: &str) -> Option<&'static Entry> {
    ENTRIES.iter().find(|e| match e.runs_here() {
        false => same_url(e.url, url),
        true => same_command(e.url, url),
    })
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

    /// Whether it runs on this computer (a command), not at an address.
    pub fn runs_here(&self) -> bool {
        !self.url.starts_with("https://")
    }

    /// Whether `server` is this one: at its address, or started by its command.
    pub fn is(&self, server: &McpServerConfig) -> bool {
        match self.runs_here() {
            false => server.url.as_deref().is_some_and(|u| same_url(u, self.url)),
            true => !server.is_http() && same_command(&server.summary(), self.url),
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

impl Entry {
    /// Whether it's what `query` asks for: every word of it is in its name, its id, its line,
    /// its category's name or its address, whatever the case. Nothing typed matches everything.
    pub fn matches(&self, query: &str) -> bool {
        let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
        if words.is_empty() {
            return true;
        }
        let all = format!(
            "{} {} {} {} {}",
            self.name,
            self.id,
            self.about,
            self.category.name(),
            self.url
        )
        .to_lowercase();
        words.iter().all(|w| all.contains(w.as_str()))
    }
}

/// The listed servers `query` asks for, in the list's order: those whose name starts with it
/// first.
pub fn search(query: &str) -> Vec<&'static Entry> {
    let q = query.trim().to_lowercase();
    let mut found: Vec<&'static Entry> = ENTRIES.iter().filter(|e| e.matches(query)).collect();
    if !q.is_empty() {
        found.sort_by_key(|e| !e.name.to_lowercase().starts_with(&q));
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_listed_server_is_one_trek_can_add() {
        let mut ids = std::collections::HashSet::new();
        for e in ENTRIES {
            assert!(ids.insert(e.id), "{} is listed twice", e.id);
            // An address, or Softeria's server for Microsoft 365, the one command listed.
            assert!(
                (e.url.starts_with("https://") && crate::settings::is_mcp_url(e.url))
                    || e.url.starts_with("npx -y @softeria/ms-365-mcp-server "),
                "{}",
                e.url
            );
            assert_eq!(e.runs_here(), e.access == Access::DeviceCode, "{}", e.id);
            assert!(e.docs.starts_with("https://"), "{}", e.docs);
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
            let server = e.server();
            assert!(server.enabled && server.is_http() != e.runs_here() && !server.signed_in);
            assert_eq!(at(&server.summary()), Some(e));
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
        let observability = search("observability");
        assert!(observability.iter().all(|e| e.category == Category::Data));
        assert_eq!(observability.len(), Category::Data.entries().count());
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
}
