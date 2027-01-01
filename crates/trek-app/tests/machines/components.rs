//! What a thread on another machine shows is what the same thread shows at home: its cards and
//! their buttons, the files a turn changed, pictures, a Paper card, links to other threads. The
//! machine's files are asked of it, never looked for here, and an older Trek there leaves what it
//! can't send out quietly.

use super::*;
use trek_app::machines::media::{self, Key, Shown, What};
use trek_app::machines::parts::Attached;
use trek_app::workspace::WorkspaceEvent;
use trek_core::store::ToolStatus;

fn item(id: &str, body: tr::ItemBody) -> tr::Item {
    tr::Item {
        id: id.into(),
        seq: 1,
        at: Some(10),
        body,
    }
}

fn answer(id: &str, text: &str) -> tr::Item {
    item(
        id,
        tr::ItemBody::Assistant {
            text: text.into(),
            streaming: false,
        },
    )
}

/// A message with `images` pictures.
fn message(id: &str, text: &str, images: u32) -> tr::Item {
    item(
        id,
        tr::ItemBody::User {
            text: text.into(),
            images,
            aside: false,
            videos: vec![],
            image_paths: vec![],
            from: None,
        },
    )
}

/// A pull request card as a machine sends it, ready to merge.
fn ready(actions: Vec<tr::CardActionKind>) -> tr::RemoteCard {
    tr::RemoteCard {
        key: "7".into(),
        kind: tr::CardKind::Pr,
        phase: tr::CardPhase::Ready,
        title: "Count the birds".into(),
        number: Some(7),
        url: Some("https://github.com/o/r/pull/7".into()),
        head: "birds".into(),
        base: "main".into(),
        checks: vec![tr::CardCheck {
            name: "linux".into(),
            state: tr::CardCheckState::Pass,
            ..Default::default()
        }],
        actions,
        ..Default::default()
    }
}

fn card(id: &str, card: tr::RemoteCard) -> tr::Item {
    item(id, tr::ItemBody::Card { card })
}

/// A JPEG `w` by `h`, as a machine sends a picture.
fn jpeg(w: u32, h: u32) -> String {
    let mut bytes = vec![];
    image::RgbImage::from_pixel(w, h, image::Rgb([20, 120, 220]))
        .write_to(
            &mut std::io::Cursor::new(&mut bytes),
            image::ImageFormat::Jpeg,
        )
        .unwrap();
    tr::base64(&bytes)
}

/// `path`'s picture, or `req`'s, as a machine answers `media`.
fn picture_of(req: tr::MediaRequest, bytes_b64: String) -> tr::Media {
    tr::Media {
        thread_id: req.thread_id,
        path: req.path,
        mime: "image/jpeg".into(),
        offset: 0,
        total: bytes_b64.len() as u64 / 4 * 3,
        bytes_b64,
        width: Some(8),
        height: Some(6),
        cut: false,
    }
}

fn key(thread: &str, item: &str, what: What) -> Key {
    Key {
        thread: thread.into(),
        item: item.into(),
        what,
    }
}

/// Wait until what `key` names has come, or is said not to.
async fn settled_media(trek: &Trek, cx: &mut TestAppContext, key: &Key) -> Shown {
    let started = std::time::Instant::now();
    loop {
        trek.render(cx);
        match cx.read(|cx| media::peek(key, cx)) {
            Some(Shown::Loading { .. }) | None => {}
            Some(shown) => return shown,
        }
        assert!(started.elapsed() < REAL_TIME_LIMIT, "{key:?} never came");
        cx.background_executor
            .timer(Duration::from_millis(20))
            .await;
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// A scripted machine's thread of `items` open here, `answer` asked everything but its opening.
async fn open_items(
    trek: &Trek,
    cx: &mut TestAppContext,
    features: &[&str],
    items: Vec<tr::Item>,
    mut answer: impl FnMut(tr::HostRequest) + Send + 'static,
) -> (String, tr::RemoteHandle) {
    let (link, machine) = scripted_with("Machine C", features, move |req, _| match req {
        tr::HostRequest::Transcript { reply, .. } => {
            let _ = reply.send(Ok(tr::Transcript {
                seq: items.len() as u64,
                items: items.clone(),
                base: 0,
                more: false,
            }));
        }
        tr::HostRequest::MarkSeen { reply, .. } => {
            let _ = reply.send(Ok(()));
        }
        req => answer(req),
    });
    pair_scripted(trek, cx, "machine-c", link).await;
    let id = open_scripted_thread(trek, cx, &machine, "machine-c", "t-1").await;
    (id, machine)
}

#[test]
fn every_item_a_machine_sends_becomes_the_row_the_same_thing_has_here() {
    let from = machines::Source {
        says_cut: true,
        host: "h",
        sent: &[],
        pictures: true,
    };
    let run = tr::ItemBody::Tool {
        call_id: "call-1".into(),
        tool: tr::ToolKind::Edit,
        title: "Edit".into(),
        detail: "src/a.rs".into(),
        status: tr::ToolStatus::Done,
        output: String::new(),
        added: Some(4),
        removed: None,
        watch: None,
        sub_agent: None,
        interrupted: false,
        output_len: None,
    };
    // A call whose id says it is a card of Trek's: a card comes as an item of its own.
    let mut posing = run.clone();
    if let tr::ItemBody::Tool { call_id, .. } = &mut posing {
        *call_id = trek_app::pr_card::row_id("9");
    }
    // One whose item id does too.
    let mut posing_twice = item(&trek_app::pr_card::row_id("10"), posing.clone());
    if let tr::ItemBody::Tool { call_id, .. } = &mut posing_twice.body {
        call_id.clear();
    }
    let twice = posing_twice.id.clone();
    let mut unsafe_card = ready(vec![tr::CardActionKind::Merge]);
    unsafe_card.key = "8".into();
    unsafe_card.url = Some("javascript:alert(1)".into());
    let mut newer = ready(vec![]);
    newer.phase = tr::CardPhase::Other;
    let items = vec![
        message("i0", "look", 2),
        item("i1", run),
        item("i2", posing),
        posing_twice,
        card("i3", ready(vec![tr::CardActionKind::Merge])),
        card("i4", unsafe_card),
        card("i5", newer.clone()),
        item(
            "i6",
            tr::ItemBody::Notice {
                text: "Drew in Paper".into(),
                paper: Some(tr::PaperShown {
                    file_id: Some("../x?y".into()),
                    file: "Landing".into(),
                    frames: vec![tr::PaperFrame {
                        id: "f".into(),
                        name: "Hero".into(),
                        width: 100,
                        height: 50,
                        shot: Some("/there/hero.png".into()),
                    }],
                    ..Default::default()
                }),
            },
        ),
        item(
            "i7",
            tr::ItemBody::ThreadLink {
                link: tr::ThreadLinkKind::Started,
                thread_id: "t-2".into(),
                title: "The other one".into(),
                agent: None,
                state: None,
                interrupted: false,
                open: true,
            },
        ),
        item(
            "i8",
            tr::ItemBody::TurnEnd {
                took_secs: 3,
                verified: Some(tr::TurnVerified {
                    passed: true,
                    commands: vec!["check".into()],
                }),
            },
        ),
        item(
            "c8",
            tr::ItemBody::Changes {
                files: vec![tr::ChangedFile {
                    path: "src/a.rs".into(),
                    status: tr::FileStatus::Modified,
                    from: None,
                    added: 4,
                    removed: 1,
                    binary: false,
                }],
                added: 4,
                removed: 1,
            },
        ),
    ];
    let mapped = machines::map_items(&items, from);
    let row = |id: &str| {
        mapped
            .rows
            .iter()
            .find(|(i, _)| i == id)
            .map(|(_, item)| item)
            .unwrap()
    };
    assert_eq!(mapped.rows.len(), 10, "the changes are the turn end's");
    assert!(matches!(row("i0"), Item::User { text, .. } if text == "look"));
    assert_eq!(
        mapped.parts.messages["i0"].pictures,
        [Attached::There("0".into()), Attached::There("1".into())]
    );
    assert_eq!(mapped.parts.lines["call-1"], (4, 0));
    assert!(matches!(row("i2"), Item::Tool { id, .. } if id == "i2"));

    assert!(
        matches!(row(&twice), Item::Tool { id, .. } if trek_app::pr_card::of_row(id).is_none()),
        "neither id makes it a card"
    );

    let shown = |id: &str| match row(id) {
        Item::Tool { id, detail, .. } => trek_app::pr_card::read(id, detail),
        _ => None,
    };
    let pr = shown("i3").expect("a pull request card");
    assert_eq!((pr.number, pr.head.as_str()), (Some(7), "birds"));
    assert_eq!(pr.phase, trek_app::pr_card::Phase::Ready);
    assert_eq!(pr.url.as_deref(), Some("https://github.com/o/r/pull/7"));
    assert!(
        pr.repo_dir.is_empty(),
        "nothing of it runs in a folder here"
    );
    assert_eq!(
        mapped.parts.actions[&trek_app::pr_card::row_id("7")],
        [tr::CardActionKind::Merge]
    );
    assert_eq!(shown("i4").expect("a card").url, None, "not a web address");
    assert!(
        matches!(row("i5"), Item::Notice { text } if *text == newer.summary()),
        "a card this Trek doesn't know is its one line"
    );

    let Item::Tool { id, detail, .. } = row("i6") else {
        panic!("a Paper card");
    };
    let paper = trek_app::paper_card::read(id, detail).expect("a Paper card");
    assert_eq!(paper.file, "Landing");
    assert_eq!(paper.file_id, None, "an id that isn't one opens nothing");
    assert_eq!(paper.frames[0].shot.as_deref(), Some("/there/hero.png"));

    let Item::Tool { id, detail, .. } = row("i7") else {
        panic!("a link");
    };
    assert!(trek_core::lineage::of_row(id).is_some());
    assert!(
        detail.contains(&local_id("h", "t-2")) || id.contains(&local_id("h", "t-2")),
        "it opens the machine's thread: {id} {detail}"
    );
    assert!(mapped.parts.verified["i8"].passed);
    let changes = &mapped.parts.changes["i8"];
    assert_eq!(changes.totals(), (4, 1));
    assert_eq!(changes.files[0].path, "src/a.rs");
}

/// The same thread, at home and read from another machine (machine B is this very workspace):
/// each of its parts draws in both, and the pictures here are copies asked of B.
#[test]
fn a_thread_on_another_machine_draws_the_components_it_draws_at_home() {
    run(async |cx| {
        let trek = open(cx);
        let link = serve_as_machine_b(&trek, cx);
        pair(&trek, cx, link).await;
        let dir = attachments_dir("components");
        let sent = dir.join("sent.png");
        png_at(&sent);
        let shot = trek.project.join("shot.png");
        png_at(&shot);
        let pr = trek_app::pr_card::Card {
            title: "Count the birds".into(),
            number: Some(7),
            url: Some("https://github.com/o/r/pull/7".into()),
            head: "birds".into(),
            base: "main".into(),
            phase: trek_app::pr_card::Phase::Merged,
            created_ms: 5,
            ..Default::default()
        };
        let theirs = trek.quiet_thread(cx);
        trek.update(cx, |ws, cx| {
            let items = vec![
                Item::User {
                    text: "what is this?".into(),
                    images: vec![sent.display().to_string()],
                    at: Some(1),
                    resume: None,
                    aside: false,
                },
                Item::Tool {
                    id: trek_app::pr_card::row_id("7"),
                    title: "Pull request".into(),
                    detail: serde_json::to_string(&pr).unwrap(),
                    output: String::new(),
                    status: ToolStatus::Done,
                },
                Item::Assistant {
                    text: "Here it is:\n\n![the shot](shot.png)\n\nand `shot.png` again.".into(),
                },
                Item::TurnEnd {
                    at: 9,
                    took_secs: 2,
                },
            ];
            common::store_items(&ws.store, &theirs, items);
            ws.live.remove(&theirs);
            ws.navigate(Route::Draft { project: None }, cx);
        });
        let id = local_id("machine-b", &theirs);
        trek.wait(cx, "its row here", |ws| ws.thread(&id).is_some())
            .await;
        let mut kinds = vec![];
        for thread in [&theirs, &id] {
            trek.update(cx, |ws, cx| {
                ws.navigate(Route::Thread(thread.to_string()), cx)
            });
            trek.wait(cx, "its transcript", |ws| {
                ws.live
                    .get(thread)
                    .is_some_and(|l| l.loaded && l.items.len() == 4)
            })
            .await;
            trek.render(cx);
            for (part, at) in [("user-img", 0usize), ("pr-card", 1), ("answer-text", 2)] {
                assert!(trek.visible(cx, (part, at)), "{part} in {thread}");
            }
            kinds.push(trek.rows(cx));
        }
        assert_eq!(kinds[0], kinds[1], "the same rows, at home and from away");

        let attached = key(&id, "i0", What::Attached(0));
        let Shown::Ready(copy) = settled_media(&trek, cx, &attached).await else {
            panic!("the message's picture");
        };
        assert!(copy.starts_with(trek_core::paths::cache_dir()), "{copy:?}");
        let linked = key(&id, "i2", What::Picture("shot.png".into()));
        let Shown::Ready(copy) = settled_media(&trek, cx, &linked).await else {
            panic!("the answer's picture");
        };
        trek.render(cx);
        let drawn = gpui_kit::SharedString::from(format!("md-image-{}", copy.display()));
        assert!(trek.visible(cx, drawn), "the answer's picture is drawn");

        // The message's opens whole.
        trek.click(cx, ("user-img", 0usize));
        trek.render(cx);
        assert!(trek.visible(cx, "preview-image"));
        let _ = std::fs::remove_dir_all(&dir);
    });
}

#[test]
fn a_cards_buttons_are_pressed_on_the_machine_it_is_on() {
    run(async |cx| {
        let trek = open(cx);
        let pressed: Arc<Mutex<Vec<tr::CardActionRequest>>> = Default::default();
        let took = pressed.clone();
        let items = vec![card("i0", ready(vec![tr::CardActionKind::Merge]))];
        let (id, _c) = open_items(&trek, cx, tr::feature::ALL, items, move |req| {
            if let tr::HostRequest::CardAction { req, reply } = req {
                took.lock().unwrap().push(req);
                let _ = reply.send(Ok(()));
            }
        })
        .await;
        assert!(trek.visible(cx, ("pr-card", 0usize)));
        trek.click(cx, ("pr-merge", 0usize));
        trek.wait(cx, "the machine asked to merge", |_| {
            !pressed.lock().unwrap().is_empty()
        })
        .await;
        let asked = pressed.lock().unwrap()[0].clone();
        assert_eq!(
            (asked.thread_id.as_str(), asked.key.as_str(), asked.action),
            ("t-1", "7", tr::CardActionKind::Merge)
        );
        // Only what the card offers.
        let row = trek_app::pr_card::row_id("7");
        assert!(trek.read(cx, |ws, _| {
            ws.machine_card_offers(&id, &row, tr::CardActionKind::Merge)
                && !ws.machine_card_offers(&id, &row, tr::CardActionKind::Rerun)
        }));
    });
}

#[test]
fn an_older_trek_leaves_out_what_it_cant_send() {
    run(async |cx| {
        let trek = open(cx);
        let asked: Arc<Mutex<Vec<String>>> = Default::default();
        let heard = asked.clone();
        let items = vec![
            message("i0", "look", 1),
            card("i1", ready(vec![tr::CardActionKind::Merge])),
            answer("i2", "![the shot](out/shot.png)"),
        ];
        let (id, _c) = open_items(&trek, cx, &[], items, move |req| {
            if matches!(
                req,
                tr::HostRequest::Media { .. }
                    | tr::HostRequest::Attachment { .. }
                    | tr::HostRequest::CardAction { .. }
            ) {
                heard.lock().unwrap().push(format!("{req:?}"));
            }
        })
        .await;
        assert_eq!(
            trek.read(cx, |ws, _| typed_in(ws, &id)),
            ["look"],
            "its text is what was typed"
        );
        assert_eq!(
            trek.read(cx, |ws, _| ws.live[&id].machine.messages["i0"]
                .counted("look")
                .into_owned()),
            "look\n\n(1 image)",
            "a picture it can't send is said in words"
        );
        assert!(trek.visible(cx, ("pr-card", 1usize)));
        assert!(
            !trek.visible(cx, ("pr-merge", 1usize)),
            "a button it wouldn't take isn't there"
        );
        // The answer says why its picture isn't.
        assert!(trek.visible(
            cx,
            gpui_kit::SharedString::from("md-image-there-out/shot.png")
        ));
        assert_eq!(*asked.lock().unwrap(), Vec::<String>::new());
    });
}

#[test]
fn a_picture_that_didnt_come_is_asked_for_again_and_a_bad_one_isnt_drawn() {
    run(async |cx| {
        let trek = open(cx);
        let tries = Arc::new(Mutex::new(0));
        let count = tries.clone();
        let items = vec![
            message("i0", "look", 1),
            answer("i1", "![not one](bad.png)"),
        ];
        let (id, c) = open_items(&trek, cx, tr::feature::ALL, items, move |req| match req {
            tr::HostRequest::TurnAction { reply, .. } => {
                let _ = reply.send(Ok(tr::TurnActionDone::default()));
            }
            tr::HostRequest::Attachment { req, reply } => {
                let mut tries = count.lock().unwrap();
                *tries += 1;
                let _ = reply.send(match *tries {
                    1 => Err(tr::HostError::other("The disk is busy")),
                    _ => Ok(tr::Attachment {
                        thread_id: req.thread_id,
                        item_id: req.item_id,
                        index: req.index,
                        mime: "image/jpeg".into(),
                        data: jpeg(8, 6),
                        width: 8,
                        height: 6,
                        cut: false,
                    }),
                });
            }
            tr::HostRequest::Media { req, reply } => {
                let script = tr::base64(b"<script>alert(1)</script>");
                let _ = reply.send(Ok(picture_of(req, script)));
            }
            _ => {}
        })
        .await;
        let attached = key(&id, "i0", What::Attached(0));
        assert!(matches!(
            settled_media(&trek, cx, &attached).await,
            Shown::Failed(why) if why == "The disk is busy"
        ));
        trek.render(cx);
        trek.click(cx, ("user-img", 0usize));
        assert!(matches!(
            settled_media(&trek, cx, &attached).await,
            Shown::Ready(_)
        ));
        assert_eq!(*tries.lock().unwrap(), 2);
        let bad = key(&id, "i1", What::Picture("bad.png".into()));
        assert!(matches!(
            settled_media(&trek, cx, &bad).await,
            Shown::Failed(_)
        ));

        // Rewound to before the message: it comes back into the composer with its picture.
        let back: Arc<Mutex<Vec<std::path::PathBuf>>> = Default::default();
        let got = back.clone();
        let _sub = trek.update(cx, |ws, cx| {
            let sub = cx.subscribe_self(move |_, e: &WorkspaceEvent, _| {
                if let WorkspaceEvent::ComposeIn { images, .. } = e {
                    got.lock().unwrap().extend(images.clone());
                }
            });
            ws.machine_take_back(&id, "i0", false, false, Scope::Main, cx);
            sub
        });
        trek.wait(cx, "the message back in the composer", |_| {
            !back.lock().unwrap().is_empty()
        })
        .await;
        // The thread as it is now comes, and its items' ids may name others: what they showed is
        // asked for again, and the composer's picture stays.
        c.push(tr::HostEvent::TranscriptReset("t-1".into()));
        let started = std::time::Instant::now();
        while *tries.lock().unwrap() < 3 {
            assert!(started.elapsed() < REAL_TIME_LIMIT, "never asked again");
            trek.render(cx);
            cx.background_executor
                .timer(Duration::from_millis(20))
                .await;
            std::thread::sleep(Duration::from_millis(5));
        }
        let kept = back.lock().unwrap().clone();
        assert_eq!(kept.len(), 1);
        assert!(kept[0].is_file(), "{kept:?}");
        assert!(!kept[0].starts_with(trek_core::paths::cache_dir()));
    });
}

/// A Paper card's frame that failed says so and is asked for again at a click, and a message
/// edited there to another picture shows that one.
#[test]
fn a_frame_is_asked_for_again_and_an_edited_message_shows_its_new_picture() {
    run(async |cx| {
        let trek = open(cx);
        let asked = Arc::new(Mutex::new((0, 0)));
        let count = asked.clone();
        let paper = tr::ItemBody::Notice {
            text: "Drew in Paper".into(),
            paper: Some(tr::PaperShown {
                file: "Landing".into(),
                frames: vec![tr::PaperFrame {
                    id: "f".into(),
                    name: "Hero".into(),
                    width: 100,
                    height: 50,
                    shot: Some("/there/hero.png".into()),
                }],
                ..Default::default()
            }),
        };
        let items = vec![message("i0", "look", 1), item("i1", paper)];
        let (id, c) = open_items(&trek, cx, tr::feature::ALL, items, move |req| match req {
            tr::HostRequest::Attachment { req, reply } => {
                count.lock().unwrap().0 += 1;
                let _ = reply.send(Ok(tr::Attachment {
                    thread_id: req.thread_id,
                    item_id: req.item_id,
                    index: req.index,
                    mime: "image/jpeg".into(),
                    data: jpeg(8, 6),
                    width: 8,
                    height: 6,
                    cut: false,
                }));
            }
            tr::HostRequest::Media { req, reply } => {
                let mut asked = count.lock().unwrap();
                asked.1 += 1;
                let _ = reply.send(match asked.1 {
                    1 => Err(tr::HostError::other("The disk is busy")),
                    _ => Ok(picture_of(req, jpeg(8, 6))),
                });
            }
            _ => {}
        })
        .await;
        let frame = key(&id, "i1", What::Picture("/there/hero.png".into()));
        assert!(matches!(
            settled_media(&trek, cx, &frame).await,
            Shown::Failed(_)
        ));
        trek.render(cx);
        trek.click(cx, gpui_kit::SharedString::from("paper-frame-1-0"));
        assert!(matches!(
            settled_media(&trek, cx, &frame).await,
            Shown::Ready(_)
        ));

        let attached = key(&id, "i0", What::Attached(0));
        assert!(matches!(
            settled_media(&trek, cx, &attached).await,
            Shown::Ready(_)
        ));
        let mut edited = message("i0", "look", 1);
        if let tr::ItemBody::User { image_paths, .. } = &mut edited.body {
            image_paths.push("/there/another.png".into());
        }
        c.push(tr::HostEvent::Item {
            thread_id: "t-1".into(),
            item: edited,
        });
        let started = std::time::Instant::now();
        while asked.lock().unwrap().0 < 2 {
            assert!(started.elapsed() < REAL_TIME_LIMIT, "never asked again");
            trek.render(cx);
            cx.background_executor
                .timer(Duration::from_millis(20))
                .await;
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(asked.lock().unwrap().1, 2, "the frame's is kept");
    });
}

/// A machine's thread names files this computer has at the same paths. None is drawn, played or
/// opened from here: each is asked of the machine, which has none.
#[test]
fn a_path_of_the_other_machines_is_never_this_disks() {
    run(async |cx| {
        let trek = open(cx);
        let dir = attachments_dir("hostile");
        let png = dir.join("private.png");
        png_at(&png);
        let mov = dir.join("private.mov");
        std::fs::write(&mov, movie_bytes(2_000)).unwrap();
        let note = dir.join("private.txt");
        std::fs::write(&note, "mine").unwrap();
        let (p, m, n) = (
            png.display().to_string(),
            mov.display().to_string(),
            note.display().to_string(),
        );
        let slashed = |s: &str| s.replace('\\', "/");
        let text = format!(
            "![mine]({})\n\n[clip]({})\n\n[a video](evil.webloc#page=1.mp4)\n\n`{p}` and [notes](file://{})",
            slashed(&p),
            slashed(&m),
            slashed(&n)
        );
        let mut asks = message("i0", &format!("watch this @{m}"), 0);
        if let tr::ItemBody::User { videos, .. } = &mut asks.body {
            videos.push(m.clone());
            // Its copy would open in the default app, which isn't a player.
            videos.push("/there/evil.webloc".into());
        }
        let asked: Arc<Mutex<Vec<String>>> = Default::default();
        let heard = asked.clone();
        let items = vec![asks, answer("i1", &text)];
        let (id, _c) = open_items(&trek, cx, tr::feature::ALL, items, move |req| {
            if let tr::HostRequest::Media { req, reply } = req {
                heard.lock().unwrap().push(req.path);
                let _ = reply.send(Err(tr::HostError::not_found("Not part of this thread")));
            }
        })
        .await;
        let picture = key(&id, "i1", What::Picture(slashed(&p)));
        let shown = settled_media(&trek, cx, &picture).await;
        assert!(
            matches!(&shown, Shown::Failed(why) if *why == "Not found on Machine C"),
            "{shown:?}"
        );
        // Kept as it was said, so it's read in whichever language Trek is in by then.
        let Shown::Failed(why) = shown else {
            unreachable!()
        };
        trek_i18n::test::preview(true);
        trek_i18n::apply(Some("it"));
        let there = why.shown().into_owned();
        trek_i18n::set(trek_i18n::english());
        trek_i18n::test::preview(false);
        assert_eq!(there, "Non trovato su Machine C");
        for (item, path) in [("i0", m.clone()), ("i1", slashed(&m))] {
            let clip = key(&id, item, What::File(path));
            assert!(matches!(
                settled_media(&trek, cx, &clip).await,
                Shown::Failed(_)
            ));
        }
        trek.render(cx);
        let own = gpui_kit::SharedString::from(format!("md-image-{}", slashed(&p)));
        assert!(!trek.visible(cx, own), "this computer's file is not drawn");
        let instead = gpui_kit::SharedString::from(format!("md-image-there-{}", slashed(&p)));
        assert!(trek.visible(cx, instead));
        let asked = asked.lock().unwrap();
        assert!(asked.contains(&slashed(&p)));
        assert!(
            !asked.iter().any(|path| path.contains("evil")),
            "what isn't a video isn't fetched as one: {asked:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    });
}

#[test]
fn a_failing_pull_request_on_a_machine_offers_send_to_agent_here() {
    run(async |cx| {
        let trek = open(cx);
        let done: Arc<Mutex<Vec<tr::ThreadAction>>> = Default::default();
        let took = done.clone();
        let items = vec![message("i0", "open one", 0)];
        let (id, machine) = open_items(&trek, cx, tr::feature::ALL, items, move |req| {
            if let tr::HostRequest::ThreadAction { req, reply } = req {
                took.lock().unwrap().push(req.action);
                let _ = reply.send(Ok(()));
            }
        })
        .await;
        assert!(!trek.visible(cx, "checks-bar"));
        machine.push(tr::HostEvent::Thread(tr::ThreadSummary {
            id: "t-1".into(),
            title: "A thread there".into(),
            checks: Some(tr::FailingChecks {
                url: "https://github.com/o/r/pull/7".into(),
                number: Some(7),
                failing: vec!["clippy".into()],
                bar: true,
                ..Default::default()
            }),
            ..Default::default()
        }));
        trek.wait(cx, "the bar", |ws| ws.pr_checks_bar_up(&id))
            .await;
        trek.render(cx);
        assert!(trek.visible(cx, "checks-bar"));
        trek.click(cx, "checks-send");
        trek.wait(cx, "the machine asked to send it", |_| {
            !done.lock().unwrap().is_empty()
        })
        .await;
        assert_eq!(*done.lock().unwrap(), [tr::ThreadAction::SendFailedChecks]);
    });
}
