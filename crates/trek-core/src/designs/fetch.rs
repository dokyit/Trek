//! Fetching the pictures and fonts of a page a design starts from (`real`).
//!
//! Trek asks for them itself, as anybody would: without cookies or a sign-in, and saying nothing
//! of which page they're for. The addresses are a page's word, so one on the web leads only to
//! the web, whatever name it goes by; what's on this computer or its network is fetched only for
//! a page that's there itself, and from its own server.

use super::real::{ALL_CAP, ONE_CAP, Real};
use crate::ground::feeds::public;
use reqwest::Url;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

const EACH: Duration = Duration::from_secs(12);
/// How long a stylesheet has: the fonts it names are fetched after it.
const SHEET: Duration = Duration::from_secs(4);
/// How many are asked for at once.
const TOGETHER: usize = 8;

/// Whether `url` is somewhere on the web, as far as it says itself. Where a name leads is
/// looked at when it's resolved (`Outside`).
fn on_the_web(url: &Url) -> bool {
    let Some(host) = url.host_str() else {
        return false;
    };
    let number = host.trim_matches(['[', ']']).parse::<std::net::IpAddr>();
    ["http", "https"].contains(&url.scheme())
        && match number {
            Ok(ip) => public(ip),
            Err(_) => !crate::custom_endpoint::is_private_host(host),
        }
}

/// Whether a name that leads to `ip` leads to the web. Some proxies answer for every name with one
/// of 198.18.0.0/15, where no network has its computers, and go on to the real one themselves.
fn leads_out(ip: std::net::IpAddr) -> bool {
    let proxy = match ip {
        std::net::IpAddr::V4(v4) => matches!(v4.octets(), [198, 18 | 19, ..]),
        std::net::IpAddr::V6(_) => false,
    };
    proxy || public(ip)
}

/// Finds only what's on the web.
struct Outside;

impl reqwest::dns::Resolve for Outside {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        Box::pin(async move {
            let found = tokio::net::lookup_host((name.as_str(), 0)).await?;
            let found: Vec<_> = found.filter(|a| leads_out(a.ip())).collect();
            match found.is_empty() {
                true => Err("It has no address on the web".into()),
                false => Ok(Box::new(found.into_iter()) as reqwest::dns::Addrs),
            }
        })
    }
}

/// The server of a page that's on this computer or its network.
fn own_server(page: &str) -> Option<(String, Option<u16>)> {
    let url = Url::parse(page).ok()?;
    let host = url.host_str()?;
    crate::custom_endpoint::is_private_host(host)
        .then(|| (host.to_string(), url.port_or_known_default()))
}

/// Why nothing can be at an address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum No {
    /// Its name leads nowhere, or there's no connection.
    Nowhere,
    /// It says it's on the web, and leads to this computer or its network.
    Inside,
    /// Nobody answers there.
    Silent,
}

/// Whether anybody is at `address`, looked at before a view is sent there: an engine that finds
/// nobody says so late, or not at all.
pub async fn there(address: &str) -> Result<(), No> {
    let url = Url::parse(address).map_err(|_| No::Nowhere)?;
    let host = url.host_str().ok_or(No::Nowhere)?;
    let bare = host.trim_matches(['[', ']']).to_string();
    let port = url.port_or_known_default().unwrap_or(443);
    let found = tokio::time::timeout(EACH, tokio::net::lookup_host((bare.as_str(), port)));
    let found: Vec<std::net::SocketAddr> = match found.await {
        Ok(Ok(found)) => found.collect(),
        _ => return Err(No::Nowhere),
    };
    if found.is_empty() {
        return Err(No::Nowhere);
    }
    if !crate::custom_endpoint::is_private_host(host) && found.iter().any(|a| !leads_out(a.ip())) {
        return Err(No::Inside);
    }
    // Any of them will do, as for a browser: a network may have no IPv6.
    let tries = found.into_iter().take(6).map(|a| {
        Box::pin(async move {
            let open = tokio::net::TcpStream::connect(a);
            match tokio::time::timeout(Duration::from_secs(6), open).await {
                Ok(Ok(_)) => Ok(()),
                _ => Err(()),
            }
        })
    });
    let first = futures::future::select_ok(tries).await;
    first.map(|_| ()).map_err(|_| No::Silent)
}

/// The address of a web server that runs in the folder `dir` now: one that this computer itself
/// says is listening, and whose process works in there. Not known on Windows.
pub fn runs_in(dir: &Path) -> Option<String> {
    #[cfg(unix)]
    {
        let dir = std::fs::canonicalize(dir).ok()?;
        let said = |args: &[&str]| {
            let out = crate::procs::command("lsof")
                .args(args)
                .stdin(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .output()
                .ok()?;
            Some(String::from_utf8_lossy(&out.stdout).into_owned())
        };
        let mut pid = String::new();
        let mut listens: Vec<(String, u16)> = vec![];
        for line in said(&["-nP", "-iTCP", "-sTCP:LISTEN", "-Fpn"])?.lines() {
            match line.split_at_checked(1) {
                Some(("p", id)) => pid = id.to_string(),
                Some(("n", at)) => {
                    let port = at.rsplit(':').next().and_then(|p| p.parse().ok());
                    listens.extend(port.map(|port| (pid.clone(), port)));
                }
                _ => {}
            }
        }
        listens.sort_by_key(|(_, port)| *port);
        for (pid, port) in listens {
            let cwd = said(&["-a", "-p", &pid, "-d", "cwd", "-Fn"]).unwrap_or_default();
            let within = (cwd.lines().filter_map(|l| l.strip_prefix('n')))
                .any(|at| Path::new(at).starts_with(&dir));
            if within && speaks_web(port) {
                return Some(format!("http://localhost:{port}/"));
            }
        }
    }
    let _ = dir;
    None
}

/// Whether what listens at `port` answers with a page.
#[cfg(unix)]
fn speaks_web(port: u16) -> bool {
    use std::io::{Read as _, Write as _};
    let within = Duration::from_millis(1500);
    let open = [
        std::net::SocketAddr::from(([127, 0, 0, 1], port)),
        std::net::SocketAddr::from((std::net::Ipv6Addr::LOCALHOST, port)),
    ];
    let open = (open.iter()).find_map(|a| std::net::TcpStream::connect_timeout(a, within).ok());
    let Some(mut stream) = open else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(within));
    let asks = format!(
        "GET / HTTP/1.0\r\nHost: localhost:{port}\r\nAccept: text/html\r\nConnection: close\r\n\r\n"
    );
    let mut head = [0; 2048];
    let read = stream
        .write_all(asks.as_bytes())
        .and_then(|()| stream.read(&mut head));
    let head = String::from_utf8_lossy(&head[..read.unwrap_or(0)]).to_lowercase();
    head.starts_with("http/") && head.contains("text/html")
}

struct Fetch {
    web: reqwest::Client,
    own: Option<(reqwest::Client, (String, Option<u16>))>,
}

impl Fetch {
    fn new(page: &str) -> Result<Fetch, reqwest::Error> {
        let client = || {
            reqwest::Client::builder()
                .timeout(EACH)
                .user_agent("Mozilla/5.0 Trek")
                .referer(false)
        };
        let web = (client().dns_resolver(Arc::new(Outside)))
            .redirect(reqwest::redirect::Policy::custom(|to| {
                match to.previous().len() <= 5 && on_the_web(to.url()) {
                    true => to.follow(),
                    false => to.stop(),
                }
            }))
            .build()?;
        let own = match own_server(page) {
            Some(server) => {
                let none = reqwest::redirect::Policy::none();
                Some((client().redirect(none).no_proxy().build()?, server))
            }
            None => None,
        };
        Ok(Fetch { web, own })
    }

    async fn get(&self, address: &str) -> Option<Vec<u8>> {
        let url = Url::parse(address).ok()?;
        let client = match &self.own {
            Some((own, (host, port)))
                if url.host_str() == Some(host) && url.port_or_known_default() == *port =>
            {
                own
            }
            _ if on_the_web(&url) => &self.web,
            _ => return None,
        };
        let mut response = client.get(url).send().await.ok()?;
        if !response.status().is_success() {
            return None;
        }
        let mut bytes = vec![];
        while let Some(more) = response.chunk().await.ok()? {
            bytes.extend_from_slice(&more);
            if bytes.len() > ONE_CAP {
                return None;
            }
        }
        Some(bytes)
    }
}

/// What the page of `real` is drawn with, by address: as much of it as comes in `within`. The
/// fonts its closed stylesheets name are looked up on the way.
pub async fn fetch(real: &mut Real, within: Duration) -> BTreeMap<String, Vec<u8>> {
    use futures::StreamExt as _;
    let mut came = BTreeMap::new();
    let Ok(from) = Fetch::new(&real.address) else {
        return came;
    };
    let until = tokio::time::Instant::now() + within;
    // In their order, as they're read, and none waits for one that never comes.
    let sheets = futures::stream::iter(real.sheets.clone().into_iter().map(|sheet| {
        let from = &from;
        async move {
            let css = tokio::time::timeout(SHEET, from.get(&sheet)).await;
            (sheet, css.ok().flatten())
        }
    }));
    let mut sheets = sheets.buffered(TOGETHER);
    while let Ok(Some((sheet, css))) = tokio::time::timeout_at(until, sheets.next()).await {
        if let Some(css) = css {
            real.read_sheet(&String::from_utf8_lossy(&css), &sheet);
        }
    }
    drop(sheets);
    let wanted = real.wanted();
    let mut coming = futures::stream::iter(wanted.into_iter().map(|address| {
        let from = &from;
        async move {
            let bytes = from.get(&address).await;
            (address, bytes)
        }
    }))
    .buffer_unordered(TOGETHER);
    let mut weight = 0;
    while let Ok(Some((address, bytes))) = tokio::time::timeout_at(until, coming.next()).await {
        let Some(bytes) = bytes else { continue };
        weight += bytes.len();
        if weight > ALL_CAP {
            break;
        }
        came.insert(address, bytes);
    }
    came
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::designs::real::Picture;

    /// The first stylesheet and the first picture are never answered: the others come all the same.
    #[test]
    fn what_never_answers_keeps_nothing_else_from_coming() {
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
        crate::runtime().block_on(async {
            let server = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let at = format!("http://{}", server.local_addr().unwrap());
            tokio::spawn(async move {
                while let Ok((mut to, _)) = server.accept().await {
                    tokio::spawn(async move {
                        let mut asked = [0; 1024];
                        let n = to.read(&mut asked).await.unwrap_or(0);
                        if String::from_utf8_lossy(&asked[..n]).contains("/never") {
                            tokio::time::sleep(Duration::from_secs(60)).await;
                        }
                        let answer =
                            "HTTP/1.1 200 OK\r\ncontent-length: 2\r\nconnection: close\r\n\r\nok";
                        let _ = to.write_all(answer.as_bytes()).await;
                    });
                }
            });
            let picture = |name: &str| Picture {
                from: format!("{at}/{name}"),
                w: 40.,
                h: 40.,
                ..Picture::default()
            };
            let mut real = Real {
                address: format!("{at}/"),
                sheets: vec![format!("{at}/never.css"), format!("{at}/a.css")],
                pictures: vec![picture("never.png"), picture("a.png"), picture("b.png")],
                ..Real::default()
            };
            let came = fetch(&mut real, SHEET + Duration::from_secs(2)).await;
            let came: Vec<_> = came.into_keys().collect();
            assert_eq!(came, [format!("{at}/a.png"), format!("{at}/b.png")]);
        });
    }

    #[test]
    fn a_page_on_the_web_gets_nothing_from_the_persons_network() {
        let ok = |a: &str| on_the_web(&Url::parse(a).unwrap());
        assert!(ok("https://example.com/a.png") && ok("http://example.com/a.png"));
        for no in [
            "http://127.0.0.1/a.png",
            "http://[::1]/a.png",
            "http://0x7f000001/a.png",
            "http://router.local/a.png",
            "http://192.168.0.1/a.png",
            "http://169.254.169.254/latest",
            "ftp://example.com/a.png",
        ] {
            assert!(!ok(no), "{no}");
        }
        assert_eq!(own_server("https://example.com/"), None);
        assert_eq!(
            own_server("http://localhost:5173/a"),
            Some(("localhost".into(), Some(5173)))
        );
    }
}
