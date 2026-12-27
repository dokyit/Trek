//! Files of the user's that Trek can't read whole: the disk cut one off, or another program or a
//! newer Trek wrote in it. What can be read is used. The next save writes over the file, so it's kept
//! as it was beside the new one (`<name>.unread.<ext>`, on this computer only), and the user hears
//! of it once. A file that can't be read at all, or kept, isn't written over (`may_save`).

use serde::de::DeserializeOwned;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Error, ErrorKind};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

/// The most copies kept of one file: the first ones, and the last.
const COPIES: usize = 3;

#[derive(Default)]
struct Known {
    /// What something was left out of since this was last asked.
    left_out: BTreeSet<&'static str>,
    /// Files that aren't to be written over until they can be read, and what each is of.
    held: BTreeMap<PathBuf, &'static str>,
    /// What the user was told isn't saved.
    told: BTreeSet<&'static str>,
}

static KNOWN: Mutex<Known> = Mutex::new(Known {
    left_out: BTreeSet::new(),
    held: BTreeMap::new(),
    told: BTreeSet::new(),
});

fn known() -> MutexGuard<'static, Known> {
    KNOWN.lock().unwrap_or_else(|e| e.into_inner())
}

/// What to tell the user of what was left out or isn't saved, once for each file it was in.
pub fn tell() -> Vec<String> {
    let mut known = known();
    let left_out = std::mem::take(&mut known.left_out);
    let held: BTreeSet<_> = known.held.values().copied().collect();
    let held: Vec<_> = (held.into_iter())
        .filter(|of| known.told.insert(of))
        .collect();
    let left_out: Vec<_> = left_out.into_iter().collect();
    let mut out = vec![];
    if !left_out.is_empty() {
        out.push(format!(
            "Trek couldn't read some of what it saved for {}, so it isn't shown. The file is kept as it was, with “unread” in its name.",
            left_out.join(" and ")
        ));
    }
    if !held.is_empty() {
        out.push(format!(
            "Trek couldn't read what it saved for {}. So that nothing is lost, it saves no changes there until it's opened again.",
            held.join(" and ")
        ));
    }
    out
}

/// Where copy `n` of the file at `path` is kept when not all of it can be read, from 0.
pub fn kept_path(path: &Path, n: usize) -> PathBuf {
    let ext = path.extension().unwrap_or_default().to_string_lossy();
    path.with_extension(match n {
        0 => format!("unread.{ext}"),
        n => format!("unread-{}.{ext}", n + 1),
    })
}

/// The file at `path`, if there's one with anything in it. One that's there and can't be read isn't
/// an empty one: it's tried again (another program may have it for a moment), and then not written
/// over until it's been read. So whoever saves it has to have what this gave: to look at it for
/// something else, read it otherwise.
pub fn open(path: &Path, of: &'static str) -> Option<Vec<u8>> {
    // One that couldn't be read a moment ago isn't waited for again.
    let mut tries = if may_save(path).is_ok() { 0 } else { 2 };
    loop {
        match std::fs::read(path) {
            Ok(bytes) => {
                known().held.remove(path);
                return (!bytes.is_empty()).then_some(bytes);
            }
            Err(e) if e.kind() == ErrorKind::NotFound => return None,
            Err(_) if tries < 2 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(40));
            }
            Err(e) => {
                hold(path, of, &e);
                return None;
            }
        }
    }
}

fn hold(path: &Path, of: &'static str, why: &Error) {
    if known().held.insert(path.to_path_buf(), of).is_none() {
        let path = path.display();
        tracing::warn!("{path} can't be read or kept, and isn't written over: {why}");
    }
}

/// Whether the file at `path` may be written over: an error where what's in it would be lost.
pub fn may_save(path: &Path) -> std::io::Result<()> {
    match known().held.contains_key(path) {
        true => Err(Error::other("what's in the file couldn't be read")),
        false => Ok(()),
    }
}

/// Whether nothing of the file at `path` was ever left out: it can be read, and no copy is kept of
/// one that couldn't be.
pub fn whole(path: &Path) -> bool {
    may_save(path).is_ok() && (0..COPIES).all(|n| !kept_path(path, n).exists())
}

/// Keep `bytes`, the file at `path` as it was, since not all of it could be read. `of` is whose it
/// is, for the user ("your bots").
pub fn keep(path: &Path, bytes: &[u8], of: &'static str) {
    let copies = (0..COPIES).map(|n| kept_path(path, n));
    if (copies.clone()).any(|kept| std::fs::read(kept).is_ok_and(|k| k == bytes)) {
        return;
    }
    let free = copies.clone().find(|kept| !kept.exists());
    let Some(kept) = free.or(copies.last()) else {
        return;
    };
    match trek_private::write(&kept, bytes) {
        Ok(()) => {
            tracing::warn!("not all of {} could be read: it's kept", path.display());
            known().left_out.insert(of);
        }
        Err(e) => hold(path, of, &e),
    }
}

/// The user deleted what's in the file at `path`: its copies go too.
pub fn forget(path: &Path) {
    for n in 0..COPIES {
        let _ = std::fs::remove_file(kept_path(path, n));
    }
}

/// The file at `path`. Where it isn't a `T`, those of its fields that are one's.
pub fn read<T: DeserializeOwned + Default>(path: &Path, of: &'static str) -> T {
    let Some(bytes) = open(path, of) else {
        return T::default();
    };
    if let Ok(whole) = serde_json::from_slice(&bytes) {
        return whole;
    }
    keep(path, &bytes, of);
    let mut fields: Map<String, Value> = serde_json::from_slice(&bytes).unwrap_or_default();
    fields.retain(|k, v| {
        let alone = Map::from_iter([(k.clone(), v.clone())]);
        serde_json::from_value::<T>(alone.into()).is_ok()
    });
    serde_json::from_value(fields.into()).unwrap_or_default()
}

/// The list in the file at `path`: under `key`, or the file itself without one. Where not all of it
/// can be read, the entries that can.
pub fn read_list<T: DeserializeOwned>(path: &Path, key: Option<&str>, of: &'static str) -> Vec<T> {
    let Some(bytes) = open(path, of) else {
        return vec![];
    };
    let all = match (serde_json::from_slice::<Value>(&bytes), key) {
        (Ok(file), None) => serde_json::from_value(file).ok(),
        // A list that isn't there is an empty one.
        (Ok(Value::Object(mut file)), Some(key)) => {
            let list = file.remove(key).unwrap_or(Value::Array(vec![]));
            serde_json::from_value(list).ok()
        }
        _ => None,
    };
    all.unwrap_or_else(|| {
        keep(path, &bytes, of);
        readable(&bytes, key)
    })
}

/// Each entry of the list in `text`: under `key`, or `text` itself without one. Where the file breaks
/// off or stops being JSON, those before that.
pub fn entries(text: &str, key: Option<&str>) -> Vec<Value> {
    if let Ok(file) = serde_json::from_str::<Value>(text) {
        let list = key.map_or(&file, |key| &file[key]);
        return list.as_array().cloned().unwrap_or_default();
    }
    let within = match key {
        Some(key) => text.split_once(&format!("\"{key}\"")).map(|(_, t)| t),
        None => Some(text),
    };
    let mut rest = within
        .and_then(|t| t.split_once('['))
        .map_or("", |(_, t)| t);
    let mut out = vec![];
    loop {
        rest = rest.trim_start_matches(|c: char| c == ',' || c.is_whitespace());
        let mut values = serde_json::Deserializer::from_str(rest).into_iter::<Value>();
        let Some(Ok(value)) = values.next() else {
            return out;
        };
        rest = &rest[values.byte_offset()..];
        out.push(value);
    }
}

/// [`entries`], those that are a `T`.
pub fn readable<T: DeserializeOwned>(bytes: &[u8], key: Option<&str>) -> Vec<T> {
    let all = entries(&String::from_utf8_lossy(bytes), key);
    all.into_iter()
        .filter_map(|v| T::deserialize(v).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `tell` gives what any test left out, to whoever asks first.
    static ASKS: Mutex<()> = Mutex::new(());

    /// Where only a part can be read, that part is there, and the file as it was stays through the
    /// save that follows.
    #[test]
    fn what_can_be_read_is_used_and_the_file_is_kept() {
        let _asks = ASKS.lock().unwrap_or_else(|e| e.into_inner());
        #[derive(Debug, Default, PartialEq, serde::Deserialize)]
        #[serde(default)]
        struct Record {
            name: String,
            n: u32,
        }
        let dir = std::env::temp_dir().join(format!("trek-unread-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.json");
        let put = |text: &str| std::fs::write(&path, text).unwrap();
        let kept = |n| std::fs::read_to_string(kept_path(&path, n)).ok();
        let list = |key| read_list::<u32>(&path, key, "a test");

        assert!(list(None).is_empty() && kept(0).is_none(), "no file");
        put(r#"{"name":"a","n":1}"#);
        assert_eq!(read::<Record>(&path, "a test").n, 1);
        assert!(list(Some("other")).is_empty());
        assert_eq!(kept(0), None, "nothing is wrong with it");

        let odd = r#"{"name":"a","n":"one"}"#;
        put(odd);
        assert_eq!(read::<Record>(&path, "a test").name, "a");
        put("{}");
        assert_eq!(kept(0).as_deref(), Some(odd));
        assert!(trek_private::is_private(&kept_path(&path, 0)).unwrap());

        for (n, text, key) in [
            (1, "[1, 2, \"x\", 3", None),
            (2, "{\"l\": [1, 2, {}, 3], \"m\": 4}", Some("l")),
        ] {
            put(text);
            assert_eq!(list(key), [1, 2, 3], "{text}");
            assert_eq!(kept(n).as_deref(), Some(text));
        }
        put("{\"n\": 1, \"name\"");
        assert_eq!(read::<Record>(&path, "a test"), Record::default());
        // Each damage has its own copy: the first stays, and the last takes the last one's place.
        assert!(kept(2).unwrap().ends_with("\"name\""));
        assert_eq!(kept(0).as_deref(), Some(odd));
        assert_eq!(kept(3), None);
        put(odd);
        read::<Record>(&path, "a test");
        assert!(kept(2).unwrap().ends_with("\"name\""), "it's kept already");
        assert!(tell().iter().any(|t| t.contains("a test")));
        forget(&path);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A file that's there and can't be read isn't an empty one, nor is one whose copy couldn't be
    /// made gone over: nothing is saved there.
    #[test]
    fn a_file_that_cant_be_read_or_kept_isnt_written_over() {
        let _asks = ASKS.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("trek-held-{}", uuid::Uuid::new_v4()));
        let path = |name: &str| dir.join(name);
        // A folder can't be read as a file, whoever asks.
        std::fs::create_dir_all(path("unreadable.json")).unwrap();
        for n in 0..COPIES {
            std::fs::create_dir_all(kept_path(&path("full.json"), n).join("x")).unwrap();
        }
        std::fs::write(path("full.json"), "[1, 2").unwrap();
        for (name, left) in [
            ("missing.json", vec![]),
            ("unreadable.json", vec![]),
            ("full.json", vec![1, 2]),
        ] {
            assert_eq!(read_list::<u32>(&path(name), None, "a held test"), left);
            assert_eq!(may_save(&path(name)).is_ok(), name == "missing.json");
        }
        let said = |all: Vec<String>| all.iter().filter(|t| t.contains("a held test")).count();
        assert_eq!((said(tell()), said(tell())), (1, 0));
        // Once it can be read again, or kept, it can be saved again.
        std::fs::remove_dir(path("unreadable.json")).unwrap();
        std::fs::write(path("unreadable.json"), "[3]").unwrap();
        assert!(may_save(&path("unreadable.json")).is_err(), "not before");
        std::fs::remove_dir_all(kept_path(&path("full.json"), COPIES - 1)).unwrap();
        for (name, left) in [("unreadable.json", vec![3]), ("full.json", vec![1, 2])] {
            assert_eq!(read_list::<u32>(&path(name), None, "a held test"), left);
            may_save(&path(name)).unwrap();
        }
        // Nor is an empty one damaged.
        std::fs::write(path("empty.json"), "").unwrap();
        assert!(read_list::<u32>(&path("empty.json"), None, "a held test").is_empty());
        assert!(!kept_path(&path("empty.json"), 0).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
