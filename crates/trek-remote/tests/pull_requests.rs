//! The page of pull requests between a device and the computer: who is told of changes, in what
//! order, and until when.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::{SinkExt as _, StreamExt as _};
use serde_json::{Value, json};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};
use trek_remote::*;

type Client = WebSocketStream<MaybeTlsStream<TcpStream>>;

/// Answers with the list at `rev`, once `gate` lets it.
struct Host {
    rev: Mutex<u64>,
    gate: tokio::sync::Semaphore,
}

impl RemoteHost for Host {
    async fn snapshot(&self) -> HostResult<Snapshot> {
        Ok(Snapshot::default())
    }

    async fn transcript(&self, _: &str) -> HostResult<Transcript> {
        Ok(Transcript::default())
    }

    async fn pull_requests(&self, _: PullRequestsRequest) -> HostResult<PullRequests> {
        let rev = *self.rev.lock().unwrap();
        self.gate.acquire().await.unwrap().forget();
        Ok(PullRequests {
            rev,
            ..Default::default()
        })
    }

    async fn send(&self, _: SendRequest) -> HostResult<Option<Open>> {
        Ok(None)
    }

    async fn new_thread(&self, _: NewThreadRequest) -> HostResult<String> {
        Ok(String::new())
    }

    async fn answer(&self, _: AnswerRequest) -> HostResult<()> {
        Ok(())
    }

    async fn interrupt(&self, _: &str) -> HostResult<()> {
        Ok(())
    }
}

async fn start() -> (RemoteHandle, Arc<Host>) {
    let mut config = ServerConfig::new(HostInfo {
        id: "h".into(),
        name: "Studio".into(),
        version: "0".into(),
    });
    config.bind = "127.0.0.1:0".parse().unwrap();
    let host = Arc::new(Host {
        rev: Mutex::new(1),
        gate: tokio::sync::Semaphore::new(100),
    });
    let handle = RemoteServer::start(config, host.clone()).await.unwrap();
    (handle, host)
}

async fn send(c: &mut Client, v: Value) {
    c.send(Message::text(v.to_string())).await.unwrap();
}

async fn recv_within(c: &mut Client, ms: u64) -> Option<Value> {
    let next = async {
        loop {
            match c.next().await {
                Some(Ok(Message::Text(text))) => return serde_json::from_str(&text).unwrap(),
                Some(Ok(_)) => continue,
                other => panic!("expected a message, got {other:?}"),
            }
        }
    };
    tokio::time::timeout(Duration::from_millis(ms), next)
        .await
        .ok()
}

async fn recv(c: &mut Client) -> Value {
    recv_within(c, 5_000).await.expect("a message")
}

async fn phone(handle: &RemoteHandle, id: &str) -> Client {
    let code = handle.pairing_offer().code;
    let url = format!("ws://{}", handle.local_addr());
    let (mut c, _) = tokio_tungstenite::connect_async(url).await.unwrap();
    send(
        &mut c,
        json!({"type": "pair", "id": "p", "protocol": 1, "code": code, "device_id": id,
            "device_name": "Test phone", "app_version": "1", "platform": "ios"}),
    )
    .await;
    assert_eq!(recv(&mut c).await["type"], "paired");
    assert_eq!(recv(&mut c).await["type"], "snapshot");
    c
}

fn change(from: u64) -> HostEvent {
    HostEvent::PullRequests(PullRequestsChanged {
        from,
        rev: from + 1,
        ..Default::default()
    })
}

/// Waits until `open` is what the handle says.
async fn until(handle: &RemoteHandle, open: bool) {
    for _ in 0..200 {
        if handle.pull_requests_open() == open {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("pull_requests_open never was {open}");
}

#[tokio::test]
async fn changes_go_to_devices_with_the_page_open_until_the_last_one_leaves() {
    let (handle, _) = start().await;
    let (mut one, mut two) = (phone(&handle, "one").await, phone(&handle, "two").await);
    assert!(!handle.pull_requests_open());

    send(&mut one, json!({"type": "pull_requests", "id": "1"})).await;
    let list = recv(&mut one).await;
    assert_eq!(
        (&list["type"], &list["re"], &list["rev"]),
        (&json!("pull_requests"), &json!("1"), &json!(1))
    );
    assert!(handle.pull_requests_open());

    handle.push(change(1));
    let changed = recv(&mut one).await;
    assert_eq!(changed["type"], "pull_requests_changed");
    assert_eq!((&changed["from"], &changed["rev"]), (&json!(1), &json!(2)));
    assert_eq!(
        recv_within(&mut two, 150).await,
        None,
        "it has no page open"
    );

    // Asked again on the same page: still one page. Then the other opens it, and the first leaves.
    send(
        &mut one,
        json!({"type": "pull_requests", "id": "2", "again": true}),
    )
    .await;
    recv(&mut one).await;
    send(&mut two, json!({"type": "pull_requests", "id": "1"})).await;
    recv(&mut two).await;
    send(&mut one, json!({"type": "pull_requests_close", "id": "3"})).await;
    assert_eq!(recv(&mut one).await["type"], "ack");
    handle.push(change(2));
    assert_eq!(recv(&mut two).await["rev"], 3);
    assert_eq!(recv_within(&mut one, 150).await, None, "it closed the page");
    assert!(handle.pull_requests_open());

    // The last one's connection ends without a word.
    drop(two);
    until(&handle, false).await;
}

#[tokio::test]
async fn a_change_made_while_the_list_is_read_comes_after_it() {
    let (handle, host) = start().await;
    let mut phone = phone(&handle, "one").await;
    host.gate.forget_permits(100);
    send(&mut phone, json!({"type": "pull_requests", "id": "1"})).await;
    until(&handle, true).await;
    handle.push(change(1));
    assert_eq!(recv_within(&mut phone, 150).await, None);
    host.gate.add_permits(1);
    assert_eq!(recv(&mut phone).await["type"], "pull_requests");
    assert_eq!(recv(&mut phone).await["type"], "pull_requests_changed");
}
