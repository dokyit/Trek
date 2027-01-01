//! The PR/release card's command tracking and row ids (`src/pr_card.rs`), and the card an
//! agent's command call puts in the live transcript.

mod common;

use common::{open, run};
use trek_agents::AgentEvent;
use trek_app::pr_card::{self, Call, Card, Kind, Phase};
use trek_core::store::Item;

#[test]
fn only_a_command_in_command_position_makes_a_card() {
    // Reading, grepping or syntax-checking the release script isn't a release (these made
    // "Release v80,135p" and "Published v" cards in a real thread).
    for d in [
        "sed -n 80,135p script/release.sh",
        "grep -n \"git tag\" script/release.sh | head -30",
        "zsh -n script/release.sh && echo syntax-ok",
        "cat script/release.sh",
        "echo gh pr merge 128",
        "grep -rn 'gh run watch' crates",
        "echo git push",
    ] {
        assert_eq!(pr_card::call("Run command", d), None, "{d}");
    }
    // The real thing still is, past assignments and wrappers, or through a shell.
    assert_eq!(
        pr_card::call(
            "Run command",
            "TREK_RELEASE_BUILD=1 zsh script/release.sh v0.4.12"
        ),
        Some(Call::Release {
            version: "0.4.12".into(),
            channel: "stable".into()
        })
    );
    assert_eq!(
        pr_card::call(
            "Run command",
            "cd repo && env GH_PAGER= gh pr merge 128 --squash"
        ),
        Some(Call::PrMerge(Some("128".into())))
    );
    assert!(matches!(
        pr_card::call("Run command", "git -C repo push origin main"),
        Some(Call::Git(_))
    ));
}

#[test]
fn finds_the_calls_it_cards() {
    let d = "gh pr create --title \"Add the thing\" --base main --head feat/x";
    assert_eq!(
        pr_card::call("Run command", d),
        Some(Call::PrCreate {
            title: Some("Add the thing".into()),
            base: Some("main".into()),
            head: Some("feat/x".into()),
        })
    );
    assert_eq!(
        pr_card::call("Run command", "gh pr merge 128 --merge --delete-branch"),
        Some(Call::PrMerge(Some("128".into())))
    );
    assert_eq!(
        pr_card::call(
            "Run command",
            "gh pr merge https://github.com/o/r/pull/9 --squash"
        ),
        Some(Call::PrMerge(Some("https://github.com/o/r/pull/9".into())))
    );
    assert_eq!(
        pr_card::call("Run command", "gh run watch"),
        Some(Call::RunWatch(None))
    );
    // As Devin ran it over ACP: the id, flags, and a pipe after `2>&1`.
    assert_eq!(
        pr_card::call(
            "Run command",
            "gh run watch 39779843418 --interval 5 2>&1 | tail -5"
        ),
        Some(Call::RunWatch(Some("39779843418".into())))
    );
    assert_eq!(
        pr_card::call(
            "Run command",
            "gh run watch --exit-status 39779843418 >/dev/null 2>&1; echo rc=$?"
        ),
        Some(Call::RunWatch(Some("39779843418".into())))
    );
    // A watcher script that ends at the first failed job: the run it names.
    assert_eq!(
        pr_card::call("Run command", "~/.claude/bin/watch-run.sh 40196082703 70"),
        Some(Call::RunWatch(Some("40196082703".into())))
    );
    assert_eq!(
        pr_card::call("Run command", "watch-run 40196082703"),
        Some(Call::RunWatch(Some("40196082703".into())))
    );
    // An id the shell fills in: known only from what `gh` prints.
    assert_eq!(
        pr_card::call(
            "Run command",
            "id=$(gh run list --limit 1 --json databaseId -q '.[0].databaseId'); gh run watch \"$id\""
        ),
        Some(Call::RunWatch(None))
    );
    assert_eq!(
        pr_card::call("Run command", "gh pr checks --watch"),
        Some(Call::PrChecks(None))
    );
    assert_eq!(
        pr_card::call("Run command", "gh pr checks 128 --watch"),
        Some(Call::PrChecks(Some("128".into())))
    );
    // Listing runs names none; looking at one is about that run.
    assert_eq!(pr_card::call("Run command", "gh run list --limit 3"), None);
    assert_eq!(
        pr_card::call("Run command", "gh run view 39779843418 --json jobs"),
        Some(Call::RunView("39779843418".into()))
    );
    assert_eq!(pr_card::call("Run command", "gh pr list"), None);
    assert_eq!(
        pr_card::call("Run command", "script/release.sh 0.4.1 --channel beta"),
        Some(Call::Release {
            version: "0.4.1".into(),
            channel: "beta".into()
        })
    );
    assert_eq!(
        pr_card::call(
            "Run command",
            "gh workflow run release.yml -f version=0.4.1 -f channel=beta"
        ),
        Some(Call::ReleaseWorkflow {
            version: "0.4.1".into(),
            channel: "beta".into()
        })
    );
    assert_eq!(
        pr_card::call("Run command", "gh release create v0.4.1"),
        Some(Call::ReleaseTag {
            tag: "v0.4.1".into()
        })
    );
    // A look at a PR it names is about that PR; other gh calls, and calls that aren't
    // commands, make no card.
    assert_eq!(
        pr_card::call("Run command", "gh pr view 128"),
        Some(Call::PrView("128".into()))
    );
    assert_eq!(pr_card::call("Run command", "gh pr view --json url"), None);
    assert_eq!(pr_card::call("Read", "gh pr create"), None);
    assert_eq!(
        pr_card::call(
            "Run command",
            "cargo build && gh pr create --title t --base main"
        ),
        Some(Call::PrCreate {
            title: Some("t".into()),
            base: Some("main".into()),
            head: None,
        })
    );
}

#[test]
fn finds_the_calls_in_powershell() {
    let calls = |d: &str| pr_card::calls("Run command", d);
    let view = |n: &str| vec![Call::PrView(n.into())];
    // What a command says, kept in a variable; a number kept in one is filled in, until it's
    // given something else.
    for d in [
        "$pr = gh pr view 128 --json state",
        "$pr=gh pr view 128 --json state",
        "$pr= gh pr view 128 --json state",
        "$id = 128; gh pr view $id",
        "$id=128\r\ngh pr view $id",
        "$id = 9; $id = 128; gh pr view $id",
        "if ($?) { $pr = gh pr view 128 }",
        "try { gh pr view 128 } catch { 'offline' }",
        "$id = 9; try { $id = 128 } catch { }; gh pr view $id",
        "$id = 128; '$id=9'; gh pr view $id",
        "$id = 128 # the open one\ngh pr view $id",
        "<# first\ngh pr merge 9\n#>\ngh pr view 128",
        "gh pr view <# not 9; gh pr merge 9 #> 128",
        "<#> gh pr merge 9 #>; gh pr view 128",
        "gh pr view `\n 128; Write-Output foo`\n bar",
    ] {
        assert_eq!(calls(d), view("128"), "{d}");
    }
    for d in [
        "$id = 9; $id = gh pr list; gh pr view $id",
        "$id = 9; try { $id = gh pr list } catch { }; gh pr view $id",
        "$id = 128 + 1; gh pr view $id",
        "$id = 128; $id += 1; gh pr view $id",
        "$id = 128; $id++; gh pr view $id",
        // An escaped quote doesn't end the text it's in.
        "Write-Output \"`\"; gh pr merge 9\"",
        "Write-Output \"Done.`nSay `\"hi`\"; gh pr merge 9\"",
        "Write-Output \"say `\"a`nb`\"; gh pr merge 9\"",
        // Nor is a number set in a body that may not run known after it.
        "$id = 128; if ($false) { $id = 9 }; gh pr view $id",
    ] {
        assert_eq!(calls(d), vec![], "{d}");
    }
    assert_eq!(
        calls("gh pr create --title \"Say `\"hi`\" twice\" --base main"),
        [Call::PrCreate {
            title: Some("Say \"hi\" twice".into()),
            base: Some("main".into()),
            head: None,
        }]
    );
    assert_eq!(calls("$pr = 'gh pr view 128'"), vec![]);
    // A backtick joins the lines.
    for end in ["\n", "\r\n"] {
        assert_eq!(
            calls(&format!(
                "gh pr create `{end}  --title \"Add it\" `{end}  --base main; gh pr view 128"
            )),
            [
                Call::PrCreate {
                    title: Some("Add it".into()),
                    base: Some("main".into()),
                    head: None,
                },
                Call::PrView("128".into())
            ]
        );
        // A here-string's body is text, an apostrophe in it too; what follows it is read.
        for q in ['\'', '"'] {
            assert_eq!(
                calls(&format!(
                    "git commit -m @{q}{end}Don't ship{end}gh pr merge 9{end}{q}@{end}gh pr view 128"
                )),
                view("128")
            );
        }
        // Blanks after its opening are allowed.
        assert_eq!(
            calls(&format!(
                "echo @' \t{end}Don't ship{end}gh pr view 9{end}'@{end}gh pr view 128"
            )),
            view("128")
        );
        assert_eq!(
            calls(&format!("@'{end}gh pr merge 9{end}'@ | python -")),
            vec![]
        );
        assert_eq!(calls(&format!("@'{end}gh pr merge 9")), vec![]);
    }
}

/// What PowerShell writes the same is still read as a POSIX shell means it.
#[test]
fn powershells_marks_keep_their_posix_meaning() {
    let calls = |d: &str| pr_card::calls("Run command", d);
    for d in [
        "echo `\ngh pr view 128\n`",
        "echo `\ngh pr view 128`; ls",
        "echo \"`gh pr view 128`\"",
        "echo \"it's `gh pr view 128`\"; ls",
        "echo \"`printf x `\"; gh pr view 128",
        "id=128; echo $(if true; then id=9; fi); gh pr view $id",
        "printf '\\n' @'\ntext\n'\ngh pr view 128",
    ] {
        assert_eq!(calls(d), [Call::PrView("128".into())], "{d}");
    }
    assert_eq!(
        calls("echo \"`git log -1`\"; gh pr view 128"),
        [Call::PrView("128".into())]
    );
    assert_eq!(
        calls("id=128; if false; then id=9; fi; gh pr view $id"),
        vec![]
    );
    assert_eq!(
        calls("gh pr create --title \"say \\\"a b\\\" now\" --base main"),
        [Call::PrCreate {
            title: Some("say \"a b\" now".into()),
            base: Some("main".into()),
            head: None,
        }]
    );
}

/// A merge or a watch of a pull request the line doesn't spell out isn't the branch's own.
#[test]
fn a_pull_request_the_line_leaves_open_makes_no_call() {
    let calls = |d: &str| pr_card::calls("Run command", d);
    for sub in ["merge", "checks"] {
        for d in [
            "if x; then id=9; gh pr SUB $id; fi",
            "if ($x) { $id = 9; gh pr SUB $id }",
            "gh pr SUB \"$id\" --repo acme/web",
            "gh pr SUB ${id}",
            "gh pr SUB https://github.com/acme/web/pull/$id",
            "gh pr SUB $(cat number)",
            "gh pr SUB `cat number`",
            "gh pr SUB (Get-Content number)",
        ] {
            let d = d.replace("SUB", sub);
            assert_eq!(calls(&d), vec![], "{d}");
        }
    }
    // None named is the branch's own, whatever else the line fills in.
    for d in [
        "gh pr merge",
        "gh pr merge --squash --subject \"$title\"",
        "gh pr merge --squash --match-head-commit $sha",
        "gh pr merge --squash --body-file $notes",
        "gh pr merge --squash 2>$null",
        "gh pr merge --squash > $log",
        "(gh pr merge --squash)",
    ] {
        assert_eq!(calls(d), [Call::PrMerge(None)], "{d}");
    }
    assert_eq!(calls("gh pr checks 2>$null"), [Call::PrChecks(None)]);
    assert_eq!(
        calls("id=9; gh pr merge $id"),
        [Call::PrMerge(Some("9".into()))]
    );
}

#[test]
fn pr_urls_come_out_of_output() {
    assert_eq!(
        pr_card::pr_url("https://github.com/o/r/pull/128"),
        Some(("https://github.com/o/r/pull/128".into(), 128, "o/r".into()))
    );
    assert_eq!(
        pr_card::pr_url("remote: Create a pull request\nhttps://github.com/o/r/pull/9\n"),
        Some(("https://github.com/o/r/pull/9".into(), 9, "o/r".into()))
    );
    // After a space of more than one byte, as Japanese text has.
    assert_eq!(
        pr_card::pr_url("作成しました　https://github.com/o/r/pull/7"),
        Some(("https://github.com/o/r/pull/7".into(), 7, "o/r".into()))
    );
    assert_eq!(pr_card::pr_url("no url here"), None);
}

#[test]
fn rows_roundtrip() {
    let card = Card {
        kind: Kind::Pr,
        number: Some(128),
        phase: Phase::Checking,
        ..Default::default()
    };
    let detail = serde_json::to_string(&card).unwrap();
    assert_eq!(pr_card::of_row("trek-task:x"), None);
    let c = pr_card::read(&pr_card::row_id("k"), &detail).unwrap();
    assert_eq!(c.number, Some(128));
    assert_eq!(c.phase, Phase::Checking);
    assert_eq!(c.chip(), "#128 Checking");
}

#[test]
fn run_ids_come_out_of_watch_output() {
    let out = "Refreshing run status every 30 seconds. Press Ctrl+C to quit.\n\n* main CI · 39547498529\nTriggered via push less than a minute ago\n";
    assert_eq!(pr_card::run_id_in(out), Some("39547498529".into()));
    assert_eq!(
        pr_card::run_id_in("✓ main CI · 39779843418\n"),
        Some("39779843418".into())
    );
    assert_eq!(
        pr_card::run_id_in("see https://github.com/o/r/actions/runs/123456789/job/1"),
        Some("123456789".into())
    );
    assert_eq!(pr_card::run_id_in("rc=1\nfailure"), None);
}

/// The cards in thread `id`'s live transcript, by row id.
fn cards(trek: &common::Trek, cx: &gpui_kit::TestAppContext, id: &str) -> Vec<(String, Card)> {
    trek.read(cx, |ws, _| {
        ws.live[id]
            .items
            .iter()
            .filter_map(|i| match i {
                Item::Tool { id, detail, .. } => pr_card::read(id, detail).map(|c| (id.clone(), c)),
                _ => None,
            })
            .collect()
    })
}

fn tool(id: &str, command: &str) -> AgentEvent {
    // What an ACP agent's `execute` call comes through as (`acp.rs`: "Run command" + the command).
    AgentEvent::ToolStarted {
        id: id.into(),
        title: "Run command".into(),
        detail: command.into(),
    }
}

fn finished(id: &str, output: &str) -> AgentEvent {
    AgentEvent::ToolFinished {
        id: id.into(),
        output: output.into(),
        ok: true,
    }
}

/// An embedded agent's `gh run watch <id>` in a thread with no PR card puts a run card in the
/// transcript as the call starts (only an existing PR card was moved once, so nothing showed), and
/// the call ending doesn't take it away.
#[test]
fn an_agents_run_watch_puts_a_run_card_in_the_transcript() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.quiet_thread(cx);
        trek.update(cx, |ws, cx| {
            ws.apply_events(
                &id,
                vec![
                    AgentEvent::TextDelta("Watching CI.".into()),
                    tool(
                        "exec:0#b3d9",
                        "gh run watch 39779843418 --interval 5 2>&1 | tail -5",
                    ),
                ],
                cx,
            )
        });
        cx.run_until_parked();
        let found = cards(&trek, cx, &id);
        assert_eq!(found.len(), 1, "{found:?}");
        let (row, card) = &found[0];
        assert_eq!(row, "trek-pr:run-39779843418");
        assert_eq!(card.kind, Kind::Run);
        assert_eq!(card.number, Some(39779843418));
        assert_eq!(card.phase, Phase::Checking);
        // Kept, but not shown before GitHub has named it (`a_run_shows_once_it_has_a_name`).
        assert!(!shows_a_card(&trek, cx, &id), "{:?}", trek.rows(cx));

        trek.update(cx, |ws, cx| {
            ws.apply_events(&id, vec![finished("exec:0#b3d9", "")], cx)
        });
        cx.run_until_parked();
        assert_eq!(cards(&trek, cx, &id).len(), 1);

        // Watching the same run again moves its card rather than adding one.
        trek.update(cx, |ws, cx| {
            ws.apply_events(&id, vec![tool("t2", "gh run watch 39779843418")], cx)
        });
        cx.run_until_parked();
        assert_eq!(cards(&trek, cx, &id).len(), 1);

        // Listing runs makes none; viewing the same run is its card again.
        trek.update(cx, |ws, cx| {
            ws.apply_events(
                &id,
                vec![
                    tool("t3", "gh run list --limit 3"),
                    finished("t3", ""),
                    tool("t4", "gh run view 39779843418"),
                    finished("t4", ""),
                ],
                cx,
            )
        });
        cx.run_until_parked();
        assert_eq!(cards(&trek, cx, &id).len(), 1);
    });
}

/// `gh run watch "$id"`: the run is known from what `gh` printed, so the card comes as the
/// call ends.
#[test]
fn a_run_watch_without_an_id_cards_the_run_gh_printed() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.quiet_thread(cx);
        trek.update(cx, |ws, cx| {
            ws.apply_events(
                &id,
                vec![tool(
                    "t1",
                    "id=$(gh run list --limit 1 --json databaseId -q '.[0].databaseId'); gh run watch \"$id\"",
                )],
                cx,
            )
        });
        cx.run_until_parked();
        assert!(cards(&trek, cx, &id).is_empty());
        trek.update(cx, |ws, cx| {
            ws.apply_events(&id, vec![finished("t1", "✓ main CI · 39547498529\n")], cx)
        });
        cx.run_until_parked();
        let found = cards(&trek, cx, &id);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].0, "trek-pr:run-39547498529");
        assert_eq!(found[0].1.kind, Kind::Run);
    });
}

#[test]
fn commands_on_separate_lines_are_each_looked_at() {
    // One tool call, several commands: the agent's usual way to commit, push and open the PR.
    assert_eq!(
        pr_card::call(
            "Run command",
            "git add -A\ngit commit -m \"x\"\ngit push -u origin feat\ngh pr create --title t --base main"
        ),
        Some(Call::PrCreate {
            title: Some("t".into()),
            base: Some("main".into()),
            head: None,
        })
    );
    assert_eq!(
        pr_card::call("Run command", "cd repo\ngh pr merge 128"),
        Some(Call::PrMerge(Some("128".into())))
    );
    assert_eq!(
        pr_card::call("Run command", "export X=1\nscript/release.sh 0.4.14"),
        Some(Call::Release {
            version: "0.4.14".into(),
            channel: "stable".into()
        })
    );
    // Text inside quotes or a heredoc is not a command.
    assert!(matches!(
        pr_card::call("Run command", "git commit -m \"fix; gh pr merge 5\""),
        Some(Call::Git(_))
    ));
    assert_eq!(
        pr_card::call(
            "Run command",
            "cat > notes.md <<'EOF'\ngh pr merge 5\nscript/release.sh 0.4.14\nEOF"
        ),
        None
    );
}

#[test]
fn a_release_that_publishes_nothing_makes_no_card() {
    for d in [
        "script/release.sh 0.4.14 --dry-run",
        "script/release.sh --dry-run 0.4.14 --channel beta",
        "script/release.sh --help",
    ] {
        assert_eq!(pr_card::call("Run command", d), None, "{d}");
    }
    // A workflow dry run publishes nothing either, but it runs on GitHub for most of an hour:
    // its run is followed, as a run.
    assert_eq!(
        pr_card::call(
            "Run command",
            "gh workflow run release.yml -f version=0.4.1-beta.4 -f channel=beta -f dry_run=true"
        ),
        Some(Call::WorkflowRun {
            workflow: "release.yml".into(),
            dry_run: Some("0.4.1-beta.4".into())
        })
    );
    // A real run, with the flag spelled false, still is one.
    assert_eq!(
        pr_card::call(
            "Run command",
            "gh workflow run release.yml -f version=0.4.14 -f dry_run=false"
        ),
        Some(Call::ReleaseWorkflow {
            version: "0.4.14".into(),
            channel: String::new()
        })
    );
}

fn failed(id: &str, output: &str) -> AgentEvent {
    AgentEvent::ToolFinished {
        id: id.into(),
        output: output.into(),
        ok: false,
    }
}

/// `gh workflow run` exits once the run is queued, which is not the release being published:
/// the card keeps Releasing for the watcher to settle from the run itself.
#[test]
fn a_workflow_dispatch_is_not_a_published_release() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.quiet_thread(cx);
        trek.update(cx, |ws, cx| {
            ws.apply_events(
                &id,
                vec![
                    tool(
                        "w1",
                        "gh workflow run release.yml -f version=0.4.14 -f channel=stable",
                    ),
                    finished(
                        "w1",
                        "Created workflow_dispatch event for release.yml at main\n",
                    ),
                ],
                cx,
            )
        });
        cx.run_until_parked();
        let found = cards(&trek, cx, &id);
        assert_eq!(found.len(), 1, "{found:?}");
        let card = &found[0].1;
        assert_eq!(card.kind, Kind::Release);
        assert_eq!(card.phase, Phase::Releasing, "{card:?}");
        assert!(card.workflow);

        // A dispatch that fails is a failed release.
        trek.update(cx, |ws, cx| {
            ws.apply_events(
                &id,
                vec![
                    tool("w2", "gh workflow run release.yml -f version=0.4.15"),
                    failed("w2", "could not create workflow dispatch event\n"),
                ],
                cx,
            )
        });
        cx.run_until_parked();
        let found = cards(&trek, cx, &id);
        assert_eq!(found.len(), 2, "{found:?}");
        assert_eq!(found[1].1.phase, Phase::Failed);
    });
}

/// A release run again for the same version is a card of its own, and the second command's end
/// finishes it, not the first one's.
#[test]
fn a_rerun_release_finishes_its_own_card() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.quiet_thread(cx);
        trek.update(cx, |ws, cx| {
            ws.apply_events(
                &id,
                vec![
                    tool("r1", "script/release.sh 0.4.13"),
                    failed("r1", "release: build failed\n"),
                    tool("r2", "script/release.sh 0.4.13"),
                ],
                cx,
            )
        });
        cx.run_until_parked();
        let found = cards(&trek, cx, &id);
        assert_eq!(found.len(), 2, "{found:?}");
        assert_ne!(found[0].0, found[1].0, "each card has its own row id");
        assert_eq!(found[0].1.phase, Phase::Failed);
        assert_eq!(found[1].1.phase, Phase::Releasing);

        trek.update(cx, |ws, cx| {
            ws.apply_events(&id, vec![finished("r2", "")], cx)
        });
        cx.run_until_parked();
        let found = cards(&trek, cx, &id);
        assert_eq!(
            found[0].1.phase,
            Phase::Failed,
            "the old card stays as it was"
        );
        assert_eq!(found[1].1.phase, Phase::Published);
    });
}

/// A card read back from the store with nothing to finish it stops working, so its spinner and
/// the frame loop behind it end; a card something follows, or one that isn't working, is left.
#[test]
fn a_card_nothing_can_finish_settles() {
    let release = Card {
        kind: Kind::Release,
        version: "0.4.13".into(),
        phase: Phase::Releasing,
        stages: vec![pr_card::Stage {
            label: "release.sh".into(),
            state: pr_card::CheckState::Running,
            ..Default::default()
        }],
        ..Default::default()
    };
    assert!(
        !pr_card::followable(&release),
        "a local script's card has no run to look up"
    );
    let mut settled = release.clone();
    assert!(pr_card::settle(&mut settled));
    assert_eq!(settled.phase, Phase::Failed);
    assert_eq!(settled.stages[0].state, pr_card::CheckState::Skipped);
    assert!(!pr_card::settle(&mut settled), "once is enough");

    let workflow = Card {
        workflow: true,
        ..release
    };
    assert!(pr_card::followable(&workflow));

    // A pull request is still there: it goes back to Open and nothing spins.
    let mut pr = Card {
        kind: Kind::Pr,
        number: Some(5),
        phase: Phase::Checking,
        ..Default::default()
    };
    assert!(pr_card::followable(&pr));
    assert!(pr_card::settle(&mut pr));
    assert_eq!(pr.phase, Phase::Open);
    // A PR that was just waiting for its owner stays as it is.
    let mut ready = Card {
        kind: Kind::Pr,
        phase: Phase::Ready,
        ..Default::default()
    };
    assert!(!pr_card::settle(&mut ready));
    assert_eq!(ready.phase, Phase::Ready);
}

// ---------- the calls of a real thread ----------
//
// The command strings below are verbatim from a thread whose agent (Claude Code, Bash tool)
// checked, merged and dispatched without a card: `gh pr checks 43` on a PR the thread had carded
// the day before, merges chained after `gh pr checks`, a release dry run and background polling
// loops.

fn calls(d: &str) -> Vec<Call> {
    pr_card::calls("Run command", d)
}

#[test]
fn the_calls_a_thread_made_without_a_card_are_each_found() {
    // Bash's `{"command":"gh pr checks 43","description":"Show pull request 43's checks"}`
    // comes as "Run command" with the command (the description is not the detail).
    assert_eq!(
        calls("gh pr checks 43"),
        [Call::PrChecks(Some("43".into()))]
    );
    // A merge chained after the checks it waited on is the merge.
    assert_eq!(
        calls(
            r#"gh pr view 49 --json mergeable,mergeStateStatus,additions,deletions,changedFiles --jq . && gh pr checks 49 | awk -F'\t' '{print $2}' | sort | uniq -c && gh pr merge 49 --merge 2>&1 | tail -2 && git fetch -q origin && git log --oneline -1 origin/main"#
        ),
        [Call::PrMerge(Some("49".into()))]
    );
    assert_eq!(
        calls(
            r#"gh pr view 53 --json mergeable,mergeStateStatus --jq . && gh pr checks 53 | awk -F'\t' '{print $2}' | sort | uniq -c && gh pr merge 53 --merge 2>&1 | tail -1; gh pr view 53 --json state --jq .state"#
        ),
        [Call::PrMerge(Some("53".into()))]
    );
    // Two PRs on one line: one call each.
    assert_eq!(
        calls(
            r#"gh pr merge 50 --merge 2>&1 | tail -1; gh pr view 50 --json state --jq .state; gh pr checks 48 2>&1 | grep -E "\tfail\t" | cut -f1,3"#
        ),
        [
            Call::PrMerge(Some("50".into())),
            Call::PrChecks(Some("48".into()))
        ]
    );
    // The release dry run, by itself and at the end of a wait in the background.
    assert_eq!(
        calls(
            r#"gh workflow run release.yml --ref main -f version=0.4.64-beta.2 -f channel=beta -f dry_run=true && n=0; until id=$(gh run list --workflow release.yml --limit 1 --json databaseId,createdAt --jq '.[0]|select(.createdAt>"2026-11-22T08")|.databaseId' 2>/dev/null) && [ -n "$id" ]; do n=$((n+1)); [ $n -gt 20 ] && break; sleep 5; done; echo "dry run: $id""#
        ),
        [Call::WorkflowRun {
            workflow: "release.yml".into(),
            dry_run: Some("0.4.64-beta.2".into()),
        }]
    );
    assert_eq!(
        calls(
            r#"sha=$(git rev-parse origin/main) && until [ "$(gh run list --workflow ci.yml --commit $sha --json status --jq '.[0].status' 2>/dev/null)" = "completed" ]; do sleep 60; done; c=$(gh run list --workflow ci.yml --commit $sha --json conclusion --jq '.[0].conclusion'); echo "CI on $sha: $c"; if [ "$c" = "success" ]; then gh workflow run release.yml --ref main -f version=0.4.64-beta.1 -f channel=beta -f dry_run=true && sleep 15 && gh run list --workflow release.yml --limit 1 --json databaseId,status,displayTitle --jq '.[0]'; fi"#
        ),
        [Call::WorkflowRun {
            workflow: "release.yml".into(),
            dry_run: Some("0.4.64-beta.1".into()),
        }]
    );
    // Polling a run in a loop, its id in a substitution or a variable.
    let run = |id: &str| vec![Call::RunView(id.into())];
    assert_eq!(
        calls(
            r#"ls ~/.claude/bin/watch-run.sh >/dev/null 2>&1; until [ "$(gh run view 44997571408 --json status --jq .status 2>/dev/null)" = "completed" ]; do sleep 90; done; gh run view 44997571408 --json conclusion,jobs --jq '{conclusion, jobs:[.jobs[]|[.name,.conclusion]|@tsv]}'"#
        ),
        run("44997571408")
    );
    assert_eq!(
        calls(
            r#"id=45009652043; while :; do s=$(gh run view $id --json status --jq .status 2>/dev/null); [ "$s" = "completed" ] && break; sleep 90; done; gh run view $id --json conclusion,jobs --jq '{conclusion, jobs:[.jobs[]|[.name,.conclusion]|@tsv]}'"#
        ),
        run("45009652043")
    );
    assert_eq!(
        calls(
            r#"until gh run view 44997789293 --json status -q .status | grep -q completed; do sleep 30; done; gh run view 44997789293 --json conclusion,jobs -q '.conclusion, ([.jobs[] | .name] | length)'"#
        ),
        run("44997789293")
    );
    // A run looked at through the API, and a job (not a run) that isn't one.
    assert_eq!(
        calls(
            r#"gh api repos/dokyit/Trek/actions/runs/44997571408/artifacts --jq '.artifacts[]|[.name,(.size_in_bytes/1048576|floor)]|@tsv'"#
        ),
        run("44997571408")
    );
    assert_eq!(
        calls(
            r#"date -u; gh api repos/dokyit/Trek/actions/jobs/136980045904 --jq '{started_at, steps:[.steps[]|[.name,.status,.conclusion,.started_at]|@tsv]}'"#
        ),
        []
    );
    // Many runs through a variable the loop sets: no run is named, so no card for each.
    assert_eq!(
        calls(
            r#"for r in $(gh run list -R dokyit/Trek --workflow release.yml -L 60 --json databaseId --jq '.[].databaseId'); do s=$(gh run view $r -R dokyit/Trek --json jobs --jq '[.jobs[] | .name]'); echo "$r $s"; done"#
        ),
        []
    );
    // More of what waits on CI.
    assert_eq!(
        calls("gh pr view 43 --json statusCheckRollup"),
        [Call::PrView("43".into())]
    );
    assert_eq!(
        calls("gh run rerun 45030254358 --failed"),
        [Call::RunRerun("45030254358".into())]
    );
    assert_eq!(
        calls("gh api -X POST repos/o/r/actions/runs/45030254358/rerun-failed-jobs"),
        [Call::RunRerun("45030254358".into())]
    );
    // `--interval`'s value isn't the run.
    assert_eq!(
        calls("gh run watch --interval 5 39779843418"),
        [Call::RunWatch(Some("39779843418".into()))]
    );
    assert_eq!(
        calls("(cd repo && gh pr checks 7 --watch)"),
        [Call::PrChecks(Some("7".into()))]
    );
    assert_eq!(
        calls("gh workflow run live.yml --ref feat/x"),
        [Call::WorkflowRun {
            workflow: "live.yml".into(),
            dry_run: None
        }]
    );
}

/// A made-up `gh` (test-fixtures' `fake_gh`) for these: `pr view` says what `pr` set,
/// `run list` and `run view --json` what `run` set.
struct FakeGh {
    dir: std::path::PathBuf,
}

impl FakeGh {
    fn new(name: &str) -> FakeGh {
        let dir = common::new_project(&format!("gh-card-{name}"));
        std::fs::copy(
            trek_test_fixtures::bin("fixture"),
            dir.join(format!("gh{}", std::env::consts::EXE_SUFFIX)),
        )
        .unwrap();
        let gh = FakeGh { dir };
        gh.pr(43, "OPEN");
        gh
    }

    fn path(&self) -> std::path::PathBuf {
        self.dir.join(format!("gh{}", std::env::consts::EXE_SUFFIX))
    }

    /// What `pr view` says next: PR `n` in `state`, its checks green. (And merged, once `gh pr
    /// merge` was asked for.)
    fn pr(&self, n: u64, state: &str) {
        self.view("merged.json", n, "MERGED", "SUCCESS");
        self.view("view.json", n, state, "SUCCESS");
    }

    fn view(&self, file: &str, n: u64, state: &str, conclusion: &str) {
        let check = |name: &str, conclusion: &str| {
            serde_json::json!({"__typename": "CheckRun", "name": name, "status": "COMPLETED",
                "conclusion": conclusion,
                "detailsUrl": "https://github.com/acme/web/actions/runs/45030254358/job/1"})
        };
        let view = serde_json::json!({
            "number": n, "title": "A motion pass",
            "url": format!("https://github.com/acme/web/pull/{n}"),
            "state": state, "mergeable": "MERGEABLE", "headRefName": "feat/motion-pass",
            "baseRefName": "main", "headRefOid": "11de3be",
            "statusCheckRollup": [check("Clippy", "SUCCESS"), check("Check (Linux, Arm)", conclusion)], "commits": [],
        });
        std::fs::write(self.dir.join(file), view.to_string()).unwrap();
    }

    fn offline(&self) {
        std::fs::write(self.dir.join("offline"), "").unwrap();
    }

    fn refuses_merges(&self, why: &str) {
        std::fs::write(self.dir.join("refuse"), why).unwrap();
    }

    /// The dispatched run: listed as started now, and finished `conclusion`.
    fn run(&self, id: u64, conclusion: &str) {
        let now = chrono::Utc::now().to_rfc3339();
        let url = format!("https://github.com/acme/web/actions/runs/{id}");
        let list = serde_json::json!([{"databaseId": id, "status": "completed",
            "conclusion": conclusion, "url": url, "createdAt": now}]);
        std::fs::write(self.dir.join("runs.json"), list.to_string()).unwrap();
        let view = serde_json::json!({"workflowName": "Release", "displayTitle": "Release",
            "headBranch": "main", "event": "workflow_dispatch", "status": "completed",
            "conclusion": conclusion, "url": url,
            "jobs": [{"name": "macOS", "status": "completed", "conclusion": conclusion,
                "startedAt": now, "completedAt": now}],
            "startedAt": now, "updatedAt": now});
        std::fs::write(self.dir.join("run.json"), view.to_string()).unwrap();
    }

    fn calls(&self, what: &str) -> usize {
        std::fs::read_to_string(self.dir.join("calls"))
            .unwrap_or_default()
            .lines()
            .filter(|l| l.contains(what))
            .count()
    }
}

/// Long enough for a card's watcher to look (its first look is a second in) and land.
fn let_watchers_look(cx: &mut gpui_kit::TestAppContext) {
    for _ in 0..4 {
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(1_500));
        cx.run_until_parked();
    }
}

/// The checks `gh pr checks 43` printed (three of its 29 lines, as they came).
const CHECKS_43: &str = "Check (Linux, Arm)\tpass\t1m30s\thttps://github.com/dokyit/Trek/actions/runs/45030254358/job/137232074456\t\nClippy\tpass\t5m4s\thttps://github.com/dokyit/Trek/actions/runs/45030254358/job/137232074189\t\nClippy (Linux)\tpass\t3m28s\thttps://github.com/dokyit/Trek/actions/runs/45030254358/job/137232074441\t\n";

/// A thread that never made the PR runs `gh pr checks 43` (Claude Code's Bash, as "Run
/// command"): it gets the PR's card, filled from `gh`, and once `gh` says the PR is green and
/// ready the card stops asking (it's not the thread's PR to follow for an hour).
#[test]
fn a_thread_that_didnt_make_the_pr_gets_a_card_for_its_checks() {
    run(async |cx| {
        let trek = open(cx);
        let gh = FakeGh::new("checks");
        let id = trek.quiet_thread(cx);
        let path = gh.path();
        trek.update(cx, |ws, cx| {
            ws.pr_checks.set_gh_path(Some(path));
            ws.apply_events(
                &id,
                vec![
                    tool("toolu_01TAnPamNW8wWgPPfoe4pzX8", "gh pr checks 43"),
                    finished("toolu_01TAnPamNW8wWgPPfoe4pzX8", CHECKS_43),
                ],
                cx,
            )
        });
        cx.run_until_parked();
        let found = cards(&trek, cx, &id);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].1.number, Some(43));
        assert!(!found[0].1.opened, "a look, not the thread's own PR");
        assert!(
            trek.rows(cx).iter().any(|r| r == "pr-card"),
            "{:?}",
            trek.rows(cx)
        );

        let_watchers_look(cx);
        let found = cards(&trek, cx, &id);
        let card = &found[0].1;
        assert_eq!(card.title, "A motion pass");
        assert_eq!(card.phase, Phase::Ready, "{card:?}");
        assert_eq!(card.checks.len(), 2);
        assert!(
            trek.read(cx, |ws, _| ws.live[&id].pr_watching.is_empty()),
            "a PR looked at stops being asked about once it's said where it stands"
        );
        let asked = gh.calls("pr view");
        assert!(asked >= 1);
        let_watchers_look(cx);
        assert_eq!(gh.calls("pr view"), asked);
    });
}

/// The reported case: the thread carded PR 43 a turn and many rows ago, then ran
/// `gh pr checks 43`. Its one card comes down to the call, rather than being updated up there
/// where nobody looks, and there's still one.
#[test]
fn checks_on_a_pr_carded_long_ago_bring_its_card_to_the_call() {
    run(async |cx| {
        let trek = open(cx);
        let gh = FakeGh::new("moved");
        let id = trek.quiet_thread(cx);
        let path = gh.path();
        trek.update(cx, |ws, cx| {
            ws.pr_checks.set_gh_path(Some(path));
            ws.apply_events(
                &id,
                vec![
                    tool("c1", "gh pr create --title \"A motion pass\" --base main"),
                    finished("c1", "https://github.com/acme/web/pull/43\n"),
                ],
                cx,
            );
            let live = ws.live.get_mut(&id).unwrap();
            live.items.push(Item::User {
                text: "next".into(),
                images: vec![],
                at: None,
                resume: None,
                aside: false,
            });
            for i in 0..30 {
                live.items.push(Item::Tool {
                    id: format!("t{i}"),
                    title: "Run command".into(),
                    detail: "cargo test".into(),
                    output: String::new(),
                    status: trek_core::store::ToolStatus::Done,
                });
            }
        });
        let before = cards(&trek, cx, &id);
        assert_eq!(before.len(), 1);
        trek.update(cx, |ws, cx| {
            ws.apply_events(&id, vec![tool("k", "gh pr checks 43")], cx)
        });
        cx.run_until_parked();
        let after = cards(&trek, cx, &id);
        assert_eq!(after.len(), 1, "{after:?}");
        assert_eq!(after[0].0, before[0].0, "the same card, by its row id");
        let last = trek.read(cx, |ws, _| match ws.live[&id].items.last() {
            Some(Item::Tool { id, .. }) => id.clone(),
            other => format!("{other:?}"),
        });
        assert_eq!(last, before[0].0, "the card is at the call now");
        assert_eq!(after[0].1.phase, Phase::Checking);

        // Merging it right after leaves it where it is.
        trek.update(cx, |ws, cx| {
            ws.apply_events(
                &id,
                vec![tool("m", "gh pr merge 43 --merge 2>&1 | tail -1")],
                cx,
            )
        });
        cx.run_until_parked();
        let merged = cards(&trek, cx, &id);
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].1.phase, Phase::Merging);
        let len = trek.read(cx, |ws, _| ws.live[&id].items.len());
        let at = trek.read(cx, |ws, _| {
            ws.live[&id]
                .items
                .iter()
                .position(|i| matches!(i, Item::Tool { id, .. } if *id == before[0].0))
        });
        assert_eq!(at, Some(len - 2), "still just above the merge's own row");
    });
}

/// `gh pr merge N` of a PR the thread has no card for gets the PR's card, merging, and `gh`
/// says merged; the PR the same line looks at gets one too.
#[test]
fn merging_a_pr_the_thread_has_no_card_for_makes_one() {
    run(async |cx| {
        let trek = open(cx);
        let gh = FakeGh::new("merge");
        gh.pr(50, "MERGED");
        let id = trek.quiet_thread(cx);
        let path = gh.path();
        trek.update(cx, |ws, cx| {
            ws.pr_checks.set_gh_path(Some(path));
            ws.apply_events(
                &id,
                vec![
                    tool(
                        "m",
                        r#"gh pr merge 50 --merge 2>&1 | tail -1; gh pr view 50 --json state --jq .state; gh pr checks 48 2>&1 | grep -E "\tfail\t" | cut -f1,3"#,
                    ),
                    finished("m", "MERGED\n"),
                ],
                cx,
            )
        });
        cx.run_until_parked();
        let found = cards(&trek, cx, &id);
        assert_eq!(found.len(), 2, "PR 50's and PR 48's: {found:?}");
        assert_eq!(found[0].1.number, Some(50));
        assert_eq!(found[0].1.phase, Phase::Merging);
        assert_eq!(found[1].1.number, Some(48));
        let_watchers_look(cx);
        let found = cards(&trek, cx, &id);
        assert_eq!(found[0].1.phase, Phase::Merged, "{:?}", found[0].1);
    });
}

/// A release dry run is followed as a run: the card finds the run its dispatch made and ends
/// passed, not published.
#[test]
fn a_release_dry_run_is_followed_as_its_run() {
    run(async |cx| {
        let trek = open(cx);
        let gh = FakeGh::new("dry");
        let id = trek.quiet_thread(cx);
        let path = gh.path();
        trek.update(cx, |ws, cx| {
            ws.pr_checks.set_gh_path(Some(path));
            ws.apply_events(
                &id,
                vec![tool(
                    "w",
                    "gh workflow run release.yml --ref main -f version=0.4.64-beta.2 -f channel=beta -f dry_run=true",
                )],
                cx,
            )
        });
        cx.run_until_parked();
        let found = cards(&trek, cx, &id);
        assert_eq!(found.len(), 1, "{found:?}");
        let card = &found[0].1;
        assert_eq!(card.kind, Kind::Run);
        assert_eq!(card.dispatch, "release.yml");
        assert_eq!(card.subject, "Dry run of v0.4.64-beta.2");
        gh.run(45009652043, "success");
        trek.update(cx, |ws, cx| {
            ws.apply_events(
                &id,
                vec![finished(
                    "w",
                    "Created workflow_dispatch event for release.yml at main\n",
                )],
                cx,
            )
        });
        let_watchers_look(cx);
        let card = cards(&trek, cx, &id)[0].1.clone();
        assert_eq!(card.number, Some(45009652043), "{card:?}");
        assert_eq!(card.phase, Phase::Passed, "{card:?}");
        assert_eq!(card.subject, "Dry run of v0.4.64-beta.2");
        assert_eq!(pr_card::notes_url(&card), None);

        // A dispatch GitHub refuses is a failed card, with what `gh` said.
        trek.update(cx, |ws, cx| {
            ws.apply_events(
                &id,
                vec![
                    tool("w2", "gh workflow run live.yml --ref nope"),
                    failed("w2", "could not create workflow dispatch event: HTTP 422\n"),
                ],
                cx,
            )
        });
        cx.run_until_parked();
        let found = cards(&trek, cx, &id);
        assert_eq!(found.len(), 2);
        assert_eq!(found[1].1.phase, Phase::Failed);
    });
}

/// What a sub-agent waits on gets its card in the thread; what it only looks at once, and its
/// `git` work, don't.
#[test]
fn a_sub_agents_wait_on_ci_shows_in_the_thread() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.quiet_thread(cx);
        let call = |n: &str, cmd: &str| AgentEvent::TaskLog {
            task: "toolu_sub".into(),
            entry: trek_agents::TaskEntry::Call {
                id: n.into(),
                title: "Run command".into(),
                detail: cmd.into(),
            },
        };
        trek.update(cx, |ws, cx| {
            ws.apply_events(
                &id,
                vec![
                    call("a", "gh run view 45000121198 --json jobs"),
                    call("b", "git push -u origin feat/x"),
                    call(
                        "c",
                        r#"until [ "$(gh run view 45030254358 --json status --jq .status)" = completed ]; do sleep 30; done; gh run view 45030254358 --json conclusion,jobs --jq '.conclusion'"#,
                    ),
                ],
                cx,
            )
        });
        cx.run_until_parked();
        let found = cards(&trek, cx, &id);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].1.number, Some(45030254358));
        assert_eq!(found[0].1.kind, Kind::Run);
    });
}

/// A thread follows a few cards closely at most: one more and the longest followed stops.
#[test]
fn a_thread_follows_a_few_cards_at_most() {
    run(async |cx| {
        let trek = open(cx);
        let gh = FakeGh::new("cap");
        let id = trek.quiet_thread(cx);
        let path = gh.path();
        let runs: Vec<AgentEvent> = (0..9)
            .map(|i| tool(&format!("r{i}"), &format!("gh run watch 4500000000{i}")))
            .collect();
        trek.update(cx, |ws, cx| {
            ws.pr_checks.set_gh_path(Some(path));
            ws.apply_events(&id, runs, cx)
        });
        cx.run_until_parked();
        assert_eq!(cards(&trek, cx, &id).len(), 9);
        let watching = trek.read(cx, |ws, _| ws.live[&id].pr_watching.len());
        assert_eq!(watching, trek_app::workspace::PR_WATCHERS);
    });
}

/// A card in a narrow column (a split's pane, a small window): the lines changed stay whole and
/// inside the card, under the badge if need be; the branch names and the commit count give way.
#[test]
fn a_narrow_cards_lines_changed_stay_whole() {
    use gpui_kit::{px, size};
    run(async |cx| {
        let trek = open(cx);
        let gh = FakeGh::new("narrow");
        let commit = serde_json::json!({"messageHeadline": "A step", "oid": "11de3be"});
        let view = serde_json::json!({
            "number": 43, "title": "Refresh sessions in the auth middleware",
            "url": "https://github.com/acme/web/pull/43",
            "state": "OPEN", "mergeable": "MERGEABLE",
            "headRefName": "feat/refresh-sessions-in-the-middleware",
            "baseRefName": "main", "headRefOid": "11de3be", "additions": 94, "deletions": 6,
            "statusCheckRollup": [], "commits": [commit.clone(), commit.clone(), commit],
        });
        std::fs::write(gh.dir.join("view.json"), view.to_string()).unwrap();
        let id = trek.quiet_thread(cx);
        let path = gh.path();
        trek.update(cx, |ws, cx| {
            ws.pr_checks.set_gh_path(Some(path));
            ws.apply_events(
                &id,
                vec![
                    tool("toolu_narrow", "gh pr checks 43"),
                    finished("toolu_narrow", CHECKS_43),
                ],
                cx,
            )
        });
        let_watchers_look(cx);
        let card = cards(&trek, cx, &id).remove(0).1;
        assert_eq!((card.added, card.removed), (Some(94), Some(6)), "{card:?}");
        let drawn = |trek: &common::Trek, cx: &mut gpui_kit::TestAppContext, name: &'static str| {
            trek.render(cx);
            (0..20u64).find_map(|ix| trek.bounds(cx, (name, ix)))
        };
        let wide = drawn(&trek, cx, "pr-stats").expect("the lines changed");
        for width in [760., 640.] {
            cx.simulate_window_resize(trek.window, size(px(width), px(700.)));
            trek.render(cx);
            let head = drawn(&trek, cx, "pr-head").expect("the card's header");
            let stats = drawn(&trek, cx, "pr-stats").expect("the lines changed");
            assert_eq!(stats.size.width, wide.size.width, "cut short at {width}");
            assert!(
                stats.right() <= head.right() - px(15.),
                "past the card's edge at {width}: {stats:?} in {head:?}"
            );
            // What gives way is never drawn over them.
            if let Some(commits) = drawn(&trek, cx, "pr-commits") {
                assert!(commits.right() <= stats.left(), "{commits:?} {stats:?}");
            }
        }
    });
}

/// The card's Merge asks the `gh` its looks ask (a made-up one here, as in the isolated app,
/// where there is no other): the card ends merged, its branch deleted.
#[test]
fn merge_asks_the_gh_the_card_looks_with() {
    run(async |cx| {
        let trek = open(cx);
        let gh = FakeGh::new("merge");
        let id = trek.quiet_thread(cx);
        let path = gh.path();
        trek.update(cx, |ws, cx| {
            ws.pr_checks.set_gh_path(Some(path));
            ws.apply_events(
                &id,
                vec![
                    tool("toolu_merge", "gh pr checks 43"),
                    finished("toolu_merge", CHECKS_43),
                ],
                cx,
            )
        });
        let_watchers_look(cx);
        let (row, card) = cards(&trek, cx, &id).remove(0);
        assert_eq!(card.phase, Phase::Ready, "{card:?}");
        assert_eq!(gh.calls("pr merge"), 0);
        // GitHub is asked where it stands, and has it merged once told to.
        let looks = gh.calls("pr view");
        trek.update(cx, |ws, cx| ws.pr_merge(&id, &row, None, cx));
        settle(cx).await;
        assert!(gh.calls("pr view") > looks, "a look before the merge");
        let_watchers_look(cx);
        assert_eq!(gh.calls("--merge --delete-branch"), 1);
        assert_eq!(gh.calls("pr merge"), 1);
        assert_eq!(gh.calls("--match-head-commit"), 0);
        let card = cards(&trek, cx, &id).remove(0).1;
        assert_eq!(card.phase, Phase::Merged, "{card:?}");
        assert!(card.branch_deleted && !card.merging, "{card:?}");
        // One that was said yes to for a commit is for that commit.
        gh.pr(43, "OPEN");
        let (id, row) = ready_card(&trek, cx, &gh);
        let commit = Some("d29f50a1".to_string());
        trek.update(cx, |ws, cx| ws.pr_merge(&id, &row, commit, cx));
        settle(cx).await;
        assert_eq!(gh.calls("--match-head-commit d29f50a1"), 1);
    });
}

/// Two threads side by side, the card in the pane without the focus, the other pane's terminal
/// open under them: one press on Merge both gives the card's pane the focus and merges. The
/// focus moving hides the dock (it follows the focus) and the transcript, kept at its end, slides
/// down under the pointer: moved as the button went down, the focus left the button somewhere
/// else by the time it came up, and it took a second press.
#[test]
fn one_press_on_a_card_in_the_other_pane_is_enough() {
    use gpui_kit::test::TestWindowExt as _;
    use trek_app::workspace::split::Pane;
    run(async |cx| {
        let trek = open(cx);
        let gh = FakeGh::new("beside");
        let left = trek.quiet_thread(cx);
        let right = trek.quiet_thread(cx);
        let path = gh.path();
        let long = (1..=30)
            .map(|n| format!("Paragraph {n} of what the agent found."))
            .collect::<Vec<_>>()
            .join("\n\n");
        trek.update(cx, |ws, cx| {
            ws.pr_checks.set_gh_path(Some(path));
            ws.apply_events(
                &left,
                vec![
                    AgentEvent::TextDelta(long),
                    tool("toolu_beside", "gh pr checks 43"),
                    finished("toolu_beside", CHECKS_43),
                ],
                cx,
            );
            ws.navigate(trek_app::workspace::Route::Thread(left.clone()), cx);
            ws.open_beside(&right, cx);
        });
        let_watchers_look(cx);
        trek.render(cx);
        let focus = |trek: &common::Trek, cx: &gpui_kit::TestAppContext| {
            trek.read(cx, |ws, _| ws.split.as_ref().expect("a split").focus)
        };
        assert_eq!(focus(&trek, cx), Pane::Right);
        // The right pane's thread has its terminal open.
        trek.window(cx, |window, cx| {
            window.within("split-pane-right").click("open-terminal", cx)
        });
        trek.render(cx);
        assert!(trek.visible(cx, "terminal-dock"));
        assert_eq!(focus(&trek, cx), Pane::Right);
        let (_, card) = cards(&trek, cx, &left).remove(0);
        assert_eq!(card.phase, Phase::Ready, "{card:?}");
        let merge = (0..20usize)
            .map(|ix| ("pr-merge", ix))
            .find(|&id| trek.bounds(cx, id).is_some())
            .expect("the card's Merge");
        let head = |trek: &common::Trek, cx: &mut gpui_kit::TestAppContext| {
            (0..20usize)
                .find_map(|ix| trek.bounds(cx, ("pr-head", ix)))
                .expect("the card")
        };
        let pressed_at = head(&trek, cx);
        trek.window(cx, |window, cx| {
            window.within("split-pane-left").click(merge, cx)
        });
        assert_eq!(focus(&trek, cx), Pane::Left);
        trek.render(cx);
        assert!(
            !trek.visible(cx, "terminal-dock"),
            "the dock follows the focus"
        );
        let_watchers_look(cx);
        assert_eq!(gh.calls("pr merge"), 1, "the first press merged");
        let card = cards(&trek, cx, &left).remove(0).1;
        assert_eq!(card.phase, Phase::Merged, "{card:?}");
        // What made it hard: the card is somewhere else once the focus has moved.
        let now = head(&trek, cx);
        assert_ne!(
            now.origin.y, pressed_at.origin.y,
            "the card didn't move: {now:?}"
        );
    });
}

/// What `gh` was asked is back, and what it led to is done.
async fn settle(cx: &mut gpui_kit::TestAppContext) {
    for _ in 0..4 {
        cx.run_until_parked();
        cx.background_executor
            .timer(std::time::Duration::from_millis(20))
            .await;
    }
    cx.run_until_parked();
}

/// The slow watch's next beat.
async fn beat(cx: &mut gpui_kit::TestAppContext) {
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(31));
    settle(cx).await;
}

/// A thread on screen that looked at PR 43, which is ready to merge: (thread, the card's row). Its
/// watcher is done with it.
fn ready_card(
    trek: &common::Trek,
    cx: &mut gpui_kit::TestAppContext,
    gh: &FakeGh,
) -> (String, String) {
    let id = trek.quiet_thread(cx);
    let path = gh.path();
    trek.update(cx, |ws, cx| {
        ws.pr_checks.set_gh_path(Some(path));
        ws.navigate(trek_app::workspace::Route::Thread(id.clone()), cx);
        ws.apply_events(
            &id,
            vec![tool("look", "gh pr checks 43"), finished("look", CHECKS_43)],
            cx,
        )
    });
    let_watchers_look(cx);
    trek.render(cx);
    cx.run_until_parked();
    let (row, card) = cards(trek, cx, &id).remove(0);
    assert_eq!(card.phase, Phase::Ready, "{card:?}");
    assert!(trek.read(cx, |ws, _| ws.live[&id].pr_watching.is_empty()));
    (id, row)
}

fn phase(trek: &common::Trek, cx: &gpui_kit::TestAppContext, id: &str) -> Phase {
    cards(trek, cx, id).remove(0).1.phase
}

fn time_passes(trek: &common::Trek, cx: &mut gpui_kit::TestAppContext, seconds: i64) {
    trek.update(cx, |ws, _| ws.pr_checks.looks_were(seconds * 1000));
}

/// The reported case: a pull request merged somewhere Trek doesn't see (the website, a teammate)
/// after its card's watcher was done. On screen, the card catches up by itself, less and less
/// often while nothing changes, and stops for good once it's merged.
#[test]
fn a_card_on_screen_catches_up_with_a_merge_made_elsewhere() {
    run(async |cx| {
        let trek = open(cx);
        let gh = FakeGh::new("elsewhere");
        let (id, _) = ready_card(&trek, cx, &gh);
        // Not again right after its watcher's look.
        let looks = gh.calls("pr view");
        beat(cx).await;
        assert_eq!(gh.calls("pr view"), looks);
        // A minute on it's looked at, then not for two.
        time_passes(&trek, cx, 61);
        beat(cx).await;
        assert_eq!(gh.calls("pr view"), looks + 1);
        time_passes(&trek, cx, 61);
        beat(cx).await;
        assert_eq!(gh.calls("pr view"), looks + 1);
        assert_eq!(phase(&trek, cx, &id), Phase::Ready);
        gh.pr(43, "MERGED");
        time_passes(&trek, cx, 61);
        beat(cx).await;
        assert_eq!(phase(&trek, cx, &id), Phase::Merged);
        let looks = gh.calls("pr view");
        time_passes(&trek, cx, 3000);
        trek.render(cx);
        beat(cx).await;
        assert_eq!(gh.calls("pr view"), looks, "nothing left to ask");
    });
}

/// Out of sight a card asks nothing; coming back it's looked at at once.
#[test]
fn a_card_that_comes_back_on_screen_catches_up_at_once() {
    use trek_app::workspace::{Route, SettingsPage};
    run(async |cx| {
        let trek = open(cx);
        let gh = FakeGh::new("back");
        let (id, _) = ready_card(&trek, cx, &gh);
        trek.update(cx, |ws, cx| {
            ws.navigate(Route::Settings(SettingsPage::General), cx)
        });
        trek.render(cx);
        gh.pr(43, "MERGED");
        let looks = gh.calls("pr view");
        time_passes(&trek, cx, 600);
        beat(cx).await;
        beat(cx).await;
        assert_eq!(gh.calls("pr view"), looks, "nobody sees it");
        trek.update(cx, |ws, cx| ws.navigate(Route::Thread(id.clone()), cx));
        trek.render(cx);
        settle(cx).await;
        assert_eq!(phase(&trek, cx, &id), Phase::Merged);
        assert_eq!(gh.calls("pr view"), looks + 1);
    });
}

/// Back sooner than its next look was due: it's looked at once the last one isn't fresh any more.
/// A second window's transcript that closed keeps nothing in sight.
#[test]
fn a_card_that_comes_back_doesnt_wait_out_its_minute() {
    use trek_app::workspace::{Route, SettingsPage};
    run(async |cx| {
        let trek = open(cx);
        let gh = FakeGh::new("back-soon");
        let (id, row) = ready_card(&trek, cx, &gh);
        gh.pr(43, "MERGED");
        let looks = gh.calls("pr view");
        trek.update(cx, |ws, cx| {
            ws.navigate(Route::Settings(SettingsPage::General), cx)
        });
        trek.render(cx);
        time_passes(&trek, cx, 31);
        trek.update(cx, |ws, cx| ws.navigate(Route::Thread(id.clone()), cx));
        trek.render(cx);
        settle(cx).await;
        assert_eq!(gh.calls("pr view"), looks + 1);
        assert_eq!(phase(&trek, cx, &id), Phase::Merged);

        let rows = vec![row];
        let view = trek.ws.entity_id();
        trek.update(cx, |ws, cx| {
            ws.pr_cards_shown(view, id.clone(), rows.clone(), cx);
            assert!(ws.pr_checks.shows(view, &id, &rows));
            ws.pr_checks.closed(view);
            assert!(ws.pr_checks.shows(view, &id, &[]));
        });
    });
}

/// A script of the project's own merges it: one look as it ends, whoever has the thread open, and
/// one more for a command that ends while the last look is fresh, once it isn't.
#[test]
fn a_command_that_may_have_merged_it_gets_one_look_as_it_ends() {
    use trek_app::workspace::{Route, SettingsPage};
    run(async |cx| {
        let trek = open(cx);
        let gh = FakeGh::new("script");
        let (id, _) = ready_card(&trek, cx, &gh);
        trek.update(cx, |ws, cx| {
            ws.navigate(Route::Settings(SettingsPage::General), cx)
        });
        trek.render(cx);
        time_passes(&trek, cx, 600);
        let looks = gh.calls("pr view");
        let ran = |call: &str, command: &str| vec![tool(call, command), finished(call, "")];
        // One that has nothing to do with it.
        trek.update(cx, |ws, cx| ws.apply_events(&id, ran("a", "ls -la"), cx));
        settle(cx).await;
        assert_eq!(gh.calls("pr view"), looks);
        let land = "./script/land.sh 43";
        trek.update(cx, |ws, cx| ws.apply_events(&id, ran("b", land), cx));
        settle(cx).await;
        assert_eq!(gh.calls("pr view"), looks + 1);
        assert_eq!(phase(&trek, cx, &id), Phase::Ready, "it hadn't");
        gh.pr(43, "MERGED");
        trek.update(cx, |ws, cx| ws.apply_events(&id, ran("c", land), cx));
        settle(cx).await;
        assert_eq!(gh.calls("pr view"), looks + 1, "too soon after the last");
        time_passes(&trek, cx, 31);
        beat(cx).await;
        assert_eq!(gh.calls("pr view"), looks + 2);
        assert_eq!(phase(&trek, cx, &id), Phase::Merged);
    });
}

/// Merge on a card older than what happened on GitHub: it says that instead of acting.
#[test]
fn merge_looks_at_github_before_it_acts() {
    run(async |cx| {
        let trek = open(cx);
        for (name, state, conclusion, then) in [
            ("merged", "MERGED", "SUCCESS", Phase::Merged),
            ("closed", "CLOSED", "SUCCESS", Phase::Closed),
            ("red", "OPEN", "FAILURE", Phase::Open),
        ] {
            let gh = FakeGh::new(&format!("before-{name}"));
            let (id, row) = ready_card(&trek, cx, &gh);
            gh.view("view.json", 43, state, conclusion);
            trek.update(cx, |ws, cx| ws.pr_merge(&id, &row, None, cx));
            settle(cx).await;
            let card = cards(&trek, cx, &id).remove(0).1;
            assert_eq!(card.phase, then, "{name}: {card:?}");
            assert!(!card.merging, "{name}");
            assert_eq!(gh.calls("pr merge"), 0, "{name}");
        }
        // GitHub can't be asked: nothing's done, and the card says so.
        let gh = FakeGh::new("before-offline");
        let (id, row) = ready_card(&trek, cx, &gh);
        gh.offline();
        trek.update(cx, |ws, cx| ws.pr_merge(&id, &row, None, cx));
        settle(cx).await;
        let card = cards(&trek, cx, &id).remove(0).1;
        assert!(pr_card::says_merge_failed(&card), "{card:?}");
        assert_eq!(gh.calls("pr merge"), 0);
    });
}

/// `gh pr merge` that GitHub refuses leaves the pull request open: the card said Merging for good.
#[test]
fn a_merge_that_failed_isnt_merging_for_good() {
    run(async |cx| {
        let trek = open(cx);
        let gh = FakeGh::new("refused");
        let (id, _) = ready_card(&trek, cx, &gh);
        trek.update(cx, |ws, cx| {
            ws.apply_events(
                &id,
                vec![
                    tool("m", "gh pr merge 43 --merge"),
                    AgentEvent::ToolFinished {
                        id: "m".into(),
                        output: "GraphQL: Base branch was modified".into(),
                        ok: false,
                    },
                ],
                cx,
            )
        });
        assert!(!cards(&trek, cx, &id).remove(0).1.merging);
        time_passes(&trek, cx, 61);
        beat(cx).await;
        let card = cards(&trek, cx, &id).remove(0).1;
        assert!(!card.merging && card.phase != Phase::Merging, "{card:?}");
    });
}

/// Change the card `row` of thread `id` as if something had.
fn change(
    trek: &common::Trek,
    cx: &mut gpui_kit::TestAppContext,
    (id, row): (&str, &str),
    f: impl FnOnce(&mut Card),
) {
    trek.update(cx, |ws, _| {
        let live = ws.live.get_mut(id).unwrap();
        let ix = live
            .items
            .iter()
            .position(|i| matches!(i, Item::Tool { id, .. } if id == row))
            .unwrap();
        pr_card::edit(live, ix, f);
    });
}

/// GitHub refuses a merge pressed on the card: why stays up long enough to be read, though the
/// pull request is as ready as before, and then it's Ready again.
#[test]
fn why_a_merge_was_refused_can_be_read() {
    run(async |cx| {
        let trek = open(cx);
        let gh = FakeGh::new("refused-press");
        let (id, row) = ready_card(&trek, cx, &gh);
        gh.refuses_merges("Base branch was modified");
        trek.update(cx, |ws, cx| ws.pr_merge(&id, &row, None, cx));
        settle(cx).await;
        let looks = gh.calls("pr view");
        for _ in 0..3 {
            let_watchers_look(cx);
        }
        assert!(gh.calls("pr view") > looks, "its watcher has looked since");
        let card = cards(&trek, cx, &id).remove(0).1;
        assert_eq!(card.step, "Merge failed: Base branch was modified");
        // A minute later.
        change(&trek, cx, (&id, &row), |c| c.phase_at_ms -= 61_000);
        let_watchers_look(cx);
        assert_eq!(phase(&trek, cx, &id), Phase::Ready);
    });
}

/// Trek quit while a card was merging: read in again, it's what GitHub says.
#[test]
fn a_merge_cut_off_by_quitting_isnt_merging_for_good() {
    use trek_app::workspace::{Route, SettingsPage};
    run(async |cx| {
        let trek = open(cx);
        let gh = FakeGh::new("cut-off");
        let (id, row) = ready_card(&trek, cx, &gh);
        change(&trek, cx, (&id, &row), |c| {
            c.merging = true;
            c.phase = Phase::Merging;
        });
        // Kept with the next thing that happens.
        trek.update(cx, |ws, cx| {
            ws.apply_events(&id, vec![tool("ls", "ls -la"), finished("ls", "")], cx)
        });
        beat(cx).await;
        assert!(cards(&trek, cx, &id).remove(0).1.merging);
        trek.update(cx, |ws, cx| {
            ws.navigate(Route::Settings(SettingsPage::General), cx);
            ws.live.remove(&id);
            ws.navigate(Route::Thread(id.clone()), cx);
        });
        settle(cx).await;
        let_watchers_look(cx);
        let card = cards(&trek, cx, &id).remove(0).1;
        assert!(!card.merging && card.phase == Phase::Ready, "{card:?}");
    });
}

/// The thread's transcript as a phone gets it.
async fn on_the_phone(
    trek: &common::Trek,
    cx: &mut gpui_kit::TestAppContext,
    id: &str,
) -> Vec<(String, trek_remote::ItemBody)> {
    let (reply, mut rx) = tokio::sync::oneshot::channel();
    let request = trek_remote::HostRequest::Transcript {
        thread_id: id.into(),
        after_seq: None,
        limit: None,
        reply,
    };
    trek.update(cx, |ws, cx| ws.remote_request(request, cx));
    let deadline = std::time::Instant::now() + common::REAL_TIME_LIMIT;
    loop {
        cx.run_until_parked();
        if let Ok(done) = rx.try_recv() {
            return done
                .unwrap()
                .items
                .into_iter()
                .map(|i| (i.id, i.body))
                .collect();
        }
        assert!(std::time::Instant::now() < deadline, "no answer");
        beat(cx).await;
    }
}

fn shows_a_card(trek: &common::Trek, cx: &gpui_kit::TestAppContext, id: &str) -> bool {
    let chip = trek.read(cx, |ws, _| ws.pr_chip(id)).is_some();
    let row = trek.rows(cx).iter().any(|r| r == "pr-card");
    assert_eq!(chip, row, "the card and the chip come together");
    row
}

/// The reported case: the hour's count of looks was used up by the cards followed closely, so a
/// run's card made after that was never filled in and stood at "Workflow, Starting".
#[test]
fn a_run_followed_once_the_hours_looks_are_used_up_still_gets_its_name() {
    run(async |cx| {
        let trek = open(cx);
        let gh = FakeGh::new("counted-out");
        gh.run(45000000001, "success");
        let id = trek.quiet_thread(cx);
        let path = gh.path();
        trek.update(cx, |ws, cx| {
            ws.pr_checks.set_gh_path(Some(path));
            while ws.pr_checks.take_poll(trek_core::store::now_ms()) {}
            ws.apply_events(
                &id,
                vec![tool("w", "gh run watch 45000000001 -R acme/web")],
                cx,
            )
        });
        let_watchers_look(cx);
        let card = cards(&trek, cx, &id).remove(0).1;
        assert_eq!(card.title, "Release", "{card:?}");
        assert_eq!(card.phase, Phase::Passed);
    });
}

/// Until GitHub has named a run nothing shows for it, here or on a phone, whose items keep their
/// places; then its card does, on both.
#[test]
fn a_run_shows_once_it_has_a_name() {
    run(async |cx| {
        let trek = open(cx);
        let gh = FakeGh::new("nameless");
        gh.run(45000000002, "success");
        gh.offline();
        let id = trek.quiet_thread(cx);
        let path = gh.path();
        trek.update(cx, |ws, cx| {
            ws.start_test_remote();
            ws.pr_checks.set_gh_path(Some(path));
            ws.apply_events(
                &id,
                vec![
                    tool("w", "gh run watch 45000000002 -R acme/web"),
                    finished("w", ""),
                    AgentEvent::TextDelta("Watching it.".into()),
                ],
                cx,
            )
        });
        let_watchers_look(cx);
        assert!(gh.calls("run view") > 0, "it was asked about");
        assert_eq!(cards(&trek, cx, &id).len(), 1);
        assert!(!shows_a_card(&trek, cx, &id));
        let before = on_the_phone(&trek, cx, &id).await;
        let at = trek.read(cx, |ws, _| {
            let items = &ws.live[&id].items;
            assert_eq!(before.len(), items.len(), "{before:?}");
            items
                .iter()
                .position(|i| matches!(i, Item::Tool { id, .. } if id.starts_with("trek-pr:")))
                .unwrap()
        });
        assert!(
            matches!(&before[at].1, trek_remote::ItemBody::Changes { files, .. } if files.is_empty()),
            "{before:?}"
        );

        // GitHub is reached again.
        std::fs::remove_file(gh.dir.join("offline")).unwrap();
        trek.update(cx, |ws, cx| {
            let path = ws.pr_checks.gh_path();
            ws.pr_checks = Default::default();
            ws.pr_checks.set_gh_path(path);
            cx.notify();
        });
        let_watchers_look(cx);
        let_watchers_look(cx);
        assert!(shows_a_card(&trek, cx, &id));
        let after = on_the_phone(&trek, cx, &id).await;
        assert_eq!(after[at].0, before[at].0, "the same item");
        assert!(
            matches!(&after[at].1, trek_remote::ItemBody::Card { card } if card.title == "Release"),
            "{after:?}"
        );
    });
}

/// Looks at runs, as an agent makes them in passing, leave no card, and an old card where it is.
#[test]
fn a_look_at_a_run_makes_no_card() {
    run(async |cx| {
        let trek = open(cx);
        let gh = FakeGh::new("looks");
        gh.run(45000000003, "cancelled");
        let id = trek.quiet_thread(cx);
        let path = gh.path();
        trek.update(cx, |ws, cx| {
            ws.pr_checks.set_gh_path(Some(path));
            ws.apply_events(
                &id,
                vec![
                    tool("a", "gh run cancel 45000000003 -R acme/web; gh api repos/acme/web/actions/runs/45000000004/jobs --jq '.jobs[]|.name'; gh run view 45000000003 -R acme/web --json name,status,conclusion --jq '[.name,.status]|@tsv'; cd ~/web; grep -n timeout ci.yml"),
                    tool("b", "gh run list --json databaseId --jq '.[].databaseId' | while IFS= read -r id; do gh run view $id; done; gh run view 45000000005"),
                ],
                cx,
            )
        });
        let_watchers_look(cx);
        assert_eq!(cards(&trek, cx, &id), []);
        assert_eq!(gh.calls("run view"), 0);

        // Followed, it has one; looked at again there, it stays; from far on, it isn't brought down.
        let far: Vec<AgentEvent> = (0..20)
            .flat_map(|n| {
                let n = format!("ls{n}");
                [tool(&n, "ls"), finished(&n, "")]
            })
            .collect();
        trek.update(cx, |ws, cx| {
            ws.apply_events(&id, vec![tool("c", "gh run watch 45000000003")], cx)
        });
        let_watchers_look(cx);
        assert!(shows_a_card(&trek, cx, &id));
        let place = |cx: &gpui_kit::TestAppContext| {
            trek.read(cx, |ws, _| {
                ws.live[&id]
                    .items
                    .iter()
                    .position(|i| matches!(i, Item::Tool { id, .. } if id.starts_with("trek-pr:")))
            })
        };
        let at = place(cx);
        trek.update(cx, |ws, cx| {
            ws.apply_events(&id, far, cx);
            ws.apply_events(&id, vec![tool("d", "gh run view 45000000003")], cx);
        });
        assert_eq!(place(cx), at);
        assert_eq!(cards(&trek, cx, &id).len(), 1);
    });
}

/// A blank card an earlier Trek saved draws nothing when its thread is read in again.
#[test]
fn a_blank_card_saved_earlier_draws_nothing() {
    use trek_app::workspace::{Route, SettingsPage};
    run(async |cx| {
        let trek = open(cx);
        let gh = FakeGh::new("saved-blank");
        gh.offline();
        let id = trek.quiet_thread(cx);
        let path = gh.path();
        let blank = Card {
            kind: Kind::Run,
            number: Some(45000000006),
            phase: Phase::Checking,
            step: "Looking at the run".into(),
            repo: Some("acme/web".into()),
            ..Default::default()
        };
        trek.update(cx, |ws, cx| {
            ws.pr_checks.set_gh_path(Some(path));
            ws.live.get_mut(&id).unwrap().items.push(Item::Tool {
                id: pr_card::row_id("run-45000000006"),
                title: "Workflow run".into(),
                detail: serde_json::to_string(&blank).unwrap(),
                output: String::new(),
                status: trek_core::store::ToolStatus::Done,
            });
            ws.apply_events(&id, vec![tool("ls", "ls -la"), finished("ls", "")], cx)
        });
        beat(cx).await;
        trek.update(cx, |ws, cx| {
            ws.navigate(Route::Settings(SettingsPage::General), cx);
            ws.live.remove(&id);
            ws.navigate(Route::Thread(id.clone()), cx);
        });
        settle(cx).await;
        let_watchers_look(cx);
        assert_eq!(cards(&trek, cx, &id).len(), 1, "it was saved");
        assert!(!shows_a_card(&trek, cx, &id));
    });
}

/// With much of the hour's count used, a card followed closely is asked about less often, and a
/// command about it still gets its look at once.
#[test]
fn a_followed_card_is_asked_about_less_often_as_the_hours_looks_run_down() {
    run(async |cx| {
        let trek = open(cx);
        let gh = FakeGh::new("spread");
        gh.run(45000000007, "");
        let view = std::fs::read_to_string(gh.dir.join("run.json")).unwrap();
        let view = view.replace("completed", "in_progress");
        std::fs::write(gh.dir.join("run.json"), view).unwrap();
        let id = trek.quiet_thread(cx);
        let path = gh.path();
        let watch = |call: &str| tool(call, "gh run watch 45000000007");
        trek.update(cx, |ws, cx| {
            ws.pr_checks.set_gh_path(Some(path));
            ws.apply_events(&id, vec![watch("w")], cx)
        });
        let a_minute = |cx: &mut gpui_kit::TestAppContext| {
            let before = gh.calls("run view");
            for _ in 0..60 {
                cx.executor()
                    .advance_clock(std::time::Duration::from_secs(1));
                cx.run_until_parked();
            }
            gh.calls("run view") - before
        };
        let often = a_minute(cx);
        assert!(often >= 10, "{often}");
        trek.update(cx, |ws, _| {
            for _ in 0..350 {
                ws.pr_checks.take_poll(trek_core::store::now_ms());
            }
        });
        a_minute(cx);
        let seldom = a_minute(cx);
        assert!((1..=3).contains(&seldom), "{seldom} looks in a minute");
        let before = gh.calls("run view");
        trek.update(cx, |ws, cx| ws.apply_events(&id, vec![watch("w2")], cx));
        for _ in 0..5 {
            cx.executor()
                .advance_clock(std::time::Duration::from_secs(1));
            cx.run_until_parked();
        }
        assert_eq!(gh.calls("run view"), before + 1);
    });
}
