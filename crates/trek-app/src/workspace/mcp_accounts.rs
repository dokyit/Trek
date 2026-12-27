//! The accounts of the user's connections (`trek_core::mcp_accounts`): one sign-in for all of a
//! Google account's apps, switching one app or the whole account on and off, removing it, and
//! finding out whose the sign-ins are that an earlier Trek made one by one.
//!
//! A sign-in that comes back is kept under a name of its own first, then the connections are
//! pointed at it and the settings saved, and only then are the sign-ins it takes the place of
//! deleted: whatever happens in between, every connection has one that works.

use super::Workspace;
use super::mcp::{McpSignIn, is_for_muse, next_sign_in, open_sign_in_page};
use super::mcp_phone::SignInPage;
use gpui_kit::Context;
use trek_agents::mcp_oauth::{self, Begun, Saved};
use trek_agents::mcp_remote;
use trek_core::mcp_accounts::{self, Account, Family, Group, Left, Row, SignedIn};
use trek_core::mcp_catalog::{self, Access, Entry};
use trek_core::settings::{McpServerConfig, SignInClient, secrets};
use trek_i18n::{Said, said};

/// How long after asking whose the sign-ins are Trek may ask again.
const ASK_AGAIN: std::time::Duration = std::time::Duration::from_secs(30);

/// What a sign-in to an account is for. How far it's got is in `Workspace::mcp_sign_ins`, by the
/// same key: the connection it was started from, or a made-up one for a new account
/// ([`Workspace::new_account_sign_ins`]).
#[derive(Debug, Clone, PartialEq)]
pub struct AccountAsk {
    pub family: Family,
    /// The account's connections; none: a new account.
    pub from: Vec<String>,
    /// Whose it is, where that's known.
    pub address: String,
    /// The apps it asks for.
    pub asked: Vec<&'static Entry>,
    /// Of those, the ones the user just switched on.
    pub on: Vec<&'static Entry>,
    /// The client it was asked to sign in as: the user's own (`true`) or Trek's. `None`: the one
    /// the account's sign-in was made with, or for a new account the one picked.
    pub as_own: Option<bool>,
    /// The client that came to, once it's known. Not what it goes as again: a sign-in that
    /// couldn't be read (it's locked) may be readable by then.
    pub went_as: Option<bool>,
}

/// What a sign-in under way tells the workspace.
enum Step {
    /// It signs in as the user's own client (`true`), or as Trek's.
    As(bool),
    Browser(SignInPage),
    Done {
        key: String,
        address: String,
        /// It said itself whose it is ([`SignedIn::sure`]).
        sure: bool,
        given: Vec<&'static Entry>,
    },
    Failed(Said),
}

impl Workspace {
    /// The account connection `name` belongs to.
    pub fn account_of(&self, name: &str) -> Option<(Family, Account)> {
        mcp_accounts::account_of(&self.settings.tools.mcp_servers, name)
    }

    /// Whether signing in to `family` needs nothing more from the user: there's a client to sign
    /// in as, where it takes one.
    pub fn can_sign_in_to(&self, family: Family) -> bool {
        (family.setup()).is_none_or(|s| self.settings.tools.sign_in_client(s).is_some())
    }

    /// The sign-ins to a new account of `family` under way, or that failed, by their keys.
    pub fn new_account_sign_ins(&self, family: Family) -> Vec<(String, AccountAsk)> {
        let mut all: Vec<_> = (self.mcp_asks.iter())
            .filter(|(k, a)| {
                a.family == family && a.from.is_empty() && self.mcp_sign_ins.contains_key(*k)
            })
            .map(|(k, a)| (k.clone(), a.clone()))
            .collect();
        let number = |k: &str| k.rsplit('+').next().and_then(|n| n.parse::<u64>().ok());
        all.sort_by_key(|(k, _)| number(k));
        all
    }

    /// The connections as they're listed: as [`mcp_accounts::rows`] has them, and a family's block
    /// from the sign-in to its first account on.
    pub fn connection_rows(&self) -> Vec<Row> {
        let mut rows = mcp_accounts::rows(&self.settings.tools.mcp_servers);
        for family in [Family::Google, Family::Microsoft] {
            let here = |r: &Row| matches!(r, Row::Group(g) if g.family == family);
            if !rows.iter().any(here) && !self.new_account_sign_ins(family).is_empty() {
                let accounts = vec![];
                rows.push(Row::Group(Group { family, accounts }));
            }
        }
        rows
    }

    /// The sign-in of `account` that's under way or failed: its key, and how far it's got.
    pub fn account_sign_in(&self, account: &Account) -> Option<(String, McpSignIn)> {
        (account.connections.iter())
            .find_map(|c| Some((c.clone(), self.mcp_sign_ins.get(c)?.clone())))
    }

    /// Sign in to another account of `family`, for `apps` (none named: all of them). What it's
    /// under way as, in `mcp_sign_ins`.
    pub fn add_connected_account(
        &mut self,
        family: Family,
        apps: &[&'static Entry],
        cx: &mut Context<Self>,
    ) -> Option<String> {
        if family.setup().is_none() {
            // Each of these apps signs in itself: a connection first, then its sign-in.
            let entry = apps.first().copied().or(family.apps().first().copied())?;
            return self.add_mcp_account(entry, cx);
        }
        let key = format!("{}+{}", family.id(), next_sign_in());
        let asked = match apps.is_empty() {
            true => family.apps(),
            false => apps.to_vec(),
        };
        let ask = AccountAsk {
            family,
            from: vec![],
            address: String::new(),
            asked,
            on: vec![],
            as_own: None,
            went_as: None,
        };
        self.start_account_sign_in(&key, ask, cx);
        Some(key)
    }

    /// Sign in to the account connection `name` belongs to again: one sign-in for every app it
    /// has, and for `on`, which are switched on with it. It's signed in to as the client it was
    /// made with: one made for one person, or by an organisation, may be the only one let in.
    pub fn sign_in_connected_account(
        &mut self,
        name: &str,
        on: &[&'static Entry],
        cx: &mut Context<Self>,
    ) {
        self.sign_in_connected_account_as(name, on, None, cx);
    }

    /// The same, as the user's own client (`Some(true)`) or Trek's when one is named.
    pub(super) fn sign_in_connected_account_as(
        &mut self,
        name: &str,
        on: &[&'static Entry],
        as_own: Option<bool>,
        cx: &mut Context<Self>,
    ) {
        let Some((family, account)) = self.account_of(name) else {
            return;
        };
        if family.setup().is_none() {
            return self.sign_in_mcp_server(name, cx);
        }
        if (account.connections.iter())
            .any(|c| self.mcp_sign_ins.get(c).is_some_and(McpSignIn::busy))
        {
            return;
        }
        for c in &account.connections {
            self.mcp_sign_ins.remove(c);
            self.mcp_asks.remove(c);
        }
        let mut asked = mcp_accounts::apps_to_ask(&account, on);
        if asked.is_empty() {
            // Everything was refused the last time: that's what's asked for again.
            asked = account.refused().map(|a| a.entry).collect();
        }
        let ask = AccountAsk {
            family,
            from: account.connections.clone(),
            address: account.address.clone(),
            asked,
            on: on.to_vec(),
            as_own,
            went_as: None,
        };
        self.start_account_sign_in(name, ask, cx);
    }

    /// Start the sign-in `key` over, for `apps` when given: the one that failed, or one whose
    /// page in the browser leads nowhere.
    pub fn retry_account_sign_in(
        &mut self,
        key: &str,
        apps: Option<Vec<&'static Entry>>,
        cx: &mut Context<Self>,
    ) {
        let Some(ask) = self.mcp_asks.get(key).cloned() else {
            return self.sign_in_mcp_server(key, cx);
        };
        self.start_over(key, ask, apps, cx);
    }

    /// The client the sign-in `key`, which waits on the browser or failed, could go as instead:
    /// the user's own (`true`) or Trek's. `None` where there's only the one.
    pub fn other_client(&self, key: &str) -> Option<bool> {
        let (McpSignIn::Waiting { .. } | McpSignIn::OnPhone(_) | McpSignIn::Failed(_)) =
            self.mcp_sign_ins.get(key)?
        else {
            return None;
        };
        let ask = self.mcp_asks.get(key)?;
        let other = !ask.went_as?;
        let client = (self.settings.tools).client_of(ask.family.setup()?, other);
        client.map(|_| other)
    }

    /// Start the sign-in `key` over as the other of the two clients, for `apps` when given: what
    /// to do when Google says no to this one on its own page, which never comes back to say so.
    /// What new accounts sign in as stays as it was picked.
    pub fn sign_in_as_other_client(
        &mut self,
        key: &str,
        apps: Option<Vec<&'static Entry>>,
        cx: &mut Context<Self>,
    ) {
        let Some(other) = self.other_client(key) else {
            return;
        };
        let Some(mut ask) = self.mcp_asks.get(key).cloned() else {
            return;
        };
        ask.as_own = Some(other);
        self.start_over(key, ask, apps, cx);
    }

    fn start_over(
        &mut self,
        key: &str,
        mut ask: AccountAsk,
        apps: Option<Vec<&'static Entry>>,
        cx: &mut Context<Self>,
    ) {
        self.cancel_mcp_sign_in(key, cx);
        if let Some(apps) = apps.filter(|a| !a.is_empty()) {
            ask.asked = apps;
        }
        self.start_account_sign_in(key, ask, cx);
    }

    fn start_account_sign_in(&mut self, key: &str, ask: AccountAsk, cx: &mut Context<Self>) {
        let Some(setup) = ask.family.setup() else {
            return;
        };
        self.mcp_asks.insert(key.to_string(), ask.clone());
        let tools = &self.settings.tools;
        let named = ask.as_own.and_then(|own| tools.client_of(setup, own));
        // Which client made the account's sign-in is kept with it, in the Keychain: read below.
        let made = match ask.as_own {
            Some(_) => vec![],
            None => (tools.mcp_servers.iter())
                .filter(|s| s.signed_in && ask.from.contains(&s.name))
                .map(|s| s.sign_in_key().to_string())
                .collect(),
        };
        let both = [true, false].map(|own| tools.client_of(setup, own));
        let Some(client) = named.or_else(|| tools.sign_in_client(setup)) else {
            let why = said!("mcp-account-client-first", vendor = setup.name);
            self.mcp_sign_ins
                .insert(key.to_string(), McpSignIn::Failed(why));
            cx.notify();
            return;
        };
        let id = next_sign_in();
        self.mcp_sign_ins
            .insert(key.to_string(), McpSignIn::Starting(id));
        cx.notify();
        let (tx, rx) = async_channel::unbounded();
        let for_it = ask.clone();
        let taken = self.phone_ports_taken.clone();
        let work = trek_core::runtime().spawn(async move {
            let client = made_with(made, both).await.unwrap_or(client);
            let _ = tx.send(Step::As(client.is_own())).await;
            let step = match sign_in(setup.vendor, client, &for_it, &taken, &tx).await {
                Ok(done) => done,
                Err(why) => Step::Failed(why),
            };
            let _ = tx.send(step).await;
        });
        self.mcp_sign_in_work
            .insert(key.to_string(), work.abort_handle());
        let key = key.to_string();
        let task = cx.spawn(async move |this, cx| {
            while let Ok(step) = rx.recv().await {
                let over = this.update(cx, |this, cx| {
                    // Cancelled, or started again since: this one's news is old.
                    if this.mcp_sign_ins.get(&key).and_then(McpSignIn::id) != Some(id) {
                        if let Step::Done { key, .. } = step {
                            delete_sign_in(key);
                        }
                        return true;
                    }
                    cx.notify();
                    match step {
                        Step::As(own) => {
                            if let Some(ask) = this.mcp_asks.get_mut(&key) {
                                ask.went_as = Some(own);
                            }
                            return false;
                        }
                        Step::Browser(page) => {
                            let url = page.url.clone();
                            if this.hand_to_phone(&key, id, page) {
                                this.mcp_sign_ins
                                    .insert(key.clone(), McpSignIn::OnPhone(id));
                                return false;
                            }
                            // Muse asks by the app's name, or a connection's.
                            let muse = is_for_muse(&key)
                                || ask.from.iter().any(|c| is_for_muse(c))
                                || ask.asked.iter().any(|e| is_for_muse(e.id));
                            match muse {
                                true => cx.emit(super::WorkspaceEvent::OpenInBrowser(url.clone())),
                                false => open_sign_in_page(&url, cx),
                            }
                            this.mcp_sign_ins
                                .insert(key.clone(), McpSignIn::Waiting { id, url });
                            return false;
                        }
                        Step::Failed(why) => {
                            this.mcp_sign_ins
                                .insert(key.clone(), McpSignIn::Failed(why));
                        }
                        Step::Done {
                            key: kept,
                            address,
                            sure,
                            given,
                        } => {
                            this.mcp_sign_ins.remove(&key);
                            this.mcp_asks.remove(&key);
                            // Before what it's put into: the connection may go, as one the
                            // account had already, which isn't the sign-in given up.
                            this.phone_is_done(&key);
                            let came = SignedIn {
                                family: ask.family,
                                key: kept,
                                address,
                                sure,
                                from: ask.from.clone(),
                                asked: ask.asked.clone(),
                                given,
                                switched_on: ask.on.clone(),
                            };
                            this.signed_in_account(&came, cx);
                        }
                    }
                    this.mcp_sign_in_work.remove(&key);
                    this.phone_is_done(&key);
                    true
                });
                if !matches!(over, Ok(false)) {
                    break;
                }
            }
        });
        self.keep(task);
    }

    /// Put a sign-in that came back into the connections, and check them.
    fn signed_in_account(&mut self, came: &SignedIn, cx: &mut Context<Self>) {
        // Those on this very sign-in already stay whose they were.
        let had: Vec<String> = (self.settings.tools.mcp_servers.iter())
            .filter(|s| s.signed_in && s.sign_in_key() == came.key)
            .map(|s| s.name.clone())
            .collect();
        let left = mcp_accounts::adopt(&mut self.settings.tools.mcp_servers, came);
        let check = left.check.clone();
        // A bot that looks in an inbox by itself does only while it's surely the same one: what
        // the sign-in said counts, not whose it was meant to be.
        let who = if came.sure { came.address.as_str() } else { "" };
        let signed_in: Vec<String> = (self.settings.tools.mcp_servers.iter())
            .filter(|s| s.is_http() && s.sign_in == came.key && !had.contains(&s.name))
            .map(|s| s.name.clone())
            .collect();
        for name in signed_in {
            self.events_signed_in(&name, who);
        }
        self.settle_connections(left, cx);
        for name in check {
            mcp_remote::forget(&name);
            self.check_mcp_server(&name, cx);
        }
    }

    /// What's left to do once connections changed hands: the settings saved, then what nothing
    /// uses any more deleted, and no bot left with a connection that's gone.
    pub(super) fn settle_connections(&mut self, left: Left, cx: &mut Context<Self>) {
        // A change to one of them that was being saved goes with it.
        let (changes, rest) = std::mem::take(&mut self.mcp_saving)
            .into_iter()
            .partition::<Vec<_>, _>(|s| s.changes_one_of(&left.removed));
        self.mcp_saving = rest;
        for gone in &left.removed {
            self.mcp_checks.remove(&gone.name);
            self.cancel_mcp_sign_in(&gone.name, cx);
            mcp_remote::forget(&gone.name);
            // No bot keeps it: the next account added may be given its name.
            self.bots_forget_connection(&gone.name);
        }
        self.save_settings(cx);
        // Not while the settings on disk still point at them.
        if let Err(e) = self.settings.save() {
            tracing::warn!("sign-ins nothing uses were kept, as the settings weren't saved: {e}");
            return;
        }
        for key in left.unused {
            delete_sign_in(key);
        }
        // Queued now, so before anything a server added by the same name keeps.
        let tokens = left.removed.clone();
        self.keychain.push(move || {
            for server in tokens.iter().chain(changes.iter().map(|c| &c.server)) {
                server.forget_secrets(None);
            }
        });
        let now = self.settings.tools.mcp_servers.clone();
        for gone in left.removed {
            // Another Microsoft account's own sign-in, kept in files of its own; the last one on
            // the sign-in Microsoft's servers share signs that out. Not from an isolated process
            // (tests, the verify app): that sign-in is in the user's own Keychain.
            let last =
                mcp_catalog::last_shared_sign_in(&gone, &now) && !trek_core::paths::isolated();
            let now = now.clone();
            trek_core::runtime().spawn_blocking(move || {
                mcp_catalog::forget_account_files(&gone, &now);
                if last && !mcp_catalog::log_out_shared(&gone) {
                    tracing::warn!(
                        "couldn't sign {} out of Microsoft's shared sign-in",
                        gone.name
                    );
                }
            });
        }
    }

    /// Switch `entry` on or off in the account connection `name` belongs to. Off, nothing is
    /// signed out. On, it goes to the browser only when the account's sign-in doesn't cover it.
    pub fn set_account_app(
        &mut self,
        name: &str,
        entry: &'static Entry,
        on: bool,
        cx: &mut Context<Self>,
    ) {
        let Some((family, account)) = self.account_of(name) else {
            return;
        };
        let Some(app) = account.app(entry).cloned() else {
            return;
        };
        let has = !app.connections.is_empty();
        if !on || app.signed_in || (has && family.setup().is_none()) {
            mcp_accounts::switch_connections(
                &mut self.settings.tools.mcp_servers,
                &app.connections,
                on,
            );
            self.save_settings(cx);
            if on {
                for c in &app.connections {
                    self.check_mcp_server(c, cx);
                }
            }
            return;
        }
        if family.setup().is_none() {
            // Microsoft's: another of its servers, on the sign-in the account has.
            let taken = self.mcp_servers_and_saving();
            let servers = &mut self.settings.tools.mcp_servers;
            let Some(first) = servers.iter().find(|s| s.name == account.lead()).cloned() else {
                return;
            };
            let mut server = entry.another_account(&taken);
            mcp_catalog::share_cache(&mut server, &first);
            let name = server.name.clone();
            servers.push(server);
            self.save_settings(cx);
            self.check_mcp_server(&name, cx);
            return;
        }
        // The account's sign-in may cover it already (it was given, then removed).
        let shared = (self.settings.tools.mcp_servers.iter())
            .find(|s| account.has(&s.name) && s.signed_in && !s.sign_in.is_empty())
            .map(|s| s.sign_in.clone());
        let name = name.to_string();
        let Some(key) = shared else {
            return self.sign_in_connected_account(&name, &[entry], cx);
        };
        if (account.connections.iter())
            .any(|c| self.mcp_sign_ins.get(c).is_some_and(McpSignIn::busy))
        {
            return;
        }
        // Under way from the click, so a phone that asked hears so and keeps looking.
        let id = next_sign_in();
        self.mcp_sign_ins
            .insert(name.clone(), McpSignIn::Starting(id));
        cx.notify();
        let asked = key.clone();
        let covers = trek_core::runtime().spawn_blocking(move || {
            (secrets::mcp_sign_in(&asked).and_then(|t| Saved::parse(&t)))
                .and_then(|s| s.scope)
                .is_some_and(|scope| mcp_accounts::gives(&scope, entry))
        });
        let task = cx.spawn(async move |this, cx| {
            let covers = covers.await.unwrap_or(false);
            let _ = this.update(cx, |this, cx| {
                if this.mcp_sign_ins.get(&name).and_then(McpSignIn::id) != Some(id) {
                    return; // Cancelled meanwhile.
                }
                this.mcp_sign_ins.remove(&name);
                match covers {
                    true => {
                        this.phone_is_done(&name);
                        let came = SignedIn {
                            family,
                            key,
                            address: account.address.clone(),
                            sure: true,
                            from: account.connections.clone(),
                            asked: vec![entry],
                            given: vec![entry],
                            switched_on: vec![entry],
                        };
                        this.signed_in_account(&came, cx);
                        cx.notify();
                    }
                    false => this.sign_in_connected_account(&name, &[entry], cx),
                }
            });
        });
        self.keep(task);
    }

    /// Leave `entry`, which the account's sign-in came back without, off: nothing to put right.
    pub fn leave_app_off(&mut self, name: &str, entry: &'static Entry, cx: &mut Context<Self>) {
        let Some((_, account)) = self.account_of(name) else {
            return;
        };
        for s in self.settings.tools.mcp_servers.iter_mut() {
            if account.has(&s.name) && entry.is(s) {
                s.refused = false;
            }
        }
        self.save_settings(cx);
    }

    /// Switch the whole account connection `name` belongs to on or off.
    pub fn set_account_on(&mut self, name: &str, on: bool, cx: &mut Context<Self>) {
        let back = mcp_accounts::switch_account(&mut self.settings.tools.mcp_servers, name, on);
        self.save_settings(cx);
        for name in back {
            self.check_mcp_server(&name, cx);
        }
    }

    /// Remove the account connection `name` belongs to from Trek: its connections, what bots had
    /// of them, and its sign-in on this computer. Google isn't told to end it: that would end
    /// every sign-in the account gave this client, another computer's Trek too.
    pub fn remove_connected_account(&mut self, name: &str, cx: &mut Context<Self>) {
        let left = mcp_accounts::remove_account(&mut self.settings.tools.mcp_servers, name);
        self.settle_connections(left, cx);
    }

    /// Give up the sign-in `key`, or put away why it failed. One that was only just added to be
    /// signed in to, and never was, goes with it.
    pub fn cancel_account_sign_in(&mut self, key: &str, cx: &mut Context<Self>) {
        self.cancel_mcp_sign_in(key, cx);
        let servers = &self.settings.tools.mcp_servers;
        let never = servers.iter().find(|s| s.name == key).is_some_and(|s| {
            !s.signed_in && s.signed_in_as.is_empty() && s.sign_in.is_empty() && s.url.is_some()
        });
        if never
            && let Some((family, account)) = self.account_of(key)
            && mcp_accounts::group(servers, family).accounts.len() > 1
            && account.connections.len() == 1
        {
            self.remove_mcp_server(key, cx);
        }
    }

    /// Check every app of the account connection `name` belongs to that's on.
    pub fn check_account(&mut self, name: &str, cx: &mut Context<Self>) {
        let Some((_, account)) = self.account_of(name) else {
            return;
        };
        let on: Vec<String> = (self.settings.tools.mcp_servers.iter())
            .filter(|s| s.enabled && account.has(&s.name))
            .map(|s| s.name.clone())
            .collect();
        for name in on {
            self.check_mcp_server(&name, cx);
        }
    }

    /// Have sign-ins to `vendor` from now on be as the user's own client (`own`), or as Trek.
    /// The one that isn't picked is kept, and accounts that are here keep the sign-in they have.
    pub fn pick_oauth_client(&mut self, vendor: &str, own: bool, cx: &mut Context<Self>) {
        self.settings.tools.pick_own_client(vendor, own);
        // A new account whose sign-in failed tries again as the one picked now.
        for (key, ask) in self.mcp_asks.iter_mut().filter(|(_, a)| a.from.is_empty()) {
            let failed = matches!(self.mcp_sign_ins.get(key), Some(McpSignIn::Failed(_)));
            if failed && ask.family.setup().is_some_and(|s| s.vendor == vendor) {
                (ask.as_own, ask.went_as) = (None, Some(own));
            }
        }
        self.save_settings(cx);
    }

    /// Keep the client the user made with `vendor`: its ID in the settings, its secret in the
    /// Keychain (an empty one leaves what's there for the same ID). `then` follows once it's kept.
    pub(super) fn keep_oauth_client(
        &mut self,
        vendor: &str,
        id: &str,
        secret: &str,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
    ) {
        let (id, secret) = (id.trim().to_string(), secret.trim().to_string());
        if id.is_empty() {
            return;
        }
        let same = self.settings.tools.oauth_client(vendor) == Some(id.as_str());
        self.settings.tools.set_oauth_client(vendor, &id);
        self.save_settings(cx);
        let vendor = vendor.to_string();
        let saved = trek_core::runtime().spawn_blocking(move || match secret.is_empty() {
            true if same => {}
            true => secrets::delete_oauth_client_secret(&vendor),
            false => {
                if let Err(e) = secrets::set_oauth_client_secret(&vendor, &secret) {
                    tracing::warn!("couldn't keep the {vendor} client's secret: {e:#}");
                }
            }
        });
        let task = cx.spawn(async move |this, cx| {
            let _ = saved.await;
            let _ = this.update(cx, then);
        });
        self.keep(task);
    }

    /// Keep the user's own client with `vendor` and sign in as it from now on; then sign in to a
    /// new account of `family` for `apps`, when there are any.
    pub fn use_own_client(
        &mut self,
        family: Family,
        id: &str,
        secret: &str,
        apps: Vec<&'static Entry>,
        cx: &mut Context<Self>,
    ) {
        let Some(setup) = family.setup() else {
            return;
        };
        self.keep_oauth_client(setup.vendor, id, secret, cx, move |this, cx| {
            this.pick_oauth_client(setup.vendor, true, cx);
            if !apps.is_empty() {
                this.add_connected_account(family, &apps, cx);
            }
        });
    }

    /// Whether Trek is asking whose the sign-ins are that don't say.
    pub fn finding_accounts(&self) -> bool {
        self.mcp_naming
    }

    /// Find out whose the signed-in connections are that don't say (an earlier Trek signed each
    /// in on its own and didn't ask): Google is asked with the sign-in each already has. In the
    /// background, a few at a time; nothing is signed in again and no sign-in changes. Asked as
    /// Trek starts and whenever the connections are looked at, but not over and over: one that
    /// couldn't be asked (no network) is asked again after [`ASK_AGAIN`].
    pub fn find_out_accounts(&mut self, cx: &mut Context<Self>) {
        if self.mcp_naming || self.mcp_named_at.is_some_and(|at| at.elapsed() < ASK_AGAIN) {
            return;
        }
        let nameless = mcp_accounts::nameless(&self.settings.tools.mcp_servers);
        if nameless.is_empty() {
            return;
        }
        self.mcp_naming = true;
        self.mcp_named_at = Some(std::time::Instant::now());
        cx.notify();
        let each = (nameless.iter())
            .map(|s| {
                let app = mcp_catalog::of(s).map_or("", |e| e.id);
                (s.sign_in_key().to_string(), app)
            })
            .collect();
        let asked = trek_core::runtime().spawn(mcp_oauth::google_accounts(each));
        let task = cx.spawn(async move |this, cx| {
            let found: Vec<(McpServerConfig, String)> = (nameless.into_iter())
                .zip(asked.await.unwrap_or_default())
                .filter_map(|(s, who)| Some((s, who?)))
                .collect();
            let _ = this.update(cx, |this, cx| {
                this.mcp_naming = false;
                if mcp_accounts::name_accounts(&mut this.settings.tools.mcp_servers, &found) {
                    this.save_settings(cx);
                }
                cx.notify();
            });
        });
        self.keep(task);
    }
}

/// Delete the sign-in kept under `key`, after any renewal of it under way, so that can't write it
/// back (`mcp_oauth::in_turn`).
pub(super) fn delete_sign_in(key: String) {
    let turn = key.clone();
    trek_core::runtime().spawn(mcp_oauth::in_turn(&turn, move || {
        secrets::delete_mcp_sign_in(&key)
    }));
}

/// The client of `both` that made the first of the sign-ins kept under `keys` that says; `None`
/// when that one was replaced or forgotten since.
async fn made_with(keys: Vec<String>, both: [Option<SignInClient>; 2]) -> Option<SignInClient> {
    if keys.is_empty() {
        return None;
    }
    let made = tokio::task::spawn_blocking(move || {
        (keys.iter()).find_map(|key| Saved::parse(&secrets::mcp_sign_in(key)?))
    });
    let made = made.await.ok()??;
    (both.into_iter().flatten()).find(|c| c.id() == made.client_id)
}

/// Sign in for `ask` as `client`: the page, the wait for the browser, and what it gave kept under
/// a name of its own.
async fn sign_in(
    vendor: &'static str,
    client: SignInClient,
    ask: &AccountAsk,
    taken: &[u16],
    tell: &async_channel::Sender<Step>,
) -> Result<Step, Said> {
    let (id, secret) = match client {
        SignInClient::Trek(trek) => (trek.id.to_string(), Some(trek.secret.to_string())),
        // The user's own client keeps its secret in the Keychain.
        SignInClient::Own(id) => (
            id,
            tokio::task::spawn_blocking(move || secrets::oauth_client_secret(vendor))
                .await
                .unwrap_or_default(),
        ),
    };
    let own = mcp_oauth::OwnClient {
        id,
        secret,
        scope: Some(mcp_accounts::scope_for(&ask.asked)),
        shared: true,
        hint: (!ask.address.is_empty()).then(|| ask.address.clone()),
    };
    // Any of its servers says where the sign-in is.
    let first = (ask.asked.iter())
        .find(|e| matches!(e.access, Access::OwnClient { .. }))
        .ok_or_else(|| said!("mcp-pick-app"))?;
    let begun = mcp_oauth::begin_avoiding(first.url, None, Some(&own), taken).await?;
    let mut sign_in = match begun {
        Begun::Browser(sign_in) => sign_in,
        Begun::Open => return Err(said!("mcp-asked-no-sign-in")),
    };
    let page = SignInPage::of(&mut sign_in);
    let _ = tell.send(Step::Browser(page)).await;
    let saved = sign_in.finish().await?;
    let given: Vec<&'static Entry> = {
        let scope = saved.scope.as_deref().unwrap_or_default();
        (ask.asked.iter().copied())
            .filter(|e| mcp_accounts::gives(scope, e))
            .collect()
    };
    let name = ask.family.name();
    if given.is_empty() {
        return Err(said!("mcp-none-ticked", family = name));
    }
    let who = saved.who.clone().unwrap_or_default();
    let who = who.trim();
    // Another account than the one it was for: that one keeps the sign-in it has.
    if !ask.address.is_empty() && !who.is_empty() && !who.eq_ignore_ascii_case(&ask.address) {
        return Err(said!(
            "mcp-other-account",
            picked = who,
            account = &ask.address
        ));
    }
    let key = mcp_accounts::new_sign_in_key(ask.family);
    let (under, text) = (key.clone(), saved.text());
    tokio::task::spawn_blocking(move || secrets::set_mcp_sign_in(&under, &text))
        .await
        .map_err(|_| said!("mcp-sign-in-not-kept"))?
        .map_err(|e| said!("mcp-sign-in-not-kept-in", error = e.to_string()))?;
    // Google says who it is with the sign-in; asked again should it ever not.
    let said = match who.is_empty() {
        false => Some(who.to_string()),
        true => (mcp_oauth::google_account(&key, given[0].id).await)
            .filter(|who| !who.trim().is_empty()),
    };
    Ok(Step::Done {
        key,
        sure: said.is_some(),
        address: said.unwrap_or_else(|| ask.address.clone()),
        given,
    })
}

/// What the verify app's `connections …` verbs show (`crate::shots`).
#[cfg(feature = "shots")]
mod demo {
    use super::*;
    use crate::workspace::McpCheck;

    /// Four people's accounts, none of them anyone's.
    const WHO: [&str; 4] = [
        "sam@example.com",
        "sam.rivera@work.example.com",
        "studio@example.com",
        "sam@school.example.com",
    ];

    /// About as many tools as each app's server lists.
    fn tools(id: &str) -> usize {
        match id {
            "gmail" => 30,
            "googledrive" => 18,
            "googledocs" => 2,
            "googleslides" => 4,
            "googlesheets" | "googlecalendar" => 9,
            _ => 12,
        }
    }

    impl Workspace {
        /// - `google <n>`: Google with `n` accounts (one to four; the fourth has no Gmail), each
        ///   on one sign-in, all working. `separate`: the same four as an earlier Trek kept
        ///   them, 23 sign-ins that don't say whose they are.
        /// - `waiting`: a new Google account's page open in the browser. `refused <app>`: the
        ///   first account's sign-in came back without `app`. `declined`: a new account's sign-in
        ///   was cancelled on Google's page.
        /// - `own-client`: the user has a client of their own with Google, and picked it.
        ///   `unsigned`: another Gmail nobody has signed in to.
        /// - `others`: two Notions, and two Microsoft accounts. `clear`: no connection left.
        /// - `google-at <address>`: Google is the stand-in there
        ///   (`.agents/skills/verify-trek/scripts/google-stand-in`), so a whole sign-in can be
        ///   gone through, and the accounts above have sign-ins it knows.
        pub fn accounts_demo(&mut self, what: &str, cx: &mut Context<Self>) -> anyhow::Result<()> {
            let (verb, rest) = what.split_once(' ').unwrap_or((what, ""));
            match verb {
                "google-at" => {
                    trek_agents::stand_in::google(Some(rest.trim()));
                    self.demo_google_at = Some(rest.trim().to_string());
                }
                "google" => {
                    let n = rest.trim().parse::<usize>()?.clamp(1, WHO.len());
                    self.demo_clear(Family::Google, cx);
                    for who in &WHO[..n] {
                        self.demo_google(who, true, cx);
                    }
                }
                "separate" => {
                    self.demo_clear(Family::Google, cx);
                    for who in WHO {
                        self.demo_google(who, false, cx);
                    }
                    self.mcp_named_at = None;
                }
                "waiting" | "declined" => {
                    let key = format!("{}+{}", Family::Google.id(), next_sign_in());
                    let ask = AccountAsk {
                        family: Family::Google,
                        from: vec![],
                        address: String::new(),
                        asked: Family::Google.apps(),
                        on: vec![],
                        as_own: None,
                        went_as: Some(self.settings.tools.own_client_picked("google")),
                    };
                    let step = match verb {
                        "waiting" => McpSignIn::Waiting {
                            id: next_sign_in(),
                            url: "https://accounts.example.com/".into(),
                        },
                        _ => McpSignIn::Failed("It was declined in the browser.".into()),
                    };
                    self.mcp_asks.insert(key.clone(), ask);
                    self.mcp_sign_ins.insert(key, step);
                }
                "own-client" => {
                    let id = "123-mine.apps.example.com";
                    self.settings.tools.set_oauth_client("google", id);
                    self.settings.tools.pick_own_client("google", true);
                }
                "unsigned" => {
                    let gmail = Family::Google.apps()[0];
                    let server = gmail.another_account(&self.settings.tools.mcp_servers);
                    let name = server.name.clone();
                    self.settings.tools.mcp_servers.push(server);
                    self.check_mcp_server(&name, cx);
                }
                "refused" => {
                    let entry = mcp_catalog::by_id(rest.trim())
                        .ok_or_else(|| anyhow::anyhow!("connections refused <app's id>"))?;
                    let group =
                        mcp_accounts::group(&self.settings.tools.mcp_servers, Family::Google);
                    let account = (group.accounts.first())
                        .ok_or_else(|| anyhow::anyhow!("run `connections google 4` first"))?;
                    for s in &mut self.settings.tools.mcp_servers {
                        if account.has(&s.name) && entry.is(s) {
                            (s.enabled, s.refused) = (false, true);
                        }
                    }
                }
                "others" => {
                    for (id, who) in [
                        ("notion", WHO[0]),
                        ("notion", WHO[2]),
                        ("outlook", "s.rivera@work.example.com"),
                        ("outlook", WHO[0]),
                    ] {
                        let entry = mcp_catalog::by_id(id)
                            .ok_or_else(|| anyhow::anyhow!("no {id} in the catalogue"))?;
                        let mut server = entry.another_account(&self.settings.tools.mcp_servers);
                        (server.signed_in, server.signed_in_as) = (true, who.into());
                        self.demo_works(&server.name, id);
                        self.settings.tools.mcp_servers.push(server);
                    }
                }
                "clear" => {
                    self.settings.tools.mcp_servers.clear();
                    self.mcp_checks.clear();
                    self.mcp_sign_ins.clear();
                    self.mcp_asks.clear();
                }
                _ => anyhow::bail!("connections: no {what}"),
            }
            self.save_settings(cx);
            cx.notify();
            Ok(())
        }

        fn demo_clear(&mut self, family: Family, cx: &mut Context<Self>) {
            let servers = &mut self.settings.tools.mcp_servers;
            servers.retain(|s| Family::of(s) != Some(family));
            self.mcp_sign_ins.clear();
            self.mcp_asks.clear();
            cx.notify();
        }

        fn demo_works(&mut self, name: &str, id: &str) {
            let tools = (1..=tools(id)).map(|n| format!("{id}_{n}")).collect();
            self.mcp_checks
                .insert(name.to_string(), McpCheck::Works(tools));
        }

        /// `who`'s six apps (the school's five): on one sign-in (`together`), or each on one of
        /// its own that doesn't say whose it is.
        fn demo_google(&mut self, who: &str, together: bool, cx: &mut Context<Self>) {
            let key = mcp_accounts::new_sign_in_key(Family::Google);
            let apps: Vec<&'static Entry> = (Family::Google.apps().into_iter())
                .filter(|e| who != WHO[3] || e.id != "gmail")
                .collect();
            if together {
                self.demo_sign_in(&key, who, &apps, mcp_accounts::scope_for(&apps));
            }
            for entry in apps {
                let mut server = entry.another_account(&self.settings.tools.mcp_servers);
                server.signed_in = true;
                match together {
                    true => {
                        server.sign_in = key.clone();
                        server.signed_in_as = who.into();
                    }
                    false => {
                        let scope = trek_agents::stand_in::scope_before(entry.id);
                        self.demo_sign_in(&server.name, who, &[entry], scope)
                    }
                }
                self.demo_works(&server.name, entry.id);
                self.settings.tools.mcp_servers.push(server);
            }
            cx.notify();
        }

        /// A sign-in the stand-in knows, kept as `key` (in this process's memory): its tokens say
        /// themselves whose they are and what for.
        fn demo_sign_in(&self, key: &str, who: &str, apps: &[&'static Entry], scope: String) {
            use base64::Engine as _;
            let Some(base) = &self.demo_google_at else {
                return;
            };
            let token = base64::engine::general_purpose::URL_SAFE_NO_PAD
                .encode(serde_json::json!({ "email": who, "scope": scope }).to_string());
            let saved = Saved {
                issuer: format!("{base}/accounts.google.com"),
                token_endpoint: format!("{base}/oauth2.googleapis.com/token"),
                client_id: "stand-in".into(),
                client_secret: None,
                auth_method: "none".into(),
                port: 1,
                resource: apps.first().map(|e| e.url.to_string()).unwrap_or_default(),
                access: token.clone(),
                refresh: Some(token),
                expires_at: None,
                scope: Some(scope),
                who: None,
            };
            // In the isolated app's memory, at once: the check that asked for it goes on from here.
            use trek_core::keychain::{Stays, stays};
            let kept = stays(Stays::Driver, || {
                secrets::set_mcp_sign_in(key, &saved.text())
            });
            if let Err(e) = kept {
                tracing::warn!("the stand-in's sign-in wasn't kept: {e:#}");
            }
        }
    }
}
