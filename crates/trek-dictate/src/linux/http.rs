//! The speech model's request over HTTPS (reqwest with rustls, as Trek's other downloads), through
//! the proxy the environment names, if it names one.

use crate::local::model::{Fetch, Resume, Spec, range_start, resume};
use std::io::{Seek, SeekFrom, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// How soon a download that's given up stops, whatever it's waiting for.
const LOOK: Duration = Duration::from_millis(100);

/// `work`, unless the download is given up first.
async fn unless<T>(cancelled: &AtomicBool, work: impl Future<Output = T>) -> Result<T, Fetch> {
    let mut work = std::pin::pin!(work);
    loop {
        if let Ok(done) = tokio::time::timeout(LOOK, work.as_mut()).await {
            return Ok(done);
        }
        if cancelled.load(Ordering::Relaxed) {
            return Err(Fetch::Cancelled);
        }
    }
}

/// Request the rest of the file and append it to `file`, which has `have` bytes of it. A stalled
/// connection gives up after 30 s.
pub fn get(
    spec: &Spec,
    file: &mut std::fs::File,
    mut have: u64,
    cancelled: &AtomicBool,
    progress: &dyn Fn(u64),
) -> Result<(), Fetch> {
    // On a thread of its own (`engine`'s download), so it may wait here.
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| Fetch::Disk(e.to_string()))?;
    runtime.block_on(async {
        let client = reqwest::Client::builder()
            // The tests' server is this computer's own, without TLS.
            .https_only(!cfg!(test))
            .connect_timeout(Duration::from_secs(15))
            .read_timeout(Duration::from_secs(30))
            .user_agent(concat!("Trek/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|_| Fetch::Interrupted)?;
        let mut request = client.get(spec.url);
        if have > 0 {
            request = request.header(reqwest::header::RANGE, format!("bytes={have}-"));
        }
        let mut response = unless(cancelled, request.send()).await?.map_err(|e| {
            if e.is_connect() || e.is_timeout() {
                Fetch::Offline
            } else {
                Fetch::Interrupted
            }
        })?;
        let range = response
            .headers()
            .get(reqwest::header::CONTENT_RANGE)
            .and_then(|v| v.to_str().ok())
            .and_then(range_start);
        match resume(have, response.status().as_u16().into(), range) {
            Resume::Append => {}
            Resume::Restart => {
                file.set_len(0).map_err(|e| Fetch::writing(&e))?;
                file.seek(SeekFrom::Start(0))
                    .map_err(|e| Fetch::writing(&e))?;
                have = 0;
                progress(0);
            }
            Resume::Complete => return Ok(()),
            Resume::Failed(status) => return Err(Fetch::Status(status)),
        }
        while let Some(chunk) = unless(cancelled, response.chunk())
            .await?
            .map_err(|_| Fetch::Interrupted)?
        {
            if cancelled.load(Ordering::Relaxed) {
                return Err(Fetch::Cancelled);
            }
            // Never more than the model: what's longer isn't it.
            if have + chunk.len() as u64 > spec.bytes {
                return Err(Fetch::Interrupted);
            }
            file.write_all(&chunk).map_err(|e| Fetch::writing(&e))?;
            have += chunk.len() as u64;
            progress(have);
        }
        file.flush().map_err(|e| Fetch::writing(&e))?;
        if have == spec.bytes {
            Ok(())
        } else {
            Err(Fetch::Interrupted)
        }
    })
}

#[cfg(test)]
mod tests {
    use crate::local::model::{Fetch, Spec, fetch, present};
    use sha2::{Digest, Sha256};
    use std::io::{BufRead, BufReader, Write};
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

    /// A server that hands out `body`, honouring `Range`, until its listener goes.
    fn serve(body: Vec<u8>) -> String {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let at = format!("http://{}/model.bin", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for stream in listener.incoming().map_while(Result::ok) {
                let mut from = None;
                let mut lines = BufReader::new(&stream).lines();
                while let Some(Ok(line)) = lines.next() {
                    if line.is_empty() {
                        break;
                    }
                    if let Some(range) = line.to_lowercase().strip_prefix("range: bytes=") {
                        from = range.trim_end_matches('-').parse::<usize>().ok();
                    }
                }
                let mut stream = &stream;
                let (status, start) = match from {
                    Some(n) => ("206 Partial Content", n),
                    None => ("200 OK", 0),
                };
                let rest = &body[start..];
                let total = body.len();
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nContent-Range: bytes {start}-{}/{total}\r\nConnection: close\r\n\r\n",
                    rest.len(),
                    total - 1,
                );
                let _ = stream.write_all(rest);
            }
        });
        at
    }

    fn spec(url: String, body: &[u8], sha256: Option<&str>) -> Spec {
        let sum: String = Sha256::digest(body)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        Spec {
            name: "test",
            file: "model.bin",
            url: url.leak(),
            bytes: body.len() as u64,
            sha256: sha256.map_or(sum, String::from).leak(),
        }
    }

    /// Stopped part of the way (as ✕ stops it), a download keeps what came, carries on from there,
    /// and is put in place only once its checksum is right.
    #[test]
    fn a_download_stops_carries_on_and_is_checked() {
        let body: Vec<u8> = (0..3_000_000u32).map(|i| (i * 7 % 251) as u8).collect();
        let dir = std::env::temp_dir().join(format!("trek-dictate-http-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let model = spec(serve(body.clone()), &body, None);
        let cancel = AtomicBool::new(false);
        let first = fetch(&model, &dir, &cancel, &|done| {
            if done >= 100_000 {
                cancel.store(true, Ordering::Relaxed);
            }
        });
        assert_eq!(first, Err(Fetch::Cancelled));
        assert_eq!(present(&model, &dir), None, "not in place until it's whole");
        let kept = std::fs::metadata(dir.join("model.bin.part")).unwrap().len();
        assert!(kept >= 100_000 && kept < body.len() as u64, "{kept}");

        cancel.store(false, Ordering::Relaxed);
        let from = AtomicU64::new(u64::MAX);
        let done = fetch(&model, &dir, &cancel, &|done| {
            let _ = from.compare_exchange(u64::MAX, done, Ordering::Relaxed, Ordering::Relaxed);
        });
        assert_eq!(done, Ok(dir.join("model.bin")));
        assert_eq!(from.load(Ordering::Relaxed), kept, "from where it stopped");
        assert_eq!(std::fs::read(dir.join("model.bin")).unwrap(), body);

        // Something else of the same size isn't the model, and doesn't stay.
        let _ = std::fs::remove_dir_all(&dir);
        let wrong = spec(serve(body.clone()), &body, Some("00"));
        assert_eq!(fetch(&wrong, &dir, &cancel, &|_| {}), Err(Fetch::Corrupt));
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// ✕ stops a download at once when its server has gone quiet, not when the read times out.
    #[test]
    fn a_stalled_download_is_given_up_at_once() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/model.bin", listener.local_addr().unwrap());
        let quiet = std::thread::spawn(move || listener.accept());
        let dir = std::env::temp_dir().join(format!("trek-dictate-quiet-{}", std::process::id()));
        let cancel = std::sync::Arc::new(AtomicBool::new(false));
        let stop = cancel.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(300));
            stop.store(true, Ordering::Relaxed);
        });
        let began = std::time::Instant::now();
        let got = fetch(&spec(url, b"model", None), &dir, &cancel, &|_| {});
        assert_eq!(got, Err(Fetch::Cancelled));
        assert!(began.elapsed() < std::time::Duration::from_secs(5));
        let _ = quiet.join();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_server_that_isnt_there_is_offline() {
        // A port nothing listens on: bound to find it, then let go of.
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let dir = std::env::temp_dir().join(format!("trek-dictate-gone-{}", std::process::id()));
        let gone = spec(format!("http://127.0.0.1:{port}/model.bin"), b"model", None);
        assert_eq!(
            fetch(&gone, &dir, &AtomicBool::new(false), &|_| {}),
            Err(Fetch::Offline)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
