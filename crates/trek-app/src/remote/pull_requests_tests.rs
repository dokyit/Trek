use super::*;

fn row(key: &str, title: &str) -> PullRow {
    PullRow {
        key: key.into(),
        number: 1,
        title: title.into(),
        url: String::new(),
        project_id: "p".into(),
        section: "open".into(),
        needs_you: false,
        state: PullState::Open,
        stack: None,
        after: None,
        base: "main".into(),
        passed: 0,
        left: 0,
        failed: 0,
        failing: vec![],
        approved: false,
        author: None,
        at: 0,
        thread_id: None,
    }
}

fn list(rows: &[PullRow]) -> tr::PullRequests {
    tr::PullRequests {
        rev: 4,
        pulls: rows.to_vec(),
        ..Default::default()
    }
}

#[test]
fn only_what_changed_is_told() {
    let (a, b, c) = (row("a", "A"), row("b", "B"), row("c", "C"));
    let old = list(&[a.clone(), b.clone()]);
    assert_eq!(change(&old, &list(&[a.clone(), b.clone()])), None);

    let told = change(&old, &list(&[a.clone(), row("b", "B2")])).unwrap();
    assert_eq!((told.from, told.rev), (4, 5));
    assert_eq!(told.pulls, [row("b", "B2")]);
    assert!(told.gone.is_empty() && told.order.is_none() && told.status.is_none());

    let told = change(&old, &list(&[c.clone(), b.clone()])).unwrap();
    assert_eq!(told.pulls, [c]);
    assert_eq!(told.gone, ["a"]);
    assert_eq!(told.order.unwrap(), ["c", "b"]);

    let mut read = list(&[a, b]);
    read.status.read_at = Some(1);
    let told = change(&old, &read).unwrap();
    assert!(told.pulls.is_empty() && told.order.is_none());
    assert_eq!(told.status.unwrap().read_at, Some(1));
}
