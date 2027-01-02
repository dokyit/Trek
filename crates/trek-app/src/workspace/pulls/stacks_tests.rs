use super::*;

/// An open pull request nothing stands in the way of, by the user.
fn pull(number: u64, head: &str, base: &str) -> Pull {
    Pull {
        number,
        head: head.into(),
        base: base.into(),
        at: number as i64,
        mergeable: Mergeable::Yes,
        clean: true,
        author: Some("me".into()),
        checks: Some(Checks {
            passed: 3,
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn list(open: Vec<Pull>) -> Pulls {
    Pulls {
        default_branch: "main".into(),
        open_count: open.len() as u32,
        open,
        closed_whole: true,
        ..Default::default()
    }
}

fn told(pulls: &Pulls) -> Vec<Vec<(u64, PullState, bool, Option<u64>)>> {
    let mut groups = groups(pulls, Some("me"), &|_| false);
    groups.sort_by_key(|g| g.rows[0].number);
    let row = |r: &Placed| (r.number, r.state, r.needs_you, r.after);
    (groups.iter())
        .map(|g| g.rows.iter().map(row).collect())
        .collect()
}

use PullState::*;

#[test]
fn a_stack_is_in_the_order_it_merges_and_only_its_first_is_ready() {
    // Two stand on the second.
    let pulls = list(vec![
        pull(4, "d", "b"),
        pull(3, "c", "b"),
        pull(1, "a", "main"),
        pull(2, "b", "a"),
        pull(9, "z", "main"),
    ]);
    assert_eq!(
        told(&pulls),
        [
            vec![
                (1, Ready, true, None),
                (2, After, false, Some(1)),
                (3, After, false, Some(2)),
                (4, After, false, Some(2)),
            ],
            vec![(9, Ready, true, None)],
        ]
    );
}

#[test]
fn branches_that_go_round_in_a_circle_are_no_stack_and_not_ready() {
    let pulls = list(vec![
        pull(1, "a", "b"),
        pull(2, "b", "a"),
        pull(3, "c", "b"),
        pull(4, "d", "d"),
    ]);
    let told = told(&pulls);
    assert_eq!(told.iter().map(Vec::len).sum::<usize>(), 4, "{told:?}");
    assert_eq!(told[0], [(1, Open, false, None)]);
    assert_eq!(
        told[1],
        [(2, Open, false, None), (3, After, false, Some(2))]
    );
}

#[test]
fn a_base_that_is_merged_says_so_and_one_that_was_not_given_is_not_guessed() {
    let mut pulls = list(vec![pull(2, "b", "a")]);
    pulls.closed = vec![Pull {
        merged: true,
        ..pull(1, "a", "main")
    }];
    assert_eq!(told(&pulls), [[(2, BaseMerged, false, Some(1))]]);
    // Closed without a merge: it's only a branch.
    pulls.closed[0].merged = false;
    assert_eq!(told(&pulls), [[(2, Ready, true, None)]]);
    // More are open than were given, and the one it stands on may be one of them.
    pulls.open_count = 80;
    assert_eq!(told(&pulls), [[(2, Open, false, None)]]);
    pulls.open.push(pull(3, "c", "main"));
    assert_eq!(told(&pulls)[1], [(3, Ready, true, None)]);
}

#[test]
fn one_on_a_branch_whose_own_pull_request_may_be_long_over_is_not_ready() {
    let mut pulls = list(vec![pull(2, "b", "a"), pull(3, "c", "main")]);
    assert_eq!(told(&pulls)[0], [(2, Ready, true, None)]);
    // There are more closed ones than were given: the one from `a` may be merged.
    pulls.closed_whole = false;
    assert_eq!(told(&pulls)[0], [(2, Open, false, None)]);
    assert_eq!(told(&pulls)[1], [(3, Ready, true, None)]);
}

#[test]
fn a_fork_s_branch_is_not_the_repository_s_own() {
    let fork = Pull {
        fork: true,
        ..pull(1, "a", "main")
    };
    let pulls = list(vec![fork, pull(2, "b", "a")]);
    assert_eq!(told(&pulls).len(), 2);
}

#[test]
fn of_two_from_one_branch_the_one_into_the_main_branch_is_stood_on() {
    let pulls = list(vec![
        pull(1, "a", "release/2"),
        pull(2, "a", "main"),
        pull(3, "b", "a"),
    ]);
    assert_eq!(
        told(&pulls)[1],
        [(2, Ready, true, None), (3, After, false, Some(2))]
    );
}

#[test]
fn what_goes_into_a_branch_that_stays_does_not_wait_for_its_release() {
    let mut pulls = list(vec![pull(1, "develop", "main"), pull(2, "b", "develop")]);
    assert_eq!(told(&pulls)[1], [(2, Ready, true, None)]);
    pulls.closed = vec![Pull {
        merged: true,
        ..pull(7, "develop", "main")
    }];
    assert_eq!(told(&pulls)[1], [(2, Ready, true, None)]);
}

/// `change` is made to one that's ready, by the user.
fn state_of(change: impl FnOnce(&mut Pull)) -> (PullState, bool) {
    let mut p = pull(1, "a", "main");
    change(&mut p);
    let g = groups(&list(vec![p]), Some("me"), &|_| false);
    (g[0].rows[0].state, g[0].rows[0].needs_you)
}

#[test]
fn one_that_may_be_ready_is_marked_as_that() {
    let may_be = |pulls: &Pulls, viewer| {
        let g = groups(pulls, Some(viewer), &|_| false);
        g[0].rows[0].may_be_ready
    };
    let one = |change: fn(&mut Pull)| {
        let mut p = pull(1, "a", "main");
        change(&mut p);
        list(vec![p])
    };
    // GitHub is still working out whether it merges.
    let unknown = one(|p| p.mergeable = Mergeable::Unknown);
    assert!(may_be(&unknown, "me") && !may_be(&unknown, "someone"));
    // Known well enough: ready, or not.
    assert!(!may_be(&one(|_| ()), "me"));
    assert!(!may_be(&one(|p| p.clean = false), "me"));
    let waits = one(|p| (p.mergeable, p.review) = (Mergeable::Unknown, Review::Required));
    assert!(!may_be(&waits, "me"));
    // Into a branch whose own pull request may be over, with more closed ones than were given.
    let mut pulls = list(vec![pull(2, "b", "a")]);
    assert!(!may_be(&pulls, "me"));
    pulls.closed_whole = false;
    assert!(may_be(&pulls, "me"));
}

#[test]
fn ready_is_only_what_github_says_is() {
    assert_eq!(state_of(|_| ()), (Ready, true));
    assert_eq!(
        state_of(|p| p.mergeable = Mergeable::Unknown),
        (Open, false)
    );
    assert_eq!(state_of(|p| p.clean = false), (Open, false));
    assert_eq!(state_of(|p| p.checks = None), (Open, false));
    assert_eq!(state_of(|p| p.draft = true), (Draft, false));
    assert_eq!(
        state_of(|p| p.mergeable = Mergeable::Conflicts),
        (Conflicts, false)
    );
    assert_eq!(state_of(|p| p.review = Review::Required), (Waiting, false));
    assert_eq!(state_of(|p| p.asks = true), (Waiting, false));
    let approved = |p: &mut Pull| (p.review, p.clean) = (Review::Approved, false);
    assert_eq!(state_of(approved), (Approved, false));
}

#[test]
fn what_needs_the_user() {
    let checks = |left, failed, cancelled| {
        Some(Checks {
            passed: 1,
            left,
            failed,
            cancelled,
        })
    };
    assert_eq!(state_of(|p| p.checks = checks(2, 1, 0)), (Failing, true));
    assert_eq!(state_of(|p| p.checks = checks(2, 0, 0)), (Running, false));
    assert_eq!(
        state_of(|p| (p.checks, p.clean) = (checks(0, 0, 2), false)),
        (Cancelled, false)
    );
    assert_eq!(
        state_of(|p| p.review = Review::ChangesRequested),
        (ChangesRequested, true)
    );
    // Someone else's, and this user's review is asked for.
    let asked =
        |p: &mut Pull| (p.author, p.asked, p.asks) = (Some("you".into()), vec!["Me".into()], true);
    assert_eq!(state_of(asked), (NeedsReview, true));
    // Someone else's that fails is theirs to fix, unless a thread here is on it.
    let theirs = Pull {
        author: Some("you".into()),
        checks: checks(0, 1, 0),
        ..pull(1, "a", "main")
    };
    let pulls = list(vec![theirs]);
    assert!(!groups(&pulls, Some("me"), &|_| false)[0].needs_you());
    assert!(groups(&pulls, Some("me"), &|_| true)[0].needs_you());
    // Nobody signed in, nobody known to have opened it: not taken for the user's.
    let nobody = list(vec![Pull {
        author: None,
        ..pull(1, "a", "main")
    }]);
    assert!(!groups(&nobody, None, &|_| false)[0].needs_you());
}

#[test]
fn one_from_a_fork_comes_after_the_branch_it_goes_into() {
    let mut pulls = list(vec![pull(1, "feature", "main"), pull(2, "x", "feature")]);
    pulls.open[1].fork = true;
    assert_eq!(
        told(&pulls),
        [vec![(1, Ready, true, None), (2, After, false, Some(1))]]
    );
    // A fork's own branch of that name is another.
    pulls.open[0].fork = true;
    assert_eq!(told(&pulls).len(), 2);
}

#[test]
fn one_whose_checks_are_not_known_is_never_ready() {
    let mut pulls = list(vec![pull(1, "a", "main")]);
    pulls.open[0].checks = None;
    assert_eq!(told(&pulls), [[(1, Open, false, None)]]);
    // Some failed, and not how many: that needs the user all the same.
    pulls.open[0].fails = true;
    assert_eq!(told(&pulls), [[(1, Failing, true, None)]]);
}
