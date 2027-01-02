//! Custom OpenAI-compatible endpoints in the app (`trek_core::custom_endpoint`): adding, changing
//! and removing them, asking each what models it has, and what it says about itself in Settings ›
//! Models. An endpoint is a provider like any other once it's in `Settings::custom_endpoints`
//! (`custom_endpoint::sync` puts it where `catalog::direct_provider` finds it); its key is in the
//! platform's secret store under its id and the place it answers (`DirectProvider::key_account`), so
//! an address changed in the settings file finds no key and is sent none.

use super::{Workspace, WorkspaceEvent};
use gpui_kit::{AppContext as _, Context, Task};
use trek_agents::CustomCheck;
use trek_core::AgentId;
use trek_core::catalog::ModelInfo;
use trek_core::custom_endpoint as ce;
use trek_core::settings::{CustomEndpoint, secrets};
use trek_i18n::{Said, said, t};

/// What the last look at an endpoint's models found.
#[derive(Debug, Clone, PartialEq)]
pub enum EndpointStatus {
    Checking,
    /// It lists this many models.
    Works(usize),
    /// It answers but lists none: the ids are typed.
    NoList,
    /// It can't be used as it is, and why.
    Failed(Said),
}

impl EndpointStatus {
    /// In a few words for beside its name, and whether it is bad news.
    pub fn words(&self) -> (String, bool) {
        match self {
            EndpointStatus::Checking => (t!("connections-checking"), false),
            EndpointStatus::Works(n) => (t!("endpoint-works", count = *n), false),
            EndpointStatus::NoList => (t!("endpoint-no-list"), false),
            EndpointStatus::Failed(why) => (why.shown().into_owned(), true),
        }
    }
}

/// Whether Trek may ask `provider` anything in this process: always outside an isolated one, and
/// in one only an endpoint on this computer (a stand-in server in a test), never a real address.
pub fn reachable(provider: &str) -> bool {
    trek_core::paths::real_agents()
        || ce::provider(provider).is_some_and(|p| ce::is_loopback(p.base_url))
}

impl Workspace {
    /// The endpoints the user added, in the order they were added.
    pub fn custom_endpoints(&self) -> &[CustomEndpoint] {
        &self.settings.custom_endpoints
    }

    /// The model ids typed by hand for provider `id`, when it's a custom endpoint.
    pub fn typed_models(&self, id: &str) -> &[String] {
        self.settings
            .custom_endpoints
            .iter()
            .find(|e| e.id == id)
            .map_or(&[], |e| &e.models)
    }

    /// `models`, then the ones typed for endpoint `id` that its list doesn't have.
    pub(super) fn with_typed_models(&self, id: &str, mut models: Vec<ModelInfo>) -> Vec<ModelInfo> {
        for typed in self.typed_models(id) {
            if !models.iter().any(|m| m.id == *typed) {
                models.push(ModelInfo {
                    id: typed.clone(),
                    name: typed.clone(),
                    efforts: vec![],
                    tier: models.len().min(255) as u8,
                    fast: None,
                    context: None,
                    caps: None,
                    about: None,
                    older: false,
                });
            }
        }
        models
    }

    /// Add an endpoint: `name` (the address's host when empty), `address` as typed, a `key` when
    /// it wants one, and `models` typed for a server with no list. Its models are asked for at
    /// once. The error is a sentence for whoever typed the address.
    pub fn add_custom_endpoint(
        &mut self,
        name: &str,
        address: &str,
        key: &str,
        models: &str,
        cx: &mut Context<Self>,
    ) -> Result<String, Said> {
        let base_url = ce::normalize(address)?;
        let name = match ce::clean_name(name) {
            n if n.is_empty() => ce::default_name(&base_url),
            n => n,
        };
        let id = ce::new_id();
        self.settings.custom_endpoints.push(CustomEndpoint {
            id: id.clone(),
            name,
            base_url,
            models: ce::parse_models(models),
        });
        self.endpoints_changed(cx);
        let key = key.trim().to_string();
        if key.is_empty() {
            self.check_custom_endpoint(&id, None, cx);
        } else {
            self.save_custom_key(&id, &key, cx);
        }
        Ok(id)
    }

    /// Change endpoint `id`'s name and typed models. Its address stays: a key saved for one
    /// address is never sent to another, so a new address is a new endpoint.
    pub fn edit_custom_endpoint(
        &mut self,
        id: &str,
        name: &str,
        models: &str,
        cx: &mut Context<Self>,
    ) {
        let Some(e) = self
            .settings
            .custom_endpoints
            .iter_mut()
            .find(|e| e.id == id)
        else {
            return;
        };
        e.name = match ce::clean_name(name) {
            n if n.is_empty() => ce::default_name(&e.base_url),
            n => n,
        };
        e.models = ce::parse_models(models);
        self.endpoints_changed(cx);
    }

    /// Save `key` for endpoint `id`, off the main thread (the store can take its time), then ask
    /// the endpoint for its models with it.
    pub fn save_custom_key(&mut self, id: &str, key: &str, cx: &mut Context<Self>) {
        let Some(account) = ce::provider(id).map(|p| p.key_account()) else {
            return;
        };
        let (id, key) = (id.to_string(), key.to_string());
        let write = cx.background_spawn({
            let (account, key) = (account.clone(), key.clone());
            async move { secrets::set_api_key(&account, &key) }
        });
        let task = cx.spawn(async move |this, cx| {
            let saved = write.await;
            if saved.is_ok() && ce::provider(&id).is_none() {
                // The endpoint was removed while the key was being written: take it out again.
                let _ = cx
                    .background_executor()
                    .spawn(async move { secrets::delete_api_key(&account) })
                    .await;
                return;
            }
            let _ = this.update(cx, |this, cx| match saved {
                Ok(()) => {
                    this.key_changed(&id);
                    this.check_custom_endpoint(&id, Some(key), cx)
                }
                Err(e) => {
                    this.custom_status.insert(
                        id,
                        EndpointStatus::Failed(said!(
                            "settings-keys-not-saved",
                            error = e.to_string()
                        )),
                    );
                    cx.notify();
                }
            });
        });
        self.keep(task);
    }

    /// Remove endpoint `id`'s saved key, off the main thread, and say whether it's gone. Threads
    /// running on the endpoint end: a running one holds a copy of the key.
    pub fn remove_custom_key(&mut self, id: &str, cx: &mut Context<Self>) -> Task<()> {
        let Some(account) = ce::provider(id).map(|p| p.key_account()) else {
            return Task::ready(());
        };
        self.end_sessions_of(&AgentId::Direct(id.to_string()).key(), cx);
        let id = id.to_string();
        let delete = cx.background_spawn({
            let id = id.clone();
            async move { delete_and_look(&id, Some(&account)) }
        });
        cx.spawn(async move |this, cx| {
            let left = delete.await;
            let _ = this.update(cx, |this, cx| {
                // One started by typing while the key was still there.
                this.key_changed(&id);
                cx.emit(WorkspaceEvent::Toast {
                    message: match &left {
                        Ok(()) => t!("endpoint-key-removed"),
                        Err(e) => t!("settings-keys-not-removed", error = e.shown()),
                    },
                    undo: None,
                });
                this.check_custom_endpoint(&id, None, cx);
            });
        })
    }

    /// Take endpoint `id` away, with its key and its list of models. A thread that was on it says
    /// so at its next message, and its running session ends.
    pub fn remove_custom_endpoint(&mut self, id: &str, cx: &mut Context<Self>) -> Task<()> {
        let account = ce::provider(id).map(|p| p.key_account());
        let key = AgentId::Direct(id.to_string()).key();
        self.end_sessions_of(&key, cx);
        // First what Trek knows, then the key: a key write still on its way finds the endpoint
        // gone when it lands (`save_custom_key`) and takes the key out again.
        self.settings.custom_endpoints.retain(|e| e.id != id);
        self.settings.disabled_agents.retain(|d| *d != key);
        let prefix = format!("{key}/");
        self.settings
            .general
            .favorite_models
            .retain(|f| !f.starts_with(&prefix));
        if self.settings.general.default_agent == key {
            let fresh = trek_core::settings::General::default();
            self.settings.general.default_agent = fresh.default_agent;
            self.settings.general.default_model = None;
        }
        if self.draft_prefs.agent.key() == key {
            self.draft_prefs.agent = AgentId::from_key(&self.settings.general.default_agent);
            self.draft_prefs.model = self.settings.general.default_model.clone();
        }
        self.direct_models.remove(id);
        self.custom_status.remove(id);
        self.custom_checks.remove(id);
        trek_agents::forget_direct_models(id);
        self.endpoints_changed(cx);
        let swept = id.to_string();
        let delete =
            cx.background_spawn(async move { delete_and_look(&swept, account.as_deref()) });
        cx.spawn(async move |this, cx| {
            let left = delete.await;
            let _ = this.update(cx, |_, cx| {
                cx.emit(WorkspaceEvent::Toast {
                    message: match &left {
                        Ok(()) => t!("endpoint-removed"),
                        Err(e) => t!("endpoint-removed-key-left", error = e.shown()),
                    },
                    undo: None,
                });
            });
        })
    }

    /// End the sessions of the threads on `agent` (a running turn ends as the user's stop), and
    /// the one a draft has warmed up: each holds the address and key it began with.
    fn end_sessions_of(&mut self, agent: &str, cx: &mut Context<Self>) {
        let ids: Vec<String> = self
            .threads
            .iter()
            .filter(|t| t.agent.key() == agent)
            .map(|t| t.id.clone())
            .collect();
        for id in ids {
            self.stop_session(&id, cx);
        }
        if self
            .warm
            .as_ref()
            .is_some_and(|(key, _, _)| key.0.key() == agent)
        {
            self.warm = None;
            if let (Some(key), Some(ipc)) = (self.warm_ipc.take(), &self.ipc) {
                ipc.close_session(&key);
            }
        }
    }

    /// The list changed: where `direct_provider` finds it, the file, and what's offered.
    fn endpoints_changed(&mut self, cx: &mut Context<Self>) {
        ce::sync(&self.settings.custom_endpoints);
        self.detect_again |= self.detecting;
        self.save_settings(cx);
        cx.notify();
    }

    /// Ask endpoint `id` for its models, with `key` or else the saved one, and say what it found
    /// (`custom_status`). Its list is kept for the model menu.
    pub fn check_custom_endpoint(&mut self, id: &str, key: Option<String>, cx: &mut Context<Self>) {
        let Some(provider) = ce::provider(id) else {
            return;
        };
        if !reachable(id) {
            return;
        }
        self.custom_status
            .insert(id.to_string(), EndpointStatus::Checking);
        let turn = self.custom_checks.get(id).copied().unwrap_or(0) + 1;
        self.custom_checks.insert(id.to_string(), turn);
        let (id, base, account) = (id.to_string(), provider.base_url, provider.key_account());
        let (tx, rx) = async_channel::bounded(1);
        let asked = id.clone();
        trek_core::runtime().spawn(async move {
            // Read here, not on the main thread: the store can take its time.
            let key = match key {
                Some(k) => Some(k),
                None => match secrets::api_key_lookup(&account) {
                    trek_core::keychain::Lookup::Found(k) => Some(k),
                    trek_core::keychain::Lookup::Locked => {
                        let why = said!("endpoint-key-locked");
                        let _ = tx.send((asked, CustomCheck::Failed(why))).await;
                        return;
                    }
                    _ => None,
                },
            };
            let found = trek_agents::check_custom_endpoint(base, key.as_deref()).await;
            let _ = tx.send((asked, found)).await;
        });
        let task = cx.spawn(async move |this, cx| {
            let Ok((id, found)) = rx.recv().await else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                // Removed while it was asked.
                if ce::provider(&id).is_none() {
                    return;
                }
                // An older answer, when a newer check has begun since.
                if this.custom_checks.get(&id) != Some(&turn) {
                    return;
                }
                let status = match found {
                    CustomCheck::Works(models) => {
                        let n = models.len();
                        trek_agents::cache_direct_models(&id, &models);
                        this.direct_models.insert(id.clone(), models);
                        EndpointStatus::Works(n)
                    }
                    CustomCheck::NoList => {
                        this.direct_models.remove(&id);
                        trek_agents::forget_direct_models(&id);
                        EndpointStatus::NoList
                    }
                    CustomCheck::Failed(why) => EndpointStatus::Failed(why),
                };
                this.custom_status.insert(id, status);
                cx.notify();
            });
        });
        self.keep(task);
    }

    /// Ask every endpoint for its models: when agents are looked for at launch.
    pub(super) fn check_custom_endpoints(&mut self, cx: &mut Context<Self>) {
        let ids: Vec<String> = self
            .settings
            .custom_endpoints
            .iter()
            .map(|e| e.id.clone())
            .collect();
        for id in ids {
            self.check_custom_endpoint(&id, None, cx);
        }
    }
}

/// Delete endpoint `id`'s key saved under `account`, then look again: the store can say it
/// deleted what is still there. What it can't remove is the error. Where the store lists its
/// accounts, every other key of the endpoint goes too (under an address it had before, or the
/// bare id an earlier build used): nothing under its id is left behind.
fn delete_and_look(id: &str, account: Option<&str>) -> Result<(), Said> {
    let mut result = Ok(());
    if let Some(account) = account {
        let deleted = secrets::delete_api_key(account);
        result = match (deleted, secrets::stored_api_key_lookup(account)) {
            (_, trek_core::keychain::Lookup::Missing) => Ok(()),
            (Err(e), _) => Err(e.to_string().into()),
            (Ok(()), _) => Err(said!("endpoint-key-still-there")),
        };
    }
    if let Some(all) = trek_core::keychain::accounts() {
        let prefix = format!("{id}@");
        for other in all
            .into_iter()
            .filter(|a| a.starts_with(&prefix) || a == id)
            .filter(|a| Some(a.as_str()) != account)
        {
            if let Err(e) = secrets::delete_api_key(&other) {
                tracing::warn!("remove a key of {id}: {e}");
                result = result.and(Err(e.to_string().into()));
            }
        }
    }
    result
}
