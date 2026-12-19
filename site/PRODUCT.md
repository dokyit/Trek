# Product

<!-- impeccable:product-schema 1 -->

Written 2026-11-11 from the README, the app and what the owner has said about the site. Lines marked
(inferred) have not been confirmed by the owner in so many words.

## Platform

web

## Stack

Static HTML and CSS with a little plain JavaScript. No framework and no build step. Hosted on
Cloudflare Pages at trekdesktop.com.

## Users

Developers who already use coding agents (Claude Code, Codex, OpenCode, Cursor, Copilot, API and
local models) and have more than one piece of work going at a time. They arrive from GitHub, a post
or a search, at a desk, on a Mac or a Windows PC, and decide within a minute whether to download.
(inferred)

The first people the launch speaks to are iOS developers, because Trek can run the iOS Simulator and
a real iPhone for the agent. (inferred for the site; it is the owner's launch decision)

## Product Purpose

Trek is a free, open-source, native desktop app that runs coding agents side by side and puts
whatever needs the person first. The site succeeds when a first-time visitor understands that from
one screen and downloads the app.

## Positioning

- **One inbox.** Every thread from every agent sits in one sidebar. A thread that waits on an
  approval, a question or a plan goes to the top, with the reason in words. Finished work sits under
  it, unread until opened.
- **The agents you already use, side by side.** Trek is the place they run, not another agent.
- **Native.** A real Mac and Windows app, not a web page in a wrapper.
- **The iOS loop in one app.** The agent can build an app, run it in the Simulator or on a real
  iPhone, see the screen and tap through it.
- **The phone is the inbox and the remote.** The agents keep running on the computer.

## Operating Context

A developer starts several threads across projects, leaves them, and comes back when one needs an
answer. Trek shows that with a menu bar or tray icon, a Dock or taskbar badge, notifications, and on
the iPhone app.

## Capabilities and Constraints

- macOS 13 or later (Apple silicon and Intel), Windows 11 (x64), and Linux as a preview (Ubuntu
  22.04, Debian 12, Fedora 36 or later; x86_64 and Arm). The iPhone app needs iOS 26.
- The iPhone and iPad app is in the App Store as "Trek: Coding Agent Inbox", a free download that isn't
  offered in every country, so the site doesn't say it is available everywhere. Trek Plus is an optional
  purchase in it ($4.99 a month or $29.99 a year, each with a 1-week free trial, or $79.99 once, in the
  US). The site says what is free and what needs Plus as the version live in the App Store has it.
- The Mac build is signed with a Developer ID and notarized by Apple: it opens the first time with
  no extra step. The Windows build is unsigned, so SmartScreen asks once.
- The desktop app is free, with no paid plan. Apache-2.0. Source at github.com/dokyit/Trek.
- Words the product uses: Inbox, thread, project, approval, question, plan, Paper, Night, Basecamp,
  Notes.

## Brand Commitments

- The name Trek, in full Trek ADE (agentic development environment: two words, ADE in capitals), and the line "Every agent. One trail." It closes the home page.
- The home page is "Ask": the page is a Trek thread. The visitor's question is the prompt, the
  headline is the answer, and the download card is the one Inbox item waiting on the visitor. The
  sidebar lists the questions the page answers, each answered with a real capture. Ember marks only
  that waiting card and its button. The mark (the shipping one, in the sidebar and footer only) is
  never scenery, and nothing outdoors appears on the page. The lowercase "trek" wordmark in Bricolage Grotesque; headlines in Spectral, the app's own reading serif, and text in the system's face (December 2026, the owner's call to confirm).
- Desktop leads. The iPhone app is a companion to it, so the phone is not the pitch.
- The owner's standing requirements for the site: it should look official and professional; clean,
  modern and a little minimal; nothing that reads as AI-made (default typefaces, italic or bold
  lead-ins); nobody should be able to say it copies a competitor's site; few product pictures, each a
  real capture of the app shown large and sharp; real animation or none.
- Few words, in short plain sentences, claiming only what the README says. Decorative art is
  drawn with craft in the page's own ink hand, or left out. No letter marks, and any mark is checked against
  competitors' and popular app icons before it is shown.
- Public contact: support@trekdesktop.com.
- No trackers and no analytics.

## Evidence on Hand

- Real captures of the app, taken from the isolated test app in its demo dress (believable names,
  staged work). Staged content is said to be staged.
- The mark: `site/assets/img/mark.svg`, the only copy of its shape on the site; the icons and
  the share picture are drawn from it by `script/site/make_icons.py`.
- There are no testimonials, customer logos, usage numbers or press. None may be invented, and
  the site should not be built to need them.
- Measurements: Trek's own (docs/PERFORMANCE.md, pull request 109) and the December 2026 benchmark
  of Trek beside other apps (branch bench/competitors-2026-11). The compare pages chart them, each
  with its source and date. Keep that branch; the charts link to it.

## Product Principles

1. What needs you comes first.
2. Trek is the place, the agents are the workers; it favours none of them.
3. The work stays on your computer; the phone is a remote.
4. Say what is so: what is staged, what is not ready, what the first launch asks of you.

## Accessibility & Inclusion

The page reads the same without JavaScript and with Reduce Motion on. Text meets 4.5:1.
