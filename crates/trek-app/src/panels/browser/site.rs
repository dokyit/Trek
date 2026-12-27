//! One site's own page, rather than a browser: what a bot that lives on a web page (Muse) shows
//! in Bots. It's the Browser's machinery (popups as sheets, downloads, what pages ask, failed
//! loads, light and dark) with one page in front and none of the Browser's head.
//!
//! It's the person's alone:
//!
//! - It's held by the page that shows it and never by the tool panel, where the agents' browser
//!   tools look (`RightPanel::browser_call`), and a call that reached it anyway is refused
//!   (`agent_call`). Its profile opens nowhere else (`BrowserPanel::open_tab`).
//! - Its views have no developer tools to attach to, no extension in them, no ad blocker, and
//!   none of the scripts Trek gives a Browser page to read it by (`INIT_JS`).
//!
//! A link out of the site opens in the person's own browser (`leaves`, asked by each backend's
//! navigation policy). Anything else it goes to, a sign-in most of all, stays, under a bar that
//! says where it is and goes back.

use super::asks::Above;
use super::{BrowserPanel, START_URL, Tab, for_log, host_of, tool_button};
use crate::assets::Lucide;
use crate::scale::{text, to_rems};
use crate::workspace::Workspace;
use gpui_kit::component::button::Button;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use trek_core::bots::muse;
use trek_i18n::t;

/// The site a panel is, and the profile its pages keep their sign-in in.
#[derive(Clone)]
pub struct Site {
    /// Its name, as the way back to it says.
    pub name: &'static str,
    pub home: String,
    /// The bot it belongs to (`trek_core::bots::browser_profile`).
    pub profile: String,
}

/// The tabs that are a site's, and its address: what each view's navigation policy goes by (on
/// the web view's own callbacks, which have no panel to ask).
static TABS: LazyLock<Mutex<HashMap<u64, String>>> = LazyLock::new(Default::default);

fn tabs() -> std::sync::MutexGuard<'static, HashMap<u64, String>> {
    TABS.lock().unwrap_or_else(|e| e.into_inner())
}

/// Tab `tab` is a page of the site at `home`.
pub fn keep(tab: u64, home: &str) {
    tabs().insert(tab, home.to_string());
}

/// Tab `tab` opened tab `popup`: a site's popups are the site's.
pub fn inherit(tab: u64, popup: u64) {
    let mut tabs = tabs();
    if let Some(home) = tabs.get(&tab).cloned() {
        tabs.insert(popup, home);
    }
}

pub fn forget(tab: u64) {
    tabs().remove(&tab);
}

/// Whether tab `tab` is a site's page.
pub fn is(tab: u64) -> bool {
    tabs().contains_key(&tab)
}

/// Whether a link to `url`, followed on page `page` in tab `tab`, leaves for the person's own
/// browser. Only from the site's own pages: a sign-in page's links are steps of signing in.
pub fn leaves(tab: u64, page: &str, url: &str) -> bool {
    tabs()
        .get(&tab)
        .is_some_and(|home| muse::is_muse(page, home) && muse::leaves(url, home))
}

impl BrowserPanel {
    /// `site`'s page, hidden until `set_visible`.
    pub fn for_site(
        site: Site,
        workspace: Entity<Workspace>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::make(Some(site), workspace, window, cx)
    }

    /// Where a new tab opens `url`, and in which profile: a site's panel has no start page, and
    /// every page of it is in its one profile.
    pub(super) fn site_tab(&self, url: &str) -> Option<(String, String)> {
        let site = self.site.as_ref()?;
        let url = if url == START_URL { &site.home } else { url };
        Some((url.to_string(), site.profile.clone()))
    }

    /// Whether a link to `url`, in tab `tab`, leaves the site (`leaves`).
    pub(super) fn site_leaves(&self, tab: u64, url: &str) -> bool {
        self.tabs
            .iter()
            .find(|t| t.id == tab)
            .is_some_and(|t| leaves(tab, &t.page.url, url))
    }

    /// A link out of the site: the person's own browser has it. The capture build only says so
    /// in its log (a check doesn't open pages in the browser of whoever runs it).
    pub(super) fn open_outside(&self, url: &str, cx: &mut Context<Self>) {
        tracing::info!("browser: {} opens in the default browser", for_log(url));
        if !cfg!(feature = "shots") {
            cx.open_url(url);
        }
    }

    /// Whether the site's panel is on screen.
    pub fn site_up(&self) -> bool {
        self.visible
    }

    /// Load the site again: its page when that's what's in front, else from its first.
    pub fn site_reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.tabs.is_empty() {
            self.unavailable = false;
            self.new_tab(START_URL, window, cx);
        } else {
            self.reload_or_stop(cx);
        }
    }

    /// From wherever the site's panel went (a sign-in page, a page it opened) back to its own.
    fn site_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(home) = self.site.as_ref().map(|s| s.home.clone()) else {
            return;
        };
        let front = self.active;
        match self
            .tabs
            .iter()
            .find(|t| t.id != front && t.opener.is_none())
        {
            Some(_) => self.close_tab(front, window, cx),
            None => self.navigate(home, cx),
        }
    }

    /// Whether the page in front is the site's own, with nothing else open over it.
    fn site_in_place(&self, tab: &Tab) -> bool {
        let Some(site) = &self.site else { return true };
        tab.page.url.starts_with("trek://")
            || (tab.opener.is_none() && muse::is_muse(&tab.page.url, &site.home))
    }

    /// Where the page in front is while it's anywhere but the site's own, and the way back.
    fn site_bar(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let site = self.site.clone()?;
        let tab = self.active_tab()?;
        // A sheet names its site itself.
        if tab.sheet.is_some() || self.site_in_place(tab) {
            return None;
        }
        let theme = cx.theme().clone();
        let url = tab.page.url.clone();
        let secure = url.starts_with("https://");
        let host = host_of(&url).unwrap_or_default();
        let web = url.starts_with("http");
        #[cfg(target_os = "macos")]
        let keys = [self.passkey_offer_button(cx), self.password_offer_key(cx)];
        #[cfg(not(target_os = "macos"))]
        let keys: [Option<AnyElement>; 0] = [];
        Some(
            h_flex()
                .id("site-bar")
                .test_support()
                .flex_none()
                .h(px(36.))
                .pl(px(12.))
                .pr(px(12.))
                .gap(px(8.))
                .text_size(to_rems(text::META))
                .border_b_1()
                .border_color(theme.foreground.opacity(0.06))
                .child(
                    Icon::new(if secure { Lucide::Lock } else { Lucide::Globe })
                        .xsmall()
                        .text_color(theme.muted_foreground),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        // The end of a host says whose site it is.
                        .text_ellipsis_start()
                        .child(host),
                )
                .children(keys.into_iter().flatten())
                .when(web, |el| {
                    el.child(
                        tool_button(
                            "site-open-outside",
                            Lucide::SquareArrowOutUpRight,
                            t!("browser-site-outside"),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| this.open_outside(&url, cx))),
                    )
                })
                .child(
                    Button::new("site-back")
                        .small()
                        .outline()
                        .label(t!("browser-site-back", site = site.name))
                        .on_click(cx.listener(|this, _, window, cx| this.site_back(window, cx))),
                )
                .into_any_element(),
        )
    }

    /// The site's panel: its page, and above it only what's asked or where it has gone.
    pub(super) fn render_site(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let bar = self.site_bar(cx);
        let strips = bar.iter().map(|_| Above::Strip("site")).collect();
        self.questions_drawn(strips, cx);
        let ask_bar = self.ask_bar(window, cx);
        #[cfg(target_os = "macos")]
        let key_bar = self.passkey_bar(cx).or_else(|| self.password_bar(cx));
        #[cfg(not(target_os = "macos"))]
        let key_bar: Option<AnyElement> = None;
        let tab = self.active_tab();
        let blank = tab.is_none_or(|t| !t.page.ready);
        let page = tab.map(|t| match t.sheet {
            Some(size)
                if t.opener
                    .is_some_and(|o| self.tabs.iter().any(|t| t.id == o)) =>
            {
                self.sheet_view(t, size, cx)
            }
            _ => Self::page_view(t, cx),
        });
        let area = self.area.clone();
        v_flex()
            .id("site-page")
            .test_support()
            .size_full()
            .children(bar)
            .children(ask_bar)
            .children(key_bar)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .bg(theme.background)
                    .child(
                        canvas(move |bounds, _, _| area.set(bounds), |_, _, _, _| {})
                            .absolute()
                            .size_full(),
                    )
                    .when(blank, |el| {
                        el.child(
                            h_flex()
                                .absolute()
                                .size_full()
                                .justify_center()
                                .child(Spinner::new().small()),
                        )
                    })
                    .children(page),
            )
            .into_any_element()
    }

    /// Whether profile `profile` is one only its own panel opens (a site's bot's).
    pub fn kept_to_its_page(&self, profile: &str, cx: &App) -> bool {
        self.site.is_none()
            && self
                .workspace
                .read(cx)
                .muse_bot()
                .is_some_and(|b| b.id == profile)
    }
}

#[cfg(test)]
mod tests {
    use super::{forget, inherit, is, keep, leaves, muse};

    #[test]
    fn a_sites_links_out_leave_only_from_its_own_pages() {
        // Ids no view has: the map is the process's.
        let (page, popup, other) = (u64::MAX, u64::MAX - 1, u64::MAX - 2);
        keep(page, muse::HOME);
        inherit(page, popup);
        inherit(other, u64::MAX - 3);
        assert!(is(page) && is(popup));
        assert!(!is(other) && !is(u64::MAX - 3));
        let out = "https://example.com/";
        assert!(leaves(page, "https://muse.ai/chat", out));
        assert!(leaves(popup, "https://muse.ai/share/1", out));
        // A sign-in page's links are part of signing in.
        assert!(!leaves(page, "https://www.facebook.com/login", out));
        // The Browser's own tabs are no site's.
        assert!(!leaves(other, "https://muse.ai/chat", out));
        forget(page);
        forget(popup);
        assert!(!is(page) && !leaves(page, "https://muse.ai/chat", out));
    }
}
