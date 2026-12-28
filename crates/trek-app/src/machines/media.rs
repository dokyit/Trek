//! Pictures and files of a thread on another machine, fetched over its connection as they come on
//! screen (features `attachment` and `media`, the ones a phone uses). The machine sends only what
//! the thread's own items name; a path of its is never looked for on this disk, where something
//! else may be at it.
//!
//! A picture comes as one JPEG, at most 2048 pixels a side, and is checked before it's drawn: a
//! picture by its bytes, of a size Trek can hold. A file comes in pieces, a few megabytes by
//! itself and a bigger one when it's asked for, up to [`MAX_FILE`]. A few are fetched at a time,
//! each given up on after a while without an answer.
//!
//! What's fetched is kept in a folder of this launch's in Trek's cache, the ones drawn longest ago
//! going first past [`KEPT`]. It's kept by the item that shows it, not by path alone: an agent
//! writes `shot.png` again and again, and an earlier answer goes on showing what it showed.

use super::split_id;
use gpui_kit::{App, BorrowAppContext as _, Global, Task};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{Semaphore, mpsc, oneshot};
use trek_i18n::{Said, said};
use trek_remote as tr;
use trek_remote::client::{Client, ClientError};

/// Files this big come by themselves; a bigger one waits for a click.
pub const BY_ITSELF: u64 = 24 << 20;
/// The biggest file fetched at all.
pub const MAX_FILE: u64 = 512 << 20;
/// The most kept on disk.
const KEPT: u64 = 1 << 30;
/// The most bytes and pixels a picture may have.
const MAX_PICTURE: usize = 12 << 20;
const MAX_PIXELS: u64 = 40_000_000;
/// How many are fetched at once.
const AT_ONCE: usize = 4;
/// How long one answer is waited for.
const WAIT: Duration = Duration::from_secs(60);

/// A picture or file one item of a machine's thread shows.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Key {
    /// The thread's id here (`machine:…`).
    pub thread: String,
    /// The item that shows it.
    pub item: String,
    pub what: What,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum What {
    /// An image attached to a message, by its number.
    Attached(u32),
    /// A picture, by its path as the item has it.
    Picture(String),
    /// A file as it is, by its path as the item has it.
    File(String),
}

impl What {
    /// Its file's name, for the copy here.
    fn name(&self) -> String {
        match self {
            What::Attached(n) => format!("Image {}", n + 1),
            What::Picture(path) | What::File(path) => file_name(path),
        }
    }
}

/// How far one has come.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Shown {
    /// On its way: bytes in, of how many (0: not known yet).
    Loading { got: u64, total: u64 },
    /// Here: the copy.
    Ready(PathBuf),
    /// Too big to come by itself (bytes): `load` has it come.
    Held(u64),
    /// It didn't come: why. `load` asks again.
    Failed(Said),
    /// It can't be asked for now: the machine is away, or its Trek is too old to send it.
    Away(Said),
}

struct Entry {
    /// Tells this fetch from an earlier one for the same key.
    run: u64,
    state: Shown,
    /// When it was last drawn (a count).
    used: u64,
    bytes: u64,
    folder: PathBuf,
    /// Who waits for it to be here.
    waiting: Vec<oneshot::Sender<Result<PathBuf, Said>>>,
    /// Stops the fetch when this goes.
    _work: Stops,
    _steps: Task<()>,
}

struct Stops(tokio::task::AbortHandle);

impl Drop for Stops {
    fn drop(&mut self) {
        self.0.abort();
    }
}

struct Cache {
    entries: HashMap<Key, Entry>,
    room: Option<PathBuf>,
    run: u64,
    clock: u64,
    gate: Arc<Semaphore>,
}

impl Default for Cache {
    fn default() -> Self {
        Self {
            entries: HashMap::new(),
            room: None,
            run: 0,
            clock: 0,
            gate: Arc::new(Semaphore::new(AT_ONCE)),
        }
    }
}

impl Global for Cache {}

/// What to draw for `key`: asked of its machine the first time.
pub fn shown(key: &Key, cx: &mut App) -> Shown {
    let cache = cx.default_global::<Cache>();
    cache.clock += 1;
    let now = cache.clock;
    if let Some(entry) = cache.entries.get_mut(key) {
        entry.used = now;
        return entry.state.clone();
    }
    start(key, false, cx)
}

/// `shown`, without asking for it.
pub fn peek(key: &Key, cx: &App) -> Option<Shown> {
    Some(cx.try_global::<Cache>()?.entries.get(key)?.state.clone())
}

/// Have one that waits for a click (`Held`), or that didn't come, fetched now.
pub fn load(key: &Key, cx: &mut App) {
    if !matches!(peek(key, cx), Some(Shown::Loading { .. } | Shown::Ready(_))) {
        drop_entry(key, cx);
        start(key, true, cx);
        cx.refresh_windows();
    }
}

/// `key`'s copy here once it has come, whatever its size (up to [`MAX_FILE`]); or why it won't.
pub fn fetched(key: &Key, cx: &mut App) -> oneshot::Receiver<Result<PathBuf, Said>> {
    load(key, cx);
    let (tx, rx) = oneshot::channel();
    match peek(key, cx) {
        Some(Shown::Ready(path)) => _ = tx.send(Ok(path)),
        Some(Shown::Loading { .. }) => {
            if let Some(entry) = cx.default_global::<Cache>().entries.get_mut(key) {
                entry.waiting.push(tx);
            }
        }
        Some(Shown::Failed(why) | Shown::Away(why)) => _ = tx.send(Err(why)),
        Some(Shown::Held(_)) | None => {
            let why = match start_from(key, cx) {
                Err(why) => why,
                Ok(_) => said!("machine-file-silent"),
            };
            _ = tx.send(Err(why));
        }
    }
    rx
}

/// Machine `host` is back: what didn't come is asked for again as it's drawn.
pub fn try_again(host: &str, cx: &mut App) {
    let of = super::local_id(host, "");
    drop_where(cx, |key, entry| {
        key.thread.starts_with(&of) && matches!(entry.state, Shown::Failed(_))
    });
}

/// Let go of what `thread` showed: it was rewritten on its machine and its items as they are now
/// came, whose ids may name others.
pub fn forget(thread: &str, cx: &mut App) {
    drop_where(cx, |key, _| key.thread == thread);
}

/// Let go of what one item of `thread` showed: another has its id now.
pub fn forget_item(thread: &str, item: &str, cx: &mut App) {
    drop_where(cx, |key, _| key.thread == thread && key.item == item);
}

/// Let go of what the threads of machine `host` showed: it's no longer paired.
pub fn forget_machine(host: &str, cx: &mut App) {
    let of = super::local_id(host, "");
    drop_where(cx, |key, _| key.thread.starts_with(&of));
}

fn drop_entry(key: &Key, cx: &mut App) {
    drop_where(cx, |k, _| k == key);
}

fn drop_where(cx: &mut App, gone: impl Fn(&Key, &Entry) -> bool) {
    if !cx.has_global::<Cache>() {
        return;
    }
    let cache = cx.default_global::<Cache>();
    let mut folders = vec![];
    cache.entries.retain(|key, entry| {
        let go = gone(key, entry);
        if go {
            folders.push(entry.folder.clone());
        }
        !go
    });
    clear(folders);
}

/// Delete `folders`, off the main thread.
fn clear(folders: Vec<PathBuf>) {
    if !folders.is_empty() {
        trek_core::runtime().spawn_blocking(move || {
            for folder in folders {
                let _ = std::fs::remove_dir_all(folder);
            }
        });
    }
}

/// The connection `key` is asked over, the thread's id there and the machine's name; or why it
/// can't be asked now.
fn start_from(key: &Key, cx: &App) -> Result<(Arc<Client>, String, String), Said> {
    let gone = || said!("machine-file-disconnected");
    let ws = cx
        .try_global::<crate::workspace::GlobalWorkspace>()
        .ok_or_else(gone)?
        .0
        .read(cx);
    let (host, tid) = split_id(&key.thread).ok_or_else(gone)?;
    let m = ws.machines.get(host).ok_or_else(gone)?;
    let name = m.entry.name.clone();
    let feature = match key.what {
        What::Attached(_) => tr::feature::ATTACHMENT,
        What::Picture(_) | What::File(_) => tr::feature::MEDIA,
    };
    if !m.entry.paired.serves(feature) {
        return Err(said!("machine-file-needs-newer", name = name));
    }
    let client = m.client.clone().filter(|_| m.reachable());
    let client = client.ok_or_else(|| said!("machine-file-offline", name = &name))?;
    Ok((client, tid.to_string(), name))
}

/// Ask for `key`. `any_size`: a big file too.
fn start(key: &Key, any_size: bool, cx: &mut App) -> Shown {
    let (client, thread_id, name) = match start_from(key, cx) {
        Ok(from) => from,
        Err(why) => return Shown::Away(why),
    };
    let cache = cx.default_global::<Cache>();
    let room = match &cache.room {
        Some(room) => room.clone(),
        None => match make_room() {
            Ok(room) => cache.room.insert(room).clone(),
            Err(e) => {
                return Shown::Away(said!("machine-file-no-room", why = e.to_string()));
            }
        },
    };
    cache.run += 1;
    let run = cache.run;
    let used = cache.clock;
    let gate = cache.gate.clone();
    let folder = room.join(run.to_string());
    let ask = Ask {
        client,
        thread_id,
        item: key.item.clone(),
        what: key.what.clone(),
        machine: name,
        any_size,
        folder: folder.clone(),
    };
    let (steps, mut taken) = mpsc::unbounded_channel();
    let work = trek_core::runtime().spawn(async move {
        let _turn = gate.acquire_owned().await;
        let done = ask.fetch(&steps).await;
        let _ = steps.send(Step::Done(done));
    });
    let of = key.clone();
    let task = cx.spawn(async move |cx| {
        while let Some(step) = taken.recv().await {
            cx.update(|cx| took(&of, run, step, cx));
        }
    });
    let state = Shown::Loading { got: 0, total: 0 };
    cx.default_global::<Cache>().entries.insert(
        key.clone(),
        Entry {
            run,
            state: state.clone(),
            used,
            bytes: 0,
            folder,
            waiting: vec![],
            _work: Stops(work.abort_handle()),
            _steps: task,
        },
    );
    state
}

/// What a fetch says as it goes.
enum Step {
    Progress { got: u64, total: u64 },
    Done(Result<(PathBuf, u64), Stop>),
}

/// Why a fetch ended without a copy.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Stop {
    Held(u64),
    Why(Said),
}

fn took(key: &Key, run: u64, step: Step, cx: &mut App) {
    let settled = cx.update_global::<Cache, _>(|cache, _| {
        let entry = cache.entries.get_mut(key).filter(|e| e.run == run)?;
        entry.state = match step {
            Step::Progress { got, total } => {
                entry.state = Shown::Loading { got, total };
                return Some(false);
            }
            Step::Done(Ok((path, bytes))) => {
                entry.bytes = bytes;
                Shown::Ready(path)
            }
            Step::Done(Err(Stop::Held(total))) => Shown::Held(total),
            Step::Done(Err(Stop::Why(why))) => Shown::Failed(why),
        };
        for waits in entry.waiting.drain(..) {
            let _ = waits.send(match &entry.state {
                Shown::Ready(path) => Ok(path.clone()),
                Shown::Failed(why) => Err(why.clone()),
                _ => Err(said!("machine-file-held").and(".", "")),
            });
        }
        cache.trim(key);
        Some(true)
    });
    match settled {
        // Its row is another height now.
        Some(true) => crate::visualization::relayout(cx),
        Some(false) => {}
        None => return,
    }
    cx.refresh_windows();
}

impl Cache {
    /// Past [`KEPT`], what was drawn longest ago goes (never `key`, which just came).
    fn trim(&mut self, key: &Key) {
        let mut folders = vec![];
        while self.entries.values().map(|e| e.bytes).sum::<u64>() > KEPT {
            let oldest = self
                .entries
                .iter()
                .filter(|(k, e)| *k != key && e.bytes > 0)
                .min_by_key(|(_, e)| e.used)
                .map(|(k, _)| k.clone());
            let Some(entry) = oldest.and_then(|k| self.entries.remove(&k)) else {
                break;
            };
            folders.push(entry.folder);
        }
        clear(folders);
    }
}

/// This launch's folder for what's fetched, readable by this user alone. Earlier launches' go.
fn make_room() -> std::io::Result<PathBuf> {
    let all = trek_core::paths::cache_dir().join("machines");
    let room = all.join(uuid::Uuid::new_v4().to_string());
    // Tests of one run share the folder, each its own process.
    let old: Vec<PathBuf> = if cfg!(any(test, feature = "test-support")) {
        vec![]
    } else {
        std::fs::read_dir(&all)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .collect()
    };
    clear(old);
    std::fs::create_dir_all(&room)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&room, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(room)
}

/// The last part of a path as either system writes them.
pub fn file_name(path: &str) -> String {
    let path = path.split("#page=").next().unwrap_or(path);
    path.trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or_default()
        .to_string()
}

/// Whether the copy of the file at `path` is a video's, by the name the copy gets.
pub fn is_video(path: &str) -> bool {
    trek_core::media::is_video_name(&safe_name(&file_name(path)))
}

/// `images` for a composer, whose files stay until they're sent: the copies fetched into this
/// launch's folder, which go as the thread moves on, are copied to where a composer's pictures
/// are kept. One that can't be is left out: its copy may be gone before it's sent.
pub(crate) fn kept(images: Vec<PathBuf>) -> Vec<PathBuf> {
    let fetched = trek_core::paths::cache_dir().join("machines");
    let keep = trek_core::paths::data_dir().join("snapshots");
    images
        .into_iter()
        .filter_map(|path| {
            let Some(name) = path.file_name().filter(|_| path.starts_with(&fetched)) else {
                return Some(path);
            };
            let id = uuid::Uuid::new_v4().simple().to_string();
            let to = keep.join(format!("{}-{}", &id[..8], name.to_string_lossy()));
            let copied = std::fs::create_dir_all(&keep).and_then(|_| std::fs::copy(&path, &to));
            match copied {
                Ok(_) => Some(to),
                Err(e) => {
                    tracing::warn!("a machine's picture couldn't be kept: {e}");
                    None
                }
            }
        })
        .collect()
}

/// `name` as a file's name here: no separators, control characters, or anything Windows can't
/// have in one, not hidden, and not too long to write.
fn safe_name(name: &str) -> String {
    let name: String = name
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '-',
            c if c.is_control() => '-',
            c => c,
        })
        .collect();
    let name = name.trim_matches(|c: char| c == '.' || c.is_whitespace());
    let (stem, ext) = match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() && ext.len() <= 16 => (stem, format!(".{ext}")),
        _ => (name, String::new()),
    };
    // A file system counts a name's length in bytes (255 at most), a letter being up to four.
    let mut bytes = 0;
    let fits = |c: &char| {
        bytes += c.len_utf8();
        bytes <= 180
    };
    let stem: String = stem.chars().take(80).take_while(fits).collect();
    // A device of Windows' (`con`, `nul`, `com1`) opens the device, whatever its extension.
    let first = stem.split('.').next().unwrap_or_default().to_lowercase();
    let device = matches!(first.as_str(), "con" | "prn" | "aux" | "nul")
        || (first.len() == 4 && (first.starts_with("com") || first.starts_with("lpt")));
    match stem.is_empty() || device {
        true => format!("file{ext}"),
        false => format!("{stem}{ext}"),
    }
}

/// One fetch, on the I/O threads.
struct Ask {
    client: Arc<Client>,
    thread_id: String,
    item: String,
    what: What,
    machine: String,
    any_size: bool,
    folder: PathBuf,
}

impl Ask {
    async fn fetch(&self, steps: &mpsc::UnboundedSender<Step>) -> Result<(PathBuf, u64), Stop> {
        let got = match &self.what {
            What::Attached(index) => self.attached(*index).await,
            What::Picture(path) => self.picture(path).await,
            What::File(path) => self.file(path, steps).await,
        };
        if got.is_err() {
            let _ = tokio::fs::remove_dir_all(&self.folder).await;
        }
        got
    }

    async fn request(&self, msg: tr::ClientMessage) -> Result<tr::ServerMessage, Stop> {
        let name = &self.machine;
        let why = match tokio::time::timeout(WAIT, self.client.request(msg)).await {
            Ok(Ok(said)) => return Ok(said),
            Err(_) => said!("machine-file-no-answer", name = name),
            Ok(Err(ClientError::Disconnected | ClientError::Stopped(_))) => {
                said!("machine-file-lost", name = name)
            }
            Ok(Err(ClientError::Server { code, .. })) if code == tr::ErrorCode::NotFound => {
                said!("machine-file-not-found", name = name)
            }
            Ok(Err(ClientError::Server { message, .. })) => message.into(),
            Ok(Err(e)) => e.said(),
        };
        Err(Stop::Why(why))
    }

    fn unexpected(&self) -> Stop {
        Stop::Why(said!("machine-file-unexpected", name = &self.machine))
    }

    async fn attached(&self, index: u32) -> Result<(PathBuf, u64), Stop> {
        let msg = tr::ClientMessage::Attachment(tr::AttachmentRequest {
            thread_id: self.thread_id.clone(),
            item_id: self.item.clone(),
            index,
            max_px: Some(tr::MAX_ATTACHMENT_PX),
            long: Some(tr::LongPicture::Whole),
        });
        let tr::ServerMessage::Attachment(sent) = self.request(msg).await? else {
            return Err(self.unexpected());
        };
        self.keep_picture(&sent.data).await
    }

    fn media(
        &self,
        path: &str,
        max_px: Option<u32>,
        offset: u64,
        length: u64,
    ) -> tr::ClientMessage {
        tr::ClientMessage::Media(tr::MediaRequest {
            thread_id: self.thread_id.clone(),
            path: path.to_string(),
            max_px,
            long: max_px.map(|_| tr::LongPicture::Whole),
            offset,
            length: Some(length),
        })
    }

    async fn picture(&self, path: &str) -> Result<(PathBuf, u64), Stop> {
        // `length` counts only when the machine can't make a picture of it: none of it is wanted.
        let msg = self.media(path, Some(tr::MAX_ATTACHMENT_PX), 0, 0);
        let tr::ServerMessage::Media(sent) = self.request(msg).await? else {
            return Err(self.unexpected());
        };
        if sent.width.is_none() {
            return Err(Stop::Why(said!("answer-image-unreadable")));
        }
        self.keep_picture(&sent.bytes_b64).await
    }

    /// Write a picture that came, if it is one Trek can draw.
    async fn keep_picture(&self, base64: &str) -> Result<(PathBuf, u64), Stop> {
        use base64::Engine as _;
        let unreadable = || Stop::Why(said!("answer-image-unreadable"));
        if base64.len() / 4 * 3 > MAX_PICTURE {
            return Err(unreadable());
        }
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(base64.trim())
            .map_err(|_| unreadable())?;
        let ext = drawable(&bytes).ok_or_else(unreadable)?;
        let name = safe_name(&self.what.name());
        let stem = Path::new(&name)
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "image".into());
        let file = self.place(&format!("{stem}.{ext}")).await?;
        let written = tokio::fs::write(&file, &bytes).await;
        written.map_err(|e| self.unwritten(e))?;
        Ok((file, bytes.len() as u64))
    }

    /// `length` bytes of the file at `path` from `offset`, and how long it is.
    async fn piece(&self, path: &str, offset: u64, length: u64) -> Result<tr::Media, Stop> {
        match self.request(self.media(path, None, offset, length)).await? {
            tr::ServerMessage::Media(sent) if sent.offset == offset => Ok(sent),
            _ => Err(self.unexpected()),
        }
    }

    async fn file(
        &self,
        path: &str,
        steps: &mpsc::UnboundedSender<Step>,
    ) -> Result<(PathBuf, u64), Stop> {
        use tokio::io::AsyncWriteExt as _;
        let total = self.piece(path, 0, 0).await?.total;
        if total > MAX_FILE {
            return Err(Stop::Why(said!(
                "machine-file-over-limit",
                size = crate::attachments::size_label(total),
                limit = crate::attachments::size_label(MAX_FILE),
                machine = &self.machine
            )));
        }
        if total > BY_ITSELF && !self.any_size {
            return Err(Stop::Held(total));
        }
        let to = self.place(&safe_name(&self.what.name())).await?;
        let mut file = tokio::fs::File::create(&to)
            .await
            .map_err(|e| self.unwritten(e))?;
        let mut got = 0;
        while got < total {
            let _ = steps.send(Step::Progress { got, total });
            let sent = self.piece(path, got, tr::MAX_NOTE_FILE_CHUNK).await?;
            let bytes = sent.bytes().map_err(|_| self.unexpected())?;
            // The file is being written there, or the machine doesn't keep to what was asked.
            if sent.total != total
                || bytes.is_empty()
                || bytes.len() as u64 > tr::MAX_NOTE_FILE_CHUNK.min(total - got)
            {
                return Err(Stop::Why(said!("machine-file-changed")));
            }
            file.write_all(&bytes)
                .await
                .map_err(|e| self.unwritten(e))?;
            got += bytes.len() as u64;
        }
        file.flush().await.map_err(|e| self.unwritten(e))?;
        Ok((to, total))
    }

    async fn place(&self, name: &str) -> Result<PathBuf, Stop> {
        tokio::fs::create_dir_all(&self.folder)
            .await
            .map_err(|e| self.unwritten(e))?;
        Ok(self.folder.join(name))
    }

    fn unwritten(&self, e: std::io::Error) -> Stop {
        Stop::Why(said!("machine-file-unwritten", why = e.to_string()))
    }
}

/// The extension of the picture `bytes` are, when Trek draws its kind and can hold it decoded.
fn drawable(bytes: &[u8]) -> Option<&'static str> {
    let reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let ext = match reader.format()? {
        image::ImageFormat::Jpeg => "jpg",
        image::ImageFormat::Png => "png",
        image::ImageFormat::WebP => "webp",
        image::ImageFormat::Gif => "gif",
        _ => return None,
    };
    let (w, h) = reader.into_dimensions().ok()?;
    (w > 0 && h > 0 && w as u64 * h as u64 <= MAX_PIXELS).then_some(ext)
}

#[cfg(test)]
mod tests {
    use super::{drawable, file_name, is_video, safe_name};

    #[test]
    fn a_video_is_one_by_the_name_its_copy_gets() {
        assert!(is_video("out/clip.mp4"));
        assert!(is_video(r"C:\Users\me\clip.MOV"));
        for path in [
            "evil.webloc",
            "evil.webloc#page=1.mp4",
            "evil.command#page=/clip.mp4",
            "clip.mp4/evil.pkg",
            "clip.mp4.jar",
        ] {
            assert!(!is_video(path), "{path}");
        }
    }

    #[test]
    fn a_copys_name_is_safe_whatever_the_machine_calls_it() {
        for (path, name) in [
            ("out/shot.png", "shot.png"),
            (r"C:\Users\me\clip.mp4", "clip.mp4"),
            ("../../.ssh/config", "config"),
            ("/etc/.hidden", "hidden"),
            ("a/b\u{0}\n.sh", "b--.sh"),
            ("book.pdf#page=3", "book.pdf"),
            ("..", "file"),
            ("/", "file"),
            ("nul.txt", "file.txt"),
            ("COM1", "file"),
        ] {
            assert_eq!(safe_name(&file_name(path)), name, "{path}");
        }
        assert!(safe_name(&"x".repeat(5000)).len() <= 100);
        let long = safe_name(&format!("{}.png", "\u{1F426}".repeat(300)));
        assert!(
            long.ends_with("\u{1F426}.png") && long.len() <= 200,
            "{long}"
        );
    }

    #[test]
    fn only_a_picture_of_a_size_trek_can_hold_is_drawn() {
        let mut png = vec![];
        image::RgbImage::new(4, 3)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        assert_eq!(drawable(&png), Some("png"));
        assert_eq!(drawable(b"<svg onload=alert(1)>"), None);
        assert_eq!(drawable(b""), None);
        // A header claiming 60,000 by 60,000 pixels, in a file of a few bytes.
        let mut bomb = png.clone();
        bomb[16..20].copy_from_slice(&60_000u32.to_be_bytes());
        bomb[20..24].copy_from_slice(&60_000u32.to_be_bytes());
        assert_eq!(drawable(&bomb), None);
    }
}
