//! The product digest's work (`trek_core::staff::digest`, docs/product-digest-and-events.md): on
//! its schedule, or when the owner makes one, Trek reads the sources that are on through the
//! connections the user already has, writes the digest and hands it to the digest's reader as a
//! task over the staff's bus (`super::bot_staff`).
//!
//! The reading is Trek's own: no agent has a part in it, and every call is one of
//! `digest::CALLS`, checked as it's made. Reading the Keychain and the calls happen off the main
//! thread; picking what's new and redacting the few lines shown take no time, and
//! what's told is kept with the digest itself, in one save.

use super::Workspace;
use super::app_store_connect as asc;
use super::mcp::target_of;
use gpui_kit::Context;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;
use trek_agents::McpHub;
use trek_agents::mcp_remote::{self, Target};
use trek_core::bots::Platform;
use trek_core::bots::events;
use trek_core::bots::schedule::Schedule;
use trek_core::settings::McpServerConfig;
use trek_core::staff::bus::{DIGEST, role_said};
use trek_core::staff::digest::{self, PAGE, Pick, Reading, Report, Source};
use trek_core::staff::drafts::Draft;
use trek_core::staff::redact::Redactor;
use trek_core::staff::trail::{Entry, Kind};
use trek_core::staff::writer;
use trek_core::store::now_ms;
use trek_i18n::{Said, said};

const DAY: i64 = 24 * 60 * 60 * 1000;

/// What answers in place of a source, in tests and the isolated app.
pub type StandIn = Arc<dyn Fn(Source, &str, &Value) -> Result<Value, String> + Send + Sync>;

/// What can be asked about at a source, as last listed.
#[derive(Clone, Debug, PartialEq)]
pub enum Options {
    Listing,
    Listed(Vec<Pick>),
    Failed(Said),
}

#[derive(Default)]
pub struct DigestState {
    /// A digest is being read and written.
    pub busy: bool,
    options: HashMap<Source, Options>,
    stand_in: Option<StandIn>,
}

/// How a source is reached.
#[derive(Clone)]
pub(super) enum Through {
    Server(Box<McpServerConfig>),
    AppStore,
    StandIn(StandIn),
}

/// A source, ready to be asked.
enum Line {
    /// With the tools the owner turned off in Settings.
    Remote(Target, Vec<String>),
    AppStore(Box<McpHub>),
    StandIn(StandIn),
}

impl Through {
    async fn open(self, source: Source) -> Result<Line, Said> {
        match self {
            Through::StandIn(f) => Ok(Line::StandIn(f)),
            // Both read the Keychain.
            Through::AppStore => {
                let areas = ["releases", "testflight", "reviews", "reports"].map(String::from);
                tokio::task::spawn_blocking(move || asc::reader(&areas))
                    .await
                    .unwrap_or_else(|e| Err(e.to_string()))
                    .map(|h| Line::AppStore(Box::new(h)))
                    .map_err(Said::from)
            }
            Through::Server(s) => {
                let off = s.off_tools.clone();
                tokio::task::spawn_blocking(move || target_of(&s))
                    .await
                    .ok()
                    .flatten()
                    .map(|t| match source {
                        Source::GitHub => Line::Remote(github_to_read(t), off),
                        _ => Line::Remote(t, off),
                    })
                    .ok_or_else(|| said!("bot-digest-no-address"))
            }
        }
    }
}

/// GitHub's server as the digest asks it: its read-only address, with the tools for runs, which
/// aren't among those it offers by itself.
fn github_to_read(mut t: Target) -> Target {
    const PLAIN: &str = "https://api.githubcopilot.com/mcp";
    if t.url.trim_end_matches('/') == PLAIN {
        t.url = format!("{PLAIN}/readonly");
    }
    t.headers
        .retain(|(n, _)| !n.to_ascii_lowercase().starts_with("x-mcp-"));
    t.headers.extend([
        (
            "X-MCP-Toolsets".into(),
            "repos,issues,pull_requests,actions".into(),
        ),
        ("X-MCP-Readonly".into(), "true".into()),
    ]);
    t
}

impl Line {
    /// Call `tool`, if it's one a digest may: what it answered, as data.
    async fn ask(&self, source: Source, tool: &str, args: Value) -> Result<Value, Said> {
        if !source.may_call(tool, &args) {
            return Err(said!("bot-digest-not-called", tool = tool));
        }
        let answer = match self {
            Line::Remote(_, off) if off.iter().any(|t| t == tool) => {
                return Err(said!("bot-digest-tool-off", tool = tool));
            }
            Line::Remote(t, _) => mcp_remote::call(t, tool, args).await?,
            Line::AppStore(hub) => hub.call_json(asc::INNER, tool, args).await?,
            Line::StandIn(f) => f(source, tool, &args)?,
        };
        digest::payload(&answer)
    }

    /// What's at `source` since it was last read.
    async fn read(&self, source: Source, r: &Reading, now: i64) -> Result<Report, Said> {
        let Some(pick) = &r.pick else {
            return Err(match source {
                Source::Sentry => said!("bot-digest-first-sentry"),
                Source::AppStore => said!("bot-digest-first-app-store"),
                Source::GitHub => said!("bot-digest-first-github"),
            });
        };
        match source {
            Source::Sentry => {
                let new = digest::new_errors_query(r.floor(now), now);
                let args = digest::errors_asked(pick, &new, "new");
                let mut out =
                    digest::errors(&self.ask(source, "search_issues", args).await?, false)?;
                for q in ["is:unresolved is:escalating", "is:unresolved is:regressed"] {
                    let args = digest::errors_asked(pick, q, "freq");
                    out.add(digest::errors(
                        &self.ask(source, "search_issues", args).await?,
                        true,
                    )?);
                }
                Ok(out)
            }
            Source::AppStore => self.read_app_store(pick, r, now).await,
            Source::GitHub => self.read_github(pick).await,
        }
    }

    async fn read_app_store(&self, pick: &Pick, r: &Reading, now: i64) -> Result<Report, Said> {
        let source = Source::AppStore;
        let args = json!({ "app_id": pick.id, "sort": "-createdDate", "limit": PAGE });
        let mut out = digest::reviews(&self.ask(source, "reviews_list", args).await?)?;
        for (tool, crashes) in [
            ("beta_feedback_list_crashes", true),
            ("beta_feedback_list_screenshots", false),
        ] {
            // What a tester wrote comes only together with who they are, which stays here.
            let args = json!({ "app_id": pick.id, "limit": PAGE, "include_pii": true });
            out.add(digest::feedback(
                &self.ask(source, tool, args).await?,
                crashes,
            )?);
        }
        if r.vendor.trim().is_empty() {
            return Ok(out);
        }
        let (mut had, mut why) = (false, None);
        for ago in r.sales_days(now).rev() {
            let Some(day) = chrono::DateTime::from_timestamp_millis(now - ago * DAY) else {
                continue;
            };
            let day = day.format("%Y-%m-%d").to_string();
            if r.told.contains_key(&format!("sales:{day}")) {
                had = true;
                continue;
            }
            let args = json!({
                "vendor_number": r.vendor.trim(),
                "report_type": "SALES",
                "report_sub_type": "SUMMARY",
                "frequency": "DAILY",
                "report_date": day,
                "app_id": pick.id,
                "summary_only": true,
            });
            match self.ask(source, "analytics_sales_report", args).await {
                Ok(a) => {
                    out.add(digest::sales(&a, &day)?);
                    had = true;
                }
                Err(e) => why = Some(e),
            }
        }
        if !had {
            out.trouble = why.map(|e| said!("bot-digest-no-sales", why = e));
        }
        Ok(out)
    }

    async fn read_github(&self, pick: &Pick) -> Result<Report, Said> {
        let source = Source::GitHub;
        let (owner, repo) = pick.halves();
        let args = json!({ "query": format!("repo:{}", pick.id), "perPage": 5 });
        let (stars, branch) = digest::repository(
            &self.ask(source, "search_repositories", args).await?,
            &pick.id,
        )?;
        let args = json!({
            "owner": owner, "repo": repo, "state": "OPEN",
            "orderBy": "CREATED_AT", "direction": "DESC", "perPage": PAGE,
        });
        let mut out = digest::issues(&self.ask(source, "list_issues", args).await?)?;
        let args = json!({
            "owner": owner, "repo": repo, "state": "open",
            "sort": "created", "direction": "desc", "perPage": PAGE,
        });
        out.add(digest::pulls(
            &self.ask(source, "list_pull_requests", args).await?,
            &pick.id,
        )?);
        let args = json!({
            "method": "list_workflow_runs", "owner": owner, "repo": repo, "perPage": PAGE,
            "workflow_runs_filter": { "branch": branch, "status": "completed" },
        });
        // A token may be allowed all but this: the rest is still told.
        match self.ask(source, "actions_list", args).await {
            Ok(a) => out.add(digest::runs(&a, &branch)?),
            Err(e) => out.trouble = Some(said!("bot-digest-no-runs", why = e)),
        }
        out.stars = Some(stars);
        Ok(out)
    }

    /// What can be picked at Sentry or App Store Connect.
    async fn options(&self, source: Source, connection: &str) -> Result<Vec<Pick>, Said> {
        let pick = |id: String, label: &str, region: &str| Pick {
            connection: connection.into(),
            id,
            label: label.into(),
            region: region.into(),
        };
        let mut out = vec![];
        match source {
            Source::Sentry => {
                let orgs = self.ask(source, "find_organizations", json!({})).await?;
                for org in orgs["organizations"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .take(20)
                {
                    let Some(slug) = org["slug"].as_str() else {
                        continue;
                    };
                    let region = org["regionUrl"].as_str().unwrap_or_default();
                    let mut args = json!({ "organizationSlug": slug });
                    if !region.is_empty() {
                        args["regionUrl"] = json!(region);
                    }
                    let projects = self.ask(source, "find_projects", args).await?;
                    out.extend(
                        projects["projects"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter_map(|p| p["slug"].as_str())
                            .map(|p| pick(format!("{slug}/{p}"), p, region)),
                    );
                }
            }
            Source::AppStore => {
                let apps = self
                    .ask(source, "apps_list", json!({ "limit": PAGE }))
                    .await?;
                out.extend(
                    apps["apps"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|a| {
                            Some(pick(a["id"].as_str()?.into(), a["name"].as_str()?, ""))
                        }),
                );
            }
            Source::GitHub => {}
        }
        Ok(out)
    }
}

/// What can be picked at `source` through each of `through`, by its connection's name. One that
/// can't be listed only counts when none can.
pub(super) async fn list(
    source: Source,
    through: Vec<(String, Result<Through, Said>)>,
) -> Result<Vec<Pick>, Said> {
    let (mut picks, mut why) = (vec![], None);
    for (connection, through) in through {
        let listed = async {
            let line = through?.open(source).await?;
            line.options(source, &connection).await
        };
        match listed.await {
            Ok(l) => picks.extend(l),
            Err(e) => why = Some(e),
        }
    }
    match why {
        Some(e) if picks.is_empty() => Err(e),
        _ => Ok(picks),
    }
}

/// The errors of `pick` that happened more than `over` times, for a bot that starts on them
/// (`super::bot_events`): one of the digest's calls, and redacted as it is. `people`: names
/// that aren't to be in it, beside those that come with the errors and this computer's user's.
pub(super) async fn errors_over(
    through: Result<Through, Said>,
    pick: Pick,
    over: u32,
    mut people: Vec<String>,
) -> Result<events::Read, Said> {
    let line = through?.open(Source::Sentry).await?;
    let asked = events::errors_asked(&pick, over);
    let answer = line.ask(Source::Sentry, "search_issues", asked).await?;
    let names = tokio::task::spawn_blocking(owner_names).await;
    people.extend(names.unwrap_or_default());
    let home = Some(trek_core::paths::home().display().to_string());
    events::errors(&answer, &pick, over, |theirs| {
        people.extend(theirs);
        Redactor::new(home, people).keeping(&pick.id)
    })
}

/// `owner/repository` of the folder at `path`, where its origin is on GitHub. Runs Git.
fn on_github(path: &std::path::Path) -> Option<String> {
    let out = trek_core::procs::command("git")
        .arg("-C")
        .arg(path)
        .args(["remote", "get-url", "origin"])
        .output()
        .ok()?;
    github_name(String::from_utf8_lossy(&out.stdout).trim())
}

fn github_name(url: &str) -> Option<String> {
    let tail = url
        .split_once("github.com")?
        .1
        .trim_start_matches([':', '/'])
        .trim_end_matches('/')
        .trim_end_matches(".git");
    let (owner, repo) = tail.split_once('/')?;
    let plain = |s: &str| {
        !s.is_empty()
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    };
    (plain(owner) && plain(repo)).then(|| format!("{owner}/{repo}"))
}

/// The names this computer's user goes by: in no digest, whoever wrote them. Runs commands.
fn owner_names() -> Vec<String> {
    let said = |program: &str, args: &[&str]| -> Option<String> {
        let out = trek_core::procs::command(program)
            .args(args)
            .output()
            .ok()?;
        let said = String::from_utf8_lossy(&out.stdout).trim().to_string();
        (out.status.success() && !said.is_empty()).then_some(said)
    };
    let mut out = vec![];
    if trek_core::paths::isolated() {
        return out;
    }
    out.extend(said("git", &["config", "--global", "user.name"]));
    out.extend(said("git", &["config", "--global", "user.email"]));
    #[cfg(target_os = "macos")]
    out.extend(said("id", &["-F"]));
    out
}

impl Workspace {
    fn digest(&self) -> &digest::Digest {
        &self.staff().digest
    }

    /// The connections `source` can be read through.
    pub fn digest_connections(&self, source: Source) -> Vec<String> {
        if self.bots.staff.digest.stand_in.is_some() {
            return vec![source.name().into()];
        }
        let id = match source {
            Source::AppStore => {
                return match self.app_store_connect_tools() {
                    true => vec!["App Store Connect".into()],
                    false => vec![],
                };
            }
            Source::Sentry => "sentry",
            Source::GitHub => "github",
        };
        self.settings
            .tools
            .mcp_servers
            .iter()
            .filter(|s| self.for_agents(s))
            .filter(|s| trek_core::mcp_catalog::of(s).is_some_and(|e| e.id == id))
            .map(|s| s.name.clone())
            .collect()
    }

    pub(super) fn digest_through(&self, source: Source, connection: &str) -> Result<Through, Said> {
        if let Some(f) = &self.bots.staff.digest.stand_in {
            return Ok(Through::StandIn(f.clone()));
        }
        if !(self.digest_connections(source).iter()).any(|c| c == connection) {
            return Err(said!("bot-digest-connection-off", source = source.name()));
        }
        if source == Source::AppStore {
            return Ok(Through::AppStore);
        }
        (self.settings.tools.mcp_servers.iter())
            .find(|s| s.name == connection)
            .map(|s| Through::Server(Box::new(s.clone())))
            .ok_or_else(|| said!("bot-digest-connection-gone"))
    }

    /// Why no digest can be made now, in words for the owner.
    pub fn digest_cant(&self) -> Option<Said> {
        if let Some(why) = self.staff_waits() {
            return Some(why);
        }
        let staff = self.staff();
        if staff.paused {
            return Some(said!("bot-staff-paused"));
        }
        let Some(to) = staff.digest_reader().and_then(|b| self.bot(b)) else {
            return Some(said!("bot-digest-no-reader", role = role_said(DIGEST)));
        };
        if to.platform == Platform::GrokBot && to.replies.is_none() {
            return Some(said!("bot-digest-no-replies", bot = &to.name));
        }
        if staff.digest.ready().is_empty() {
            return Some(said!("bot-digest-reads-nothing"));
        }
        if staff.digest_open().is_some() {
            let asks = (self.staff().digest_open())
                .is_some_and(|r| r.tasks.iter().any(|t| Self::staff_asks(t.held.as_deref())));
            return Some(match asks {
                true => said!("bot-digest-waits-for-you"),
                false => said!("bot-digest-still-read", bot = &to.name),
            });
        }
        None
    }

    pub fn digest_busy(&self) -> bool {
        self.bots.staff.digest.busy
    }

    pub fn digest_options(&self, source: Source) -> Option<&Options> {
        self.bots.staff.digest.options.get(&source)
    }

    /// Turn `source` on or off. On, with nothing picked, it lists what can be.
    pub fn digest_switch(&mut self, source: Source, on: bool, cx: &mut Context<Self>) {
        if self.staff_shut(cx) {
            return;
        }
        self.bots.staff.staff.digest_switch(source, on, now_ms());
        self.staff_save();
        self.staff_log(Entry {
            kind: Kind::Changed,
            from: "you".into(),
            text: format!(
                "The digest {} {}",
                if on { "reads" } else { "no longer reads" },
                source.name()
            ),
            ..Default::default()
        });
        if on {
            self.digest_list(source, cx);
        }
        cx.notify();
    }

    pub fn digest_pick(&mut self, source: Source, pick: Pick, cx: &mut Context<Self>) {
        if self.staff_shut(cx) {
            return;
        }
        self.bots.staff.staff.digest_pick(source, pick, now_ms());
        self.staff_save();
        cx.notify();
    }

    /// The vendor number sales reports are asked for with: digits, or none.
    pub fn digest_vendor(&mut self, number: &str, cx: &mut Context<Self>) {
        if self.staff_shut(cx) {
            return;
        }
        let number: String = number
            .chars()
            .filter(char::is_ascii_digit)
            .take(20)
            .collect();
        let r = self.bots.staff.staff.digest.sources.entry(Source::AppStore);
        let r = r.or_default();
        if r.vendor != number {
            r.vendor = number;
            self.staff_save();
            cx.notify();
        }
    }

    pub fn digest_schedule(&mut self, schedule: Option<Schedule>, cx: &mut Context<Self>) {
        if self.staff_shut(cx) {
            return;
        }
        let d = &mut self.bots.staff.staff.digest;
        if d.schedule != schedule {
            d.schedule = schedule;
            // From now: a time that's past today doesn't make one at once.
            d.last = now_ms();
            d.tried = None;
            self.staff_save();
        }
        cx.notify();
    }

    /// Whether a digest for a routine outside Trek goes without the owner's OK.
    pub fn digest_unasked(&mut self, unasked: bool, cx: &mut Context<Self>) {
        if self.staff_shut(cx) {
            return;
        }
        let to = self.staff().digest_reader().map(String::from);
        let to = to.filter(|_| unasked);
        if self.digest().unasked == to {
            return;
        }
        self.bots.staff.staff.digest.unasked = to;
        self.staff_save();
        self.staff_log(Entry {
            kind: Kind::Changed,
            from: "you".into(),
            text: match unasked {
                true => "Digests go without asking",
                false => "Digests wait for your OK before they leave Trek",
            }
            .into(),
            ..Default::default()
        });
        cx.notify();
    }

    /// List what can be picked at `source`, and pick it when there's only one.
    pub fn digest_list(&mut self, source: Source, cx: &mut Context<Self>) {
        let connections = self.digest_connections(source);
        if connections.is_empty() {
            return;
        }
        let through: Vec<(String, Result<Through, Said>)> = (connections.into_iter())
            .map(|c| (c.clone(), self.digest_through(source, &c)))
            .collect();
        (self.bots.staff.digest.options).insert(source, Options::Listing);
        let folders: Vec<_> = self.projects.iter().map(|p| p.path.clone()).collect();
        let listing = trek_core::runtime().spawn(async move {
            if source == Source::GitHub {
                // The repositories the user works on in Trek.
                return tokio::task::spawn_blocking(move || {
                    let mut names: Vec<String> =
                        folders.iter().filter_map(|f| on_github(f)).collect();
                    names.sort();
                    names.dedup();
                    let pick = |connection: &String, id: &String| Pick {
                        connection: connection.clone(),
                        label: id.clone(),
                        id: id.clone(),
                        region: String::new(),
                    };
                    (through.iter())
                        .flat_map(|(c, _)| names.iter().map(move |n| pick(c, n)))
                        .collect()
                })
                .await
                .map_err(|e| e.to_string().into());
            }
            list(source, through).await
        });
        cx.spawn(async move |this, cx| {
            let listed = listing.await.unwrap_or_else(|e| Err(e.to_string().into()));
            let _ = this.update(cx, |ws, cx| {
                let options = match listed {
                    Ok(picks) => {
                        let none = ws.digest().reading(source).pick.is_none();
                        if let ([one], true) = (&picks[..], none) {
                            ws.digest_pick(source, one.clone(), cx);
                        }
                        Options::Listed(picks)
                    }
                    Err(e) => Options::Failed(e),
                };
                ws.bots.staff.digest.options.insert(source, options);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// The owner asks for a digest now.
    pub fn digest_make(&mut self, cx: &mut Context<Self>) -> Result<(), Said> {
        if let Some(why) = self.digest_cant() {
            return Err(why);
        }
        if !self.bots.staff.digest.busy {
            self.digest_start(cx);
        }
        Ok(())
    }

    /// The watch: a digest that's due is made, once.
    #[doc(hidden)]
    pub fn digest_tick(&mut self, cx: &mut Context<Self>) {
        let now = now_ms();
        if self.bots.staff.staff.digest.clock(now) {
            self.staff_save();
        }
        if self.bots.staff.digest.busy || !self.digest().due(now) {
            return;
        }
        if self.staff().digest_open().is_some() {
            // The owner hasn't sent the last one, or it's being read: the next covers this time.
            let d = &mut self.bots.staff.staff.digest;
            d.started(now);
            d.note = Some((now, said!("bot-digest-skipped")));
            self.staff_save();
            return cx.notify();
        }
        if self.digest_cant().is_none() {
            self.digest_start(cx);
        }
    }

    fn digest_start(&mut self, cx: &mut Context<Self>) {
        let now = now_ms();
        let d = &mut self.bots.staff.staff.digest;
        d.started(now);
        let ready: Vec<(Source, Reading, Result<Through, Said>)> = (d.ready().into_iter())
            .map(|(s, r)| {
                let connection = r.pick.as_ref().map(|p| p.connection.clone());
                let through = self.digest_through(s, &connection.unwrap_or_default());
                (s, r, through)
            })
            .collect();
        self.bots.staff.digest.busy = true;
        self.staff_save();
        let mut people = self.device_names();
        let reading = trek_core::runtime().spawn(async move {
            // That this run started is on disk before anything is read.
            let names = tokio::task::spawn_blocking(|| {
                writer::flush();
                owner_names()
            });
            people.extend(names.await.unwrap_or_default());
            let mut reports = vec![];
            for (source, reading, through) in ready {
                let report = async {
                    let line = through?.open(source).await?;
                    line.read(source, &reading, now).await
                };
                let report = report.await;
                reports.push((source, reading.pick, report));
            }
            (reports, people)
        });
        cx.spawn(async move |this, cx| {
            let read = reading.await;
            let _ = this.update(cx, |ws, cx| {
                ws.bots.staff.digest.busy = false;
                match read {
                    Ok((reports, people)) => ws.digest_read(reports, people, cx),
                    Err(e) => tracing::warn!("a digest wasn't read: {e}"),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// What this computer's user calls their devices: often their own name.
    pub(super) fn device_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.paired_devices().into_iter().map(|d| d.name).collect();
        names.extend(self.machines.list.iter().map(|m| m.entry.name.clone()));
        names
    }

    /// Every source answered, or didn't: write the digest, and hand it over.
    fn digest_read(
        &mut self,
        reports: Vec<(Source, Option<Pick>, Result<Report, Said>)>,
        people: Vec<String>,
        cx: &mut Context<Self>,
    ) {
        // Paused, or left without a reader, meanwhile: nothing counts as told, and it's made
        // again when it can go.
        if self.digest_cant().is_some() {
            let d = &mut self.bots.staff.staff.digest;
            d.tried = Some(now_ms());
            return self.staff_save();
        }
        // What was turned off, or picked anew, while it was read isn't told.
        let reports = reports
            .into_iter()
            .filter(|(s, pick, _)| {
                let r = self.digest().reading(*s);
                r.ready() && r.pick == *pick
            })
            .map(|(s, _, r)| (s, r))
            .collect();
        let home = Some(trek_core::paths::home().display().to_string());
        let now = now_ms();
        let staff = &mut self.bots.staff.staff;
        let Some(mut written) = staff.digest.write(reports, home, people, now) else {
            return self.staff_save();
        };
        // Nothing Trek holds in secret is in it, whoever wrote it: before it's kept, as what's
        // shown is what's sent.
        let known = trek_core::session_secrets::known();
        let scrub = |t: &str| trek_core::session_secrets::scrub(t, &known).into_owned();
        (written.text, written.gist) = (scrub(&written.text), scrub(&written.gist));
        let (text, undo) = (written.text.clone(), written.undo.clone());
        match staff.send_digest(written, now) {
            Ok((request, task)) => {
                let to = self.staff().digest_reader().unwrap_or_default().to_string();
                // One save, with what it told.
                self.staff_save();
                self.staff_log(Entry {
                    kind: Kind::Task,
                    request,
                    task,
                    from: "trek".into(),
                    to,
                    trust: "outside".into(),
                    text,
                    ..Default::default()
                });
                // Once that's on disk, it goes: a crash in between sends it at most late.
                let saved = trek_core::runtime().spawn_blocking(writer::flush);
                self.bots.staff.digest.busy = true;
                cx.spawn(async move |this, cx| {
                    let _ = saved.await;
                    let _ = this.update(cx, |ws, cx| {
                        ws.bots.staff.digest.busy = false;
                        ws.staff_pump(cx);
                        cx.notify();
                    });
                })
                .detach();
            }
            Err(e) => {
                tracing::warn!("a digest didn't go: {e}");
                staff.digest.put_back(undo, now);
                self.staff_save();
            }
        }
    }

    // ---------- drafts ----------

    /// Drafts of posts in an answer of the digest's reader's go to the owner.
    pub(super) fn staff_take_drafts(
        &mut self,
        bot: &str,
        request: &str,
        answer: &str,
        cx: &mut Context<Self>,
    ) {
        let (new, left) = (self.bots.staff.staff).take_drafts(bot, request, answer, now_ms());
        let name = (self.bot(bot)).map_or_else(|| said!("bot-someone"), |b| (&b.name).into());
        if left > 0 {
            self.staff_alert(said!("bot-posts-full", bot = &name), cx);
        }
        if new == 0 {
            return;
        }
        self.staff_save();
        self.staff_alert(said!("bot-posts-new", bot = name, count = new), cx);
        cx.notify();
    }

    /// The owner is done with draft `id`.
    pub fn staff_draft_done(&mut self, id: &str, cx: &mut Context<Self>) -> Option<Draft> {
        let d = self.bots.staff.staff.draft_done(id)?;
        self.staff_save();
        cx.notify();
        Some(d)
    }

    /// Answer for every source with `f` from now on: tests, and the isolated app.
    #[doc(hidden)]
    pub fn digest_stand_in(&mut self, f: StandIn, cx: &mut Context<Self>) {
        self.bots.staff.digest.stand_in = Some(f);
        cx.notify();
    }

    #[cfg(feature = "shots")]
    pub(super) fn digest_stand_in_gone(&mut self) {
        self.bots.staff.digest.stand_in = None;
    }

    /// For the isolated app, after `bots staff demo`: an invented app's Sentry, App Store and
    /// GitHub answer from memory, and Scout, the routine, gets the digest. `drafts`: it has
    /// answered with two posts.
    #[cfg(feature = "shots")]
    pub fn digest_demo(&mut self, drafts: bool, cx: &mut Context<Self>) -> Result<(), String> {
        use trek_core::staff::bus::{self, Member};
        let scout = (self.bots.bots.iter().find(|b| b.name == "Scout"))
            .map(|b| b.id.clone())
            .ok_or("run `bots staff demo` first")?;
        let lead = self
            .staff()
            .lead
            .clone()
            .ok_or("run `bots staff demo` first")?;
        let members = (self.staff().members.iter().cloned())
            .map(|m| Member {
                role: match bus::reads_digest(&m.role) || m.bot == scout {
                    true if m.bot == scout => DIGEST.into(),
                    true => "Writing".into(),
                    false => m.role,
                },
                bot: m.bot,
            })
            .collect();
        self.staff_set(&lead, members, cx)?;
        self.digest_stand_in(Arc::new(demo_answers), cx);
        for (s, id) in [
            (Source::Sentry, "marlow/kite"),
            (Source::AppStore, "1"),
            (Source::GitHub, "marlow/kite"),
        ] {
            let pick = Pick {
                connection: s.name().into(),
                id: id.into(),
                label: "Kite".into(),
                region: String::new(),
            };
            self.digest_pick(s, pick, cx);
            self.digest_switch(s, true, cx);
        }
        self.digest_vendor("80001234", cx);
        self.digest_make(cx)?;
        if drafts {
            let said = "<draft for=\"X\">\nKite 2.4 opens big folders twice as fast. If yours took a while, try it again.\n</draft>\n<draft for=\"Reddit\" link=\"https://www.reddit.com/r/kites/comments/abc123/\">\nYou can do this in Kite: hold the folder and pick Pin to top.\n</draft>";
            self.staff_take_drafts(&scout, "", said, cx);
        }
        Ok(())
    }
}

/// What the invented app's three places answer.
#[cfg(feature = "shots")]
fn demo_answers(_: Source, tool: &str, _: &Value) -> Result<Value, String> {
    let ago = |hours: i64| {
        chrono::DateTime::from_timestamp_millis(now_ms() - hours * DAY / 24)
            .unwrap_or_default()
            .to_rfc3339()
    };
    let body = match tool {
        "search_issues" => json!({ "issues": [{
            "shortId": "KITE-7", "title": "Index out of range in /Users/robin/kite/list.swift",
            "occurrences": 41, "usersImpacted": 12, "firstSeen": ago(9), "substatus": "new",
        }] }),
        "reviews_list" => json!({ "reviews": [
            { "id": "r1", "rating": 5, "title": "Finally", "body": "Opens my huge folders at once.", "reviewer": "kitefan", "created_date": ago(20) },
            { "id": "r2", "rating": 2, "title": "Widget", "body": "The widget is empty. Write me at robin@example.com. Regards, Robin", "reviewer": "robin_p", "created_date": ago(30) },
        ] }),
        "beta_feedback_list_crashes" => json!({ "crashes": [] }),
        "beta_feedback_list_screenshots" => json!({ "screenshots": [{
            "id": "f1", "email": "ada@example.com", "comment": "The pin button is hard to hit.",
            "deviceModel": "iPhone18_1", "osVersion": "27.2", "createdDate": ago(15),
        }] }),
        "analytics_sales_report" => json!({ "summary": {
            "by_product_type": { "1F": 63 }, "proceeds_by_currency": { "USD": 41.86 },
        } }),
        "search_repositories" => json!({ "items": [{
            "full_name": "marlow/kite", "stargazers_count": 1284, "default_branch": "main",
        }] }),
        "list_issues" => json!({ "issues": [{
            "number": 212, "title": "Sort pinned folders by name", "created_at": ago(26), "user": { "login": "robin-p" },
        }] }),
        "list_pull_requests" => json!({ "pull_requests": [{
            "number": 213, "title": "Dutch translation", "created_at": ago(12), "user": { "login": "jdevries" },
            "head": { "repo": { "full_name": "jdevries/kite" } },
        }] }),
        "actions_list" => json!({ "workflow_runs": [{
            "id": 9, "name": "Tests", "run_number": 88, "conclusion": "failure", "head_branch": "main", "created_at": ago(5),
        }] }),
        "apps_list" => json!({ "apps": [{ "id": "1", "name": "Kite" }] }),
        "find_organizations" => json!({ "organizations": [{ "slug": "marlow" }] }),
        "find_projects" => json!({ "projects": [{ "slug": "kite" }] }),
        _ => return Err(format!("no {tool} here")),
    };
    Ok(json!({ "structuredContent": body, "content": [] }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn github_is_asked_to_read_only() {
        let t = github_to_read(Target {
            name: "GitHub".into(),
            sign_in: "GitHub".into(),
            url: "https://api.githubcopilot.com/mcp/".into(),
            headers: vec![
                ("Authorization".into(), "Bearer x".into()),
                ("x-mcp-toolsets".into(), "all".into()),
            ],
            signed_in: false,
        });
        assert_eq!(t.url, "https://api.githubcopilot.com/mcp/readonly");
        assert_eq!(t.headers.len(), 3);
        assert!(t.headers.iter().all(|(_, v)| v != "all"));
    }

    #[test]
    fn a_repository_is_known_by_its_origin() {
        for url in [
            "https://github.com/marlow/kite.git",
            "git@github.com:marlow/kite.git",
            "ssh://git@github.com/marlow/kite",
            "https://token@github.com/marlow/kite/",
        ] {
            assert_eq!(github_name(url).as_deref(), Some("marlow/kite"), "{url}");
        }
        assert_eq!(github_name("https://gitlab.com/marlow/kite"), None);
        assert_eq!(github_name("https://github.com/marlow"), None);
        assert_eq!(github_name("https://github.com/a/b/c d"), None);
    }
}
