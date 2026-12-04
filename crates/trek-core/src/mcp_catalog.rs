//! Well-known remote MCP servers, for Settings › Connections to add in one click. Every address
//! here is the one its vendor's own documentation gives (`docs`), and was asked what it wants
//! (a sign-in, a token, nothing) on 2026-12-03: nothing in this list is a guess. A server whose
//! sign-in takes only clients its vendor registered by hand isn't listed as one to sign in to
//! (GitHub's takes a token instead); ones Trek can't use at all aren't listed.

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
}

/// One listed server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    /// The name its server gets in Trek (and in agents' tool names: `mcp__linear__…`).
    pub id: &'static str,
    /// Its name as its vendor writes it.
    pub name: &'static str,
    pub url: &'static str,
    /// What agents do with it, in a line.
    pub about: &'static str,
    pub access: Access,
    /// The vendor's page that gives `url`.
    pub docs: &'static str,
}

pub const ENTRIES: [Entry; 10] = [
    Entry {
        id: "linear",
        name: "Linear",
        url: "https://mcp.linear.app/mcp",
        about: "Find, create and update issues, projects and comments.",
        access: Access::SignIn,
        docs: "https://linear.app/docs/mcp",
    },
    Entry {
        id: "notion",
        name: "Notion",
        url: "https://mcp.notion.com/mcp",
        about: "Read and edit the pages and databases you can reach.",
        access: Access::SignIn,
        docs: "https://developers.notion.com/guides/mcp/get-started-with-mcp",
    },
    Entry {
        id: "github",
        name: "GitHub",
        url: "https://api.githubcopilot.com/mcp/",
        about: "Work with repositories, issues, pull requests and workflows.",
        access: Access::Token {
            from: "https://github.com/settings/personal-access-tokens",
        },
        docs: "https://github.com/github/github-mcp-server",
    },
    Entry {
        id: "sentry",
        name: "Sentry",
        url: "https://mcp.sentry.dev/mcp",
        about: "Search errors, look into performance and triage issues.",
        access: Access::SignIn,
        docs: "https://mcp.sentry.dev",
    },
    Entry {
        id: "context7",
        name: "Context7",
        url: "https://mcp.context7.com/mcp",
        about: "Current documentation and examples for the libraries you use.",
        access: Access::Open,
        docs: "https://context7.com/docs/resources/all-clients",
    },
    Entry {
        id: "manicule",
        name: "Manicule",
        url: "https://api.manicule.com/mcp",
        about: "See how AI models describe and recommend your product, and improve it.",
        access: Access::SignIn,
        docs: "https://manicule.com/connect.md",
    },
    Entry {
        id: "atlassian",
        name: "Atlassian",
        url: "https://mcp.atlassian.com/v2/mcp",
        about: "Search and update Jira issues and Confluence pages.",
        access: Access::SignIn,
        docs: "https://support.atlassian.com/atlassian-ai-gateway/docs/get-started-with-the-atlassian-remote-mcp-server/",
    },
    Entry {
        id: "stripe",
        name: "Stripe",
        url: "https://mcp.stripe.com",
        about: "Look up customers, payments and products, and search Stripe's docs.",
        access: Access::SignIn,
        docs: "https://docs.stripe.com/mcp",
    },
    Entry {
        id: "supabase",
        name: "Supabase",
        url: "https://mcp.supabase.com/mcp",
        about: "Manage projects, run SQL and read logs.",
        access: Access::SignIn,
        docs: "https://supabase.com/docs/guides/ai-tools/mcp",
    },
    Entry {
        id: "cloudflare",
        name: "Cloudflare",
        url: "https://mcp.cloudflare.com/mcp",
        about: "Work with your account through Cloudflare's API.",
        access: Access::SignIn,
        docs: "https://developers.cloudflare.com/agents/model-context-protocol/cloudflare/servers-for-cloudflare/",
    },
];

/// The same address, whatever its case or last slash.
fn same_url(a: &str, b: &str) -> bool {
    a.trim()
        .trim_end_matches('/')
        .eq_ignore_ascii_case(b.trim().trim_end_matches('/'))
}

/// The listed server at `url`, if it is one.
pub fn at(url: &str) -> Option<&'static Entry> {
    ENTRIES.iter().find(|e| same_url(e.url, url))
}

impl Entry {
    /// The server as it's added: on, at its address, with nothing else yet (a sign-in or a
    /// token comes after).
    pub fn server(&self) -> McpServerConfig {
        McpServerConfig::http(self.id, self.url, vec![])
    }

    /// Whether `servers` already has it: one at its address, or one by its name (which would be
    /// in its way).
    pub fn added(&self, servers: &[McpServerConfig]) -> bool {
        servers.iter().any(|s| {
            s.name.eq_ignore_ascii_case(self.id)
                || s.url.as_deref().is_some_and(|u| same_url(u, self.url))
        })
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_listed_server_is_one_trek_can_add() {
        let mut ids = std::collections::HashSet::new();
        for e in &ENTRIES {
            assert!(ids.insert(e.id), "{} is listed twice", e.id);
            assert!(
                e.url.starts_with("https://") && crate::settings::is_mcp_url(e.url),
                "{}",
                e.url
            );
            assert!(e.docs.starts_with("https://"), "{}", e.docs);
            // A name an agent can put in a tool's name, and a line that fits a row.
            assert!(
                e.id.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()),
                "{}",
                e.id
            );
            assert!(e.about.ends_with('.') && e.about.len() <= 80, "{}", e.about);
            let server = e.server();
            assert!(server.enabled && server.is_http() && !server.signed_in);
            assert_eq!(at(&server.summary()), Some(e));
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
}
