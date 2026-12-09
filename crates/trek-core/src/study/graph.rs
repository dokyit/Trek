//! A topic's concept map read in full, for Trek's map view: the claims (propositions the learner
//! now holds), the links between them (premises that jointly give a conclusion, with the reason),
//! the cue cards written against claims and the practice log. The tutor writes `map/<slug>.md`
//! by hand, so the reader takes what it finds: `*` bullets as well as `-`, `->` as well as `→`,
//! `**c1**` or plain `c1:` ids.

use std::cmp::Ordering;
use std::path::Path;

/// One proposition on the map.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Claim {
    /// Its id on the map: `c1`.
    pub id: String,
    /// The claim itself, without its `(needs …)` and `[from: …]` notes.
    pub text: String,
    /// The claims it rests on (`needs c1, c2`); may name another map's claim, `other-slug#c4`.
    pub needs: Vec<String>,
    /// The threads it came from (`[from: …]`).
    pub from: Vec<String>,
}

/// A reasoning step: the premises jointly give the conclusion.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Link {
    pub from: Vec<String>,
    /// A claim on this map, or on another one: `other-slug#c4`.
    pub to: String,
    /// Why the premises give it.
    pub why: String,
}

/// A cue card written against a claim.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Card {
    pub claim: String,
    pub question: String,
    pub answer: String,
}

/// How a practice attempt went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Solved,
    SolvedWithHints,
    MovedOn,
    GaveUp,
    NotYet,
    /// Not one of the words above.
    Other,
}

impl Outcome {
    pub fn label(self) -> &'static str {
        match self {
            Outcome::Solved => "Solved",
            Outcome::SolvedWithHints => "Solved with hints",
            Outcome::MovedOn => "Moved on",
            Outcome::GaveUp => "Gave up",
            Outcome::NotYet => "Not yet",
            Outcome::Other => "Other",
        }
    }

    /// The outcome a field starts with, and what's left after its words.
    fn parse(field: &str) -> Option<(Outcome, &str)> {
        const WORDS: &[(&str, Outcome)] = &[
            ("solved with hints", Outcome::SolvedWithHints),
            ("solved with hint", Outcome::SolvedWithHints),
            ("solved", Outcome::Solved),
            ("moved on", Outcome::MovedOn),
            ("gave up", Outcome::GaveUp),
            ("gives up", Outcome::GaveUp),
            ("not yet", Outcome::NotYet),
        ];
        let lower = field.to_ascii_lowercase();
        WORDS.iter().find_map(|(word, outcome)| {
            let rest = lower.strip_prefix(word)?;
            // A whole word: "solved" but not "solvedx".
            if rest.chars().next().is_some_and(|c| c.is_alphanumeric()) {
                return None;
            }
            Some((*outcome, &field[word.len()..]))
        })
    }
}

/// What kind of slip a miss was.
const MISSES: &[&str] = &[
    "cue miss",
    "discrimination",
    "execution",
    "careless",
    "misconception",
];

/// One problem logged under Practice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attempt {
    /// As written: `2026-11-28`.
    pub date: String,
    /// The claims it practised.
    pub targets: Vec<String>,
    pub outcome: Outcome,
    /// The hint rung reached, `(R0)`…`(R5)`.
    pub rung: Option<u8>,
    /// The kind of miss: `cue miss`, `discrimination`, `execution`, `careless`, `misconception`.
    pub miss: Option<String>,
    pub note: String,
}

/// A topic's concept map.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Map {
    pub title: String,
    /// The file's name without `.md`.
    pub slug: String,
    pub claims: Vec<Claim>,
    pub links: Vec<Link>,
    pub cards: Vec<Card>,
    pub practice: Vec<Attempt>,
}

#[derive(PartialEq)]
enum Section {
    Other,
    Claims,
    Links,
    Cards,
    Practice,
}

/// Read a map's text. `slug` names it; the title is the `# heading`, else the slug in words.
pub fn parse(text: &str, slug: &str) -> Map {
    let mut map = Map {
        slug: slug.to_string(),
        ..Map::default()
    };
    let mut title = None;
    let mut section = Section::Other;
    let mut unnamed = 0;
    for line in text.trim_start_matches('\u{feff}').lines() {
        let line = line.trim();
        if let Some(h) = line.strip_prefix("# ") {
            title.get_or_insert_with(|| h.trim().to_string());
            continue;
        }
        if let Some(h) = line.strip_prefix("## ") {
            let h = h.trim().trim_end_matches(':').to_lowercase();
            section = match h.as_str() {
                "claims" | "claim" => Section::Claims,
                "links" | "link" => Section::Links,
                "cards" | "card" | "cues" => Section::Cards,
                "practice" | "practise" => Section::Practice,
                _ => Section::Other,
            };
            continue;
        }
        let Some(item) = bullet(line) else {
            continue;
        };
        match section {
            Section::Claims => {
                let (id, rest) = match lead_id(item) {
                    Some(found) => found,
                    None => {
                        unnamed += 1;
                        // No id of its own: one no written id can take (ids have no `#`).
                        (format!("#{unnamed}"), item)
                    }
                };
                let (text, needs, from) = claim_notes(rest);
                if !text.is_empty() {
                    map.claims.push(Claim {
                        id,
                        text,
                        needs,
                        from,
                    });
                }
            }
            Section::Links => map.links.extend(link(item)),
            Section::Cards => map.cards.extend(card(item)),
            Section::Practice => map.practice.push(attempt(item)),
            Section::Other => {}
        }
    }
    map.title = title
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| slug.replace(['-', '_'], " "));
    map
}

/// Read the map at `path`.
pub fn read(path: &Path) -> Option<Map> {
    let text = std::fs::read_to_string(path).ok()?;
    let slug = path.file_stem()?.to_string_lossy().into_owned();
    Some(parse(&text, &slug))
}

/// Every map in the study folder `dir` (`map/*.md`), the most recently changed first.
pub fn all(dir: &Path) -> Vec<Map> {
    let Ok(entries) = std::fs::read_dir(super::map_dir(dir)) else {
        return vec![];
    };
    let mut out: Vec<(i64, Map)> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("md")))
        .filter_map(|path| {
            let map = read(&path)?;
            Some((modified_ms(&path), map))
        })
        .collect();
    out.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.title.cmp(&b.1.title)));
    out.into_iter().map(|(_, m)| m).collect()
}

/// When `path` last changed (ms since the epoch; 0 when unknown).
pub(super) fn modified_ms(path: &Path) -> i64 {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_millis() as i64)
}

impl Map {
    /// The index of the claim `id` names on this map (`c3`, or `<this slug>#c3`).
    pub fn index_of(&self, id: &str) -> Option<usize> {
        let id = id.trim();
        let id = match id.split_once('#') {
            Some((slug, local)) if slug == self.slug => local,
            Some(_) => return None,
            None => id,
        };
        self.claims.iter().position(|c| c.id == id).or_else(|| {
            self.claims
                .iter()
                .position(|c| c.id.eq_ignore_ascii_case(id))
        })
    }

    /// Whether `id` is another map's claim.
    fn is_foreign(&self, id: &str) -> bool {
        id.split_once('#')
            .is_some_and(|(slug, _)| !slug.is_empty() && slug != self.slug)
    }

    /// Premise → conclusion pairs of claim indexes, from both `needs` and this map's links, each
    /// once and none from a claim to itself.
    pub fn edges(&self) -> Vec<(usize, usize)> {
        let mut out = vec![];
        let mut push = |a: usize, b: usize| {
            if a != b && !out.contains(&(a, b)) {
                out.push((a, b));
            }
        };
        for (i, claim) in self.claims.iter().enumerate() {
            for need in &claim.needs {
                if let Some(j) = self.index_of(need) {
                    push(j, i);
                }
            }
        }
        for link in &self.links {
            let Some(to) = self.index_of(&link.to) else {
                continue;
            };
            for from in &link.from {
                if let Some(f) = self.index_of(from) {
                    push(f, to);
                }
            }
        }
        out
    }

    /// Where this map reaches another: each local claim with the other map's claim it's linked
    /// to (`gradient-descent#c4`), whichever way the link goes, each pair once.
    pub fn external(&self) -> Vec<(usize, String)> {
        let mut out: Vec<(usize, String)> = vec![];
        let mut push = |i: usize, r: &str| {
            let r = r.trim().to_string();
            if !out.iter().any(|(j, s)| *j == i && *s == r) {
                out.push((i, r));
            }
        };
        for (i, claim) in self.claims.iter().enumerate() {
            for need in claim.needs.iter().filter(|n| self.is_foreign(n)) {
                push(i, need);
            }
        }
        for link in &self.links {
            if self.is_foreign(&link.to) {
                for f in link.from.iter().filter_map(|f| self.index_of(f)) {
                    push(f, &link.to);
                }
            } else if let Some(to) = self.index_of(&link.to) {
                for from in link.from.iter().filter(|f| self.is_foreign(f)) {
                    push(to, from);
                }
            }
        }
        out
    }

    /// The claims in layers for drawing top to bottom: a claim sits one layer below the deepest
    /// claim it rests on, so roots are in the first. A cycle is broken at the link that closes it,
    /// walking from the roots (then the claims in order), so the same map always lays out the
    /// same. Within a layer claims are ordered by where their premises sit (fewer crossings),
    /// then by id.
    pub fn layers(&self) -> Vec<Vec<usize>> {
        let n = self.claims.len();
        if n == 0 {
            return vec![];
        }
        let mut out_edges = vec![vec![]; n];
        let mut indegree = vec![0usize; n];
        for (a, b) in self.edges() {
            out_edges[a].push(b);
            indegree[b] += 1;
        }
        for list in &mut out_edges {
            list.sort_unstable();
        }

        // Drop the edges that close a cycle: a depth-first walk keeps the rest.
        #[derive(Clone, Copy, PartialEq)]
        enum Mark {
            New,
            Open,
            Done,
        }
        fn walk(
            v: usize,
            out_edges: &[Vec<usize>],
            marks: &mut [Mark],
            kept: &mut Vec<Vec<usize>>,
        ) {
            marks[v] = Mark::Open;
            for &w in &out_edges[v] {
                match marks[w] {
                    Mark::Open => {} // closes a cycle
                    Mark::Done => kept[v].push(w),
                    Mark::New => {
                        kept[v].push(w);
                        walk(w, out_edges, marks, kept);
                    }
                }
            }
            marks[v] = Mark::Done;
        }
        let mut marks = vec![Mark::New; n];
        let mut kept: Vec<Vec<usize>> = vec![vec![]; n];
        let starts = (0..n)
            .filter(|&v| indegree[v] == 0)
            .chain((0..n).filter(|&v| indegree[v] != 0));
        for v in starts {
            if marks[v] == Mark::New {
                walk(v, &out_edges, &mut marks, &mut kept);
            }
        }

        // Longest path from the roots, in topological order.
        let mut parents: Vec<Vec<usize>> = vec![vec![]; n];
        let mut remaining = vec![0usize; n];
        for (v, list) in kept.iter().enumerate() {
            for &w in list {
                parents[w].push(v);
                remaining[w] += 1;
            }
        }
        let mut depth = vec![0usize; n];
        let mut ready: std::collections::BTreeSet<usize> =
            (0..n).filter(|&v| remaining[v] == 0).collect();
        while let Some(v) = ready.pop_first() {
            for &w in &kept[v] {
                depth[w] = depth[w].max(depth[v] + 1);
                remaining[w] -= 1;
                if remaining[w] == 0 {
                    ready.insert(w);
                }
            }
        }

        let height = depth.iter().max().map_or(0, |d| d + 1);
        let mut layers: Vec<Vec<usize>> = vec![vec![]; height];
        for v in 0..n {
            layers[depth[v]].push(v);
        }
        // Where each placed claim sits across its layer, 0 to 1.
        let mut at = vec![0f64; n];
        for layer in &mut layers {
            let mut keyed: Vec<(f64, usize)> = layer
                .iter()
                .map(|&v| {
                    let p = &parents[v];
                    let bary = if p.is_empty() {
                        0.0
                    } else {
                        p.iter().map(|&u| at[u]).sum::<f64>() / p.len() as f64
                    };
                    (bary, v)
                })
                .collect();
            keyed.sort_by(|a, b| {
                a.0.total_cmp(&b.0)
                    .then_with(|| natural(&self.claims[a.1].id, &self.claims[b.1].id))
                    .then(a.1.cmp(&b.1))
            });
            *layer = keyed.into_iter().map(|(_, v)| v).collect();
            let len = layer.len() as f64;
            for (i, &v) in layer.iter().enumerate() {
                at[v] = (i as f64 + 0.5) / len;
            }
        }
        layers
    }

    /// The practice attempts that targeted `claim`.
    pub fn attempts_for(&self, claim: &str) -> Vec<&Attempt> {
        self.practice
            .iter()
            .filter(|a| a.targets.iter().any(|t| same_id(t, claim)))
            .collect()
    }

    /// The cue cards written against `claim`.
    pub fn cards_for(&self, claim: &str) -> Vec<&Card> {
        self.cards
            .iter()
            .filter(|c| same_id(&c.claim, claim))
            .collect()
    }
}

/// Claims whose text holds every word of `query` (any case), as (map, claim) indexes, the most
/// hits first.
pub fn search(maps: &[Map], query: &str) -> Vec<(usize, usize)> {
    let terms: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    if terms.is_empty() {
        return vec![];
    }
    let mut found: Vec<(usize, usize, usize)> = vec![];
    for (m, map) in maps.iter().enumerate() {
        for (c, claim) in map.claims.iter().enumerate() {
            let text = claim.text.to_lowercase();
            let counts: Vec<usize> = terms
                .iter()
                .map(|t| text.matches(t.as_str()).count())
                .collect();
            if counts.iter().all(|&n| n > 0) {
                found.push((counts.iter().sum(), m, c));
            }
        }
    }
    found.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    found.into_iter().map(|(_, m, c)| (m, c)).collect()
}

fn same_id(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}

/// Ids compared with their numbers as numbers: `c2` before `c10`.
fn natural(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (a.peek().copied(), b.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let (x, y) = (number(&mut a), number(&mut b));
                let (tx, ty) = (x.trim_start_matches('0'), y.trim_start_matches('0'));
                let order = tx.len().cmp(&ty.len()).then_with(|| tx.cmp(ty));
                if order != Ordering::Equal {
                    return order;
                }
            }
            (Some(x), Some(y)) => {
                if x != y {
                    return x.cmp(&y);
                }
                a.next();
                b.next();
            }
        }
    }
}

/// The run of digits `it` is at.
fn number(it: &mut std::iter::Peekable<std::str::Chars<'_>>) -> String {
    let mut s = String::new();
    while let Some(c) = it.peek().copied().filter(char::is_ascii_digit) {
        s.push(c);
        it.next();
    }
    s
}

/// A list item's text: `- x`, `* x`, `+ x`.
fn bullet(line: &str) -> Option<&str> {
    ["- ", "* ", "+ "]
        .iter()
        .find_map(|b| line.strip_prefix(b))
        .map(str::trim)
}

/// Whether `s` looks like a plain claim id: letters then a number (`c1`, `k12`, `p3a`).
fn plain_id(s: &str) -> bool {
    s.len() <= 16
        && s.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
        && s.chars().any(|c| c.is_ascii_digit())
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// The id an item starts with and the rest: `**c1** text`, `**c1:** text`, `**c1**: text`,
/// `c1: text`, `` `c1` text``.
fn lead_id(item: &str) -> Option<(String, &str)> {
    for mark in ["**", "__", "`"] {
        if let Some(rest) = item.strip_prefix(mark) {
            let end = rest.find(mark)?;
            let id = rest[..end].trim().trim_end_matches([':', '.']).trim();
            if id.is_empty() || id.len() > 24 || id.contains(char::is_whitespace) {
                return None;
            }
            let rest = rest[end + mark.len()..].trim_start();
            let rest = rest
                .strip_prefix(':')
                .or_else(|| rest.strip_prefix('.'))
                .or_else(|| rest.strip_prefix('—'))
                .unwrap_or(rest);
            return Some((id.to_string(), rest.trim()));
        }
    }
    let (head, rest) = item.split_once(':')?;
    let head = head.trim();
    plain_id(head).then(|| (head.to_string(), rest.trim()))
}

/// Split ids written as `c1, c2`, `c1 and c2`, `c1 + c2`.
fn ids(s: &str) -> Vec<String> {
    s.split([',', '+', '&', ';'])
        .flat_map(|part| part.split(" and "))
        .flat_map(str::split_whitespace)
        .map(|id| id.trim_matches(|c| matches!(c, '*' | '`' | '_' | '.' | ':')))
        .filter(|id| !id.is_empty() && *id != "and")
        .map(str::to_string)
        .collect()
}

/// A claim's text with its `(needs …)` and `[from: …]` notes taken off the end (either order).
fn claim_notes(rest: &str) -> (String, Vec<String>, Vec<String>) {
    let mut text = rest.trim();
    let mut needs = vec![];
    let mut from = vec![];
    loop {
        let t = text.trim_end_matches('.').trim_end();
        if let Some(inner) = t.strip_suffix(']')
            && let Some(open) = inner.rfind('[')
        {
            let note = inner[open + 1..].trim();
            if note.to_ascii_lowercase().starts_with("from") {
                let list = note[4..].trim_start().trim_start_matches(':');
                from.splice(0..0, ids(list));
                text = t[..open].trim_end();
                continue;
            }
        }
        if let Some(inner) = t.strip_suffix(')')
            && let Some(open) = inner.rfind('(')
        {
            let note = inner[open + 1..].trim();
            let lower = note.to_ascii_lowercase();
            if let Some(word) = ["needs", "need"].into_iter().find(|w| lower.starts_with(w)) {
                let list = note[word.len()..].trim_start().trim_start_matches(':');
                needs.splice(0..0, ids(list));
                text = t[..open].trim_end();
                continue;
            }
        }
        break;
    }
    (text.to_string(), needs, from)
}

/// `c1, c2 → c3: why`.
fn link(item: &str) -> Option<Link> {
    let (lhs, rhs) = ["→", "->", "⇒", "=>", "⟶"]
        .iter()
        .filter_map(|arrow| item.find(arrow).map(|at| (at, arrow.len())))
        .min_by_key(|(at, _)| *at)
        .map(|(at, len)| (&item[..at], &item[at + len..]))?;
    let from = ids(lhs);
    let rhs = rhs.trim();
    let (target, why) = match rhs.split_once(':') {
        Some((t, why)) if !t.trim().contains(char::is_whitespace) => (t, why),
        _ => rhs.split_once(char::is_whitespace).unwrap_or((rhs, "")),
    };
    let to = target
        .trim()
        .trim_matches(|c| matches!(c, '*' | '`' | '.' | ','))
        .to_string();
    if from.is_empty() || to.is_empty() {
        return None;
    }
    Some(Link {
        from,
        to,
        why: why.trim().trim_start_matches(['—', '-']).trim().to_string(),
    })
}

/// `**c2** Q: … A: …`.
fn card(item: &str) -> Option<Card> {
    let (claim, rest) = lead_id(item).unwrap_or_default();
    let rest = if claim.is_empty() { item } else { rest };
    let rest = rest
        .replace("**Q:**", "Q:")
        .replace("**A:**", "A:")
        .replace("**Q**:", "Q:")
        .replace("**A**:", "A:");
    let rest = rest.trim();
    let body = rest.strip_prefix("Q:").unwrap_or(rest);
    let answer_at = body
        .match_indices("A:")
        .find(|(at, _)| *at == 0 || body[..*at].ends_with(char::is_whitespace))
        .map(|(at, _)| at);
    let (question, answer) = match answer_at {
        Some(at) => (&body[..at], &body[at + 2..]),
        None => (body, ""),
    };
    let question = question.trim().to_string();
    (!question.is_empty()).then(|| Card {
        claim,
        question,
        answer: answer.trim().to_string(),
    })
}

/// `2026-11-28 · c1, c3 · solved with hints (R2) · cue miss · note`.
fn attempt(item: &str) -> Attempt {
    let fields: Vec<&str> = item
        .split(['·', '|'])
        .map(str::trim)
        .filter(|f| !f.is_empty())
        .collect();
    let mut rest = fields.as_slice();
    let mut date = String::new();
    if let Some(first) = rest.first()
        && first.chars().next().is_some_and(|c| c.is_ascii_digit())
    {
        date = first.to_string();
        rest = &rest[1..];
    }
    let mut attempt = Attempt {
        date,
        targets: vec![],
        outcome: Outcome::Other,
        rung: None,
        miss: None,
        note: String::new(),
    };
    let found = rest
        .iter()
        .enumerate()
        .find_map(|(i, f)| Outcome::parse(f).map(|(o, tail)| (i, o, tail)));
    let after = match found {
        Some((i, outcome, tail)) => {
            attempt.outcome = outcome;
            attempt.targets = rest[..i].iter().flat_map(|f| ids(f)).collect();
            attempt.rung = rung(tail);
            &rest[i + 1..]
        }
        None => {
            if let Some(first) = rest.first() {
                attempt.targets = ids(first);
            }
            rest.get(1..).unwrap_or(&[])
        }
    };
    let mut after = after;
    if let Some(first) = after.first() {
        let lower = first.trim_end_matches('.').to_ascii_lowercase();
        if let Some(miss) = MISSES.iter().find(|m| lower == **m) {
            attempt.miss = Some(miss.to_string());
            after = &after[1..];
        }
    }
    attempt.note = after.join(" · ");
    attempt
}

/// The hint rung in what follows an outcome: `(R2)`, `R2`.
fn rung(tail: &str) -> Option<u8> {
    let t = tail.trim().trim_start_matches('(');
    let t = t.strip_prefix('R').or_else(|| t.strip_prefix('r'))?;
    let digit = t.chars().next()?.to_digit(10)?;
    Some(digit as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAP: &str = "# Transformers\n\n## Claims\n\
- **c1** Each row of X is one token's vector. [from: t-1]\n\
- **c2** Softmax makes each row of weights sum to 1.\n\
- **c3** Self-attention mixes positions; per-position layers don't. (needs c1, c2) [from: t-1, t-2]\n\
* c4: Scaling by √d keeps the softmax from saturating. [from: t-2] (needs c2)\n\n\
## Links\n\
- c1, c2 → c3: the only place rows influence each other is the weighted sum.\n\
- c3 -> gradient-descent#c4: across maps\n\
- not a link\n\n\
## Cards\n\
- **c2** Q: What do one query's attention weights add up to, and why? A: 1 — softmax makes them positive and normalises each row.\n\
- **c2** Q: Why can't an attention weight be negative? A: softmax exponentiates each score.\n\n\
## Practice\n\
- 2026-11-28 · c1, c3 · solved with hints (R2) · cue miss · mixed up rows and columns.\n\
- 2026-11-30 · c4 · not yet · thought scaling changed the ranking.\n\
- 2026-10-28 · c1 · solved\n";

    #[test]
    fn a_map_is_read_in_full() {
        let map = parse(MAP, "transformers");
        assert_eq!(map.title, "Transformers");
        let ids: Vec<_> = map.claims.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, ["c1", "c2", "c3", "c4"]);
        assert_eq!(map.claims[0].text, "Each row of X is one token's vector.");
        assert_eq!(map.claims[0].from, ["t-1"]);
        let c3 = &map.claims[2];
        assert_eq!(
            c3.text,
            "Self-attention mixes positions; per-position layers don't."
        );
        assert_eq!(c3.needs, ["c1", "c2"]);
        assert_eq!(c3.from, ["t-1", "t-2"]);
        // The notes in the other order, on a `*` bullet with a plain id.
        let c4 = &map.claims[3];
        assert_eq!(c4.text, "Scaling by √d keeps the softmax from saturating.");
        assert_eq!(
            (c4.needs.as_slice(), c4.from.as_slice()),
            (&["c2".to_string()][..], &["t-2".to_string()][..])
        );

        assert_eq!(map.links.len(), 2);
        assert_eq!(map.links[0].from, ["c1", "c2"]);
        assert_eq!(map.links[0].to, "c3");
        assert_eq!(
            map.links[0].why,
            "the only place rows influence each other is the weighted sum."
        );
        assert_eq!(map.links[1].to, "gradient-descent#c4");
        assert_eq!(map.links[1].why, "across maps");

        assert_eq!(map.cards.len(), 2);
        assert_eq!(map.cards[0].claim, "c2");
        assert_eq!(
            map.cards[0].question,
            "What do one query's attention weights add up to, and why?"
        );
        assert_eq!(
            map.cards[0].answer,
            "1 — softmax makes them positive and normalises each row."
        );
        assert_eq!(map.cards_for("c2").len(), 2);
        assert!(map.cards_for("c1").is_empty());

        let p = &map.practice;
        assert_eq!(p.len(), 3);
        assert_eq!(p[0].date, "2026-11-28");
        assert_eq!(p[0].targets, ["c1", "c3"]);
        assert_eq!(p[0].outcome, Outcome::SolvedWithHints);
        assert_eq!(p[0].rung, Some(2));
        assert_eq!(p[0].miss.as_deref(), Some("cue miss"));
        assert_eq!(p[0].note, "mixed up rows and columns.");
        assert_eq!(p[1].outcome, Outcome::NotYet);
        assert_eq!((p[1].rung, p[1].miss.as_deref()), (None, None));
        assert_eq!(p[1].note, "thought scaling changed the ranking.");
        assert_eq!(p[2].outcome, Outcome::Solved);
        assert_eq!(map.attempts_for("c1").len(), 2);
        assert_eq!(map.attempts_for("C4").len(), 1);
    }

    #[test]
    fn windows_line_endings_and_a_missing_heading_read_the_same() {
        let crlf = MAP.replace('\n', "\r\n");
        let a = parse(&crlf, "transformers");
        assert_eq!(a, parse(MAP, "transformers"));
        assert_eq!(a.claims[3].from, ["t-2"]);

        let bare = parse(
            "## Claims\r\n- **c1:** Rows are tokens.\r\n",
            "self-attention_basics",
        );
        assert_eq!(bare.title, "self attention basics");
        assert_eq!(bare.claims[0].id, "c1");
        assert_eq!(bare.claims[0].text, "Rows are tokens.");
        assert_eq!(
            parse("", "x"),
            Map {
                title: "x".into(),
                slug: "x".into(),
                ..Map::default()
            }
        );
    }

    #[test]
    fn loose_writing_is_still_read() {
        let text = "\u{feff}# Größe und Maß — 量子\n\n## claims:\n\
- **c1**: Plain id with a colon after the bold.\n\
- k2: A plain id.\n\
- Note: not an id, so the claim gets one of Trek's.\n\
- `c5` Code-marked id (needs: k2 and c1).\n\
## Links\n\
- c1 + k2 => c5 — because.\n\
- **c1** ⇒ **k2**\n\
## Cards\n\
- **c1** **Q:** Bold markers? **A:** Fine.\n\
- No claim Q: Just a question\n\
## Practice\n\
- 2026-12-01 | c5 | gave up | misconception | thought it was linear\n\
- 2026-12-02 · c1 · shrugged\n\
- c1 · moved on (R4)\n";
        let map = parse(text, "x");
        assert_eq!(map.title, "Größe und Maß — 量子");
        let ids: Vec<_> = map.claims.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, ["c1", "k2", "#1", "c5"]);
        assert_eq!(
            map.claims[2].text,
            "Note: not an id, so the claim gets one of Trek's."
        );
        assert_eq!(map.claims[3].needs, ["k2", "c1"]);
        assert_eq!(map.claims[3].text, "Code-marked id");
        assert_eq!(map.links[0].from, ["c1", "k2"]);
        assert_eq!(map.links[0].to, "c5");
        assert_eq!(map.links[0].why, "because.");
        assert_eq!(
            (map.links[1].from.as_slice(), map.links[1].to.as_str()),
            (&["c1".to_string()][..], "k2")
        );
        assert_eq!(map.cards[0].question, "Bold markers?");
        assert_eq!(map.cards[0].answer, "Fine.");
        assert_eq!(map.cards[1].claim, "");
        assert_eq!(map.cards[1].question, "No claim Q: Just a question");
        assert_eq!(map.cards[1].answer, "");
        let p = &map.practice;
        assert_eq!(
            (p[0].outcome, p[0].miss.as_deref()),
            (Outcome::GaveUp, Some("misconception"))
        );
        assert_eq!(p[0].note, "thought it was linear");
        assert_eq!(
            (p[1].outcome, p[1].targets.as_slice()),
            (Outcome::Other, &["c1".to_string()][..])
        );
        assert_eq!(p[1].note, "shrugged");
        assert_eq!(
            (p[2].date.as_str(), p[2].outcome, p[2].rung),
            ("", Outcome::MovedOn, Some(4))
        );
    }

    #[test]
    fn edges_come_from_needs_and_links_once_each() {
        let map = parse(MAP, "transformers");
        // c3 needs c1, c2 (and the link says so again); c4 needs c2.
        assert_eq!(map.edges(), [(0, 2), (1, 2), (1, 3)]);
        let looped = parse(
            "## Claims\n- **a1** x (needs a1)\n## Links\n- a1 → a1: itself\n",
            "l",
        );
        assert!(looped.edges().is_empty());
        // Its own slug counts as local.
        let own = parse(
            "## Claims\n- **c1** x\n- **c2** y\n## Links\n- c1 → own#c2\n",
            "own",
        );
        assert_eq!(own.edges(), [(0, 1)]);
        assert!(own.external().is_empty());
    }

    #[test]
    fn links_across_maps_are_listed_both_ways() {
        let text = "## Claims\n- **c1** x\n- **c2** y (needs calculus#c9)\n\
                    ## Links\n- c1 → gradient-descent#c4: across\n- linear-algebra#c2, c1 → c2: in\n- nowhere → c1\n";
        let map = parse(text, "here");
        assert_eq!(
            map.external(),
            [
                (1, "calculus#c9".to_string()),
                (0, "gradient-descent#c4".to_string()),
                (1, "linear-algebra#c2".to_string()),
            ]
        );
        assert_eq!(map.edges(), [(0, 1)]);
    }

    #[test]
    fn layers_put_each_claim_below_its_deepest_premise() {
        let map = parse(MAP, "transformers");
        assert_eq!(map.layers(), [vec![0, 1], vec![2, 3]]);
        // A chain and a shortcut: c3 sits below c2, not beside it.
        let chain = parse(
            "## Claims\n- **c1** a\n- **c2** b (needs c1)\n- **c3** c (needs c1, c2)\n",
            "chain",
        );
        assert_eq!(chain.layers(), [vec![0], vec![1], vec![2]]);
        assert!(parse("", "e").layers().is_empty());
    }

    #[test]
    fn layers_order_a_layer_by_its_parents_then_id() {
        // c10 and c2 are roots (c2 first by number); their children cross unless reordered.
        let map = parse(
            "## Claims\n- **c10** root b\n- **c2** root a\n- **c3** under b (needs c10)\n- **c4** under a (needs c2)\n",
            "order",
        );
        assert_eq!(map.layers(), [vec![1, 0], vec![3, 2]]);
    }

    #[test]
    fn cycles_are_broken_the_same_way_every_time() {
        // c1 → c2 → c3 → c1, with c0 a root into c1.
        let text = "## Claims\n- **c0** root\n- **c1** a (needs c0, c3)\n- **c2** b (needs c1)\n- **c3** c (needs c2)\n";
        let map = parse(text, "cycle");
        let layers = map.layers();
        assert_eq!(layers, [vec![0], vec![1], vec![2], vec![3]]);
        assert_eq!(layers, map.layers());
        // A cycle with no root at all still lays out every claim once.
        let ring = parse(
            "## Claims\n- **c1** a (needs c2)\n- **c2** b (needs c1)\n",
            "ring",
        );
        assert_eq!(ring.layers(), [vec![0], vec![1]]);
    }

    #[test]
    fn search_needs_every_term_and_ranks_by_hits() {
        let maps = vec![
            parse(MAP, "transformers"),
            parse(
                "## Claims\n- **c1** Softmax softmax SOFTMAX row.\n- **c2** Nothing here.\n",
                "softmax",
            ),
        ];
        assert_eq!(search(&maps, "softmax row"), [(1, 0), (0, 1)]);
        assert_eq!(search(&maps, "SOFTMAX"), [(1, 0), (0, 1), (0, 3)]);
        assert!(search(&maps, "softmax zebra").is_empty());
        assert!(search(&maps, "   ").is_empty());
    }

    #[test]
    fn maps_are_read_from_the_folder_newest_first() {
        let dir = std::env::temp_dir().join(format!("trek-study-{}", uuid::Uuid::new_v4()));
        assert!(all(&dir).is_empty());
        let maps = super::super::map_dir(&dir);
        std::fs::create_dir_all(&maps).unwrap();
        std::fs::write(maps.join("old-one.md"), "## Claims\n- **c1** x\n").unwrap();
        std::fs::write(maps.join("notes.txt"), "not a map").unwrap();
        let old = std::fs::File::options()
            .write(true)
            .open(maps.join("old-one.md"))
            .unwrap();
        old.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000))
            .unwrap();
        std::fs::write(maps.join("new.md"), MAP).unwrap();
        let found = all(&dir);
        assert_eq!(
            found
                .iter()
                .map(|m| (m.slug.as_str(), m.title.as_str()))
                .collect::<Vec<_>>(),
            [("new", "Transformers"), ("old-one", "old one")]
        );
        assert_eq!(read(&maps.join("new.md")).unwrap().claims.len(), 4);
        assert!(read(&maps.join("missing.md")).is_none());
        let _ = std::fs::remove_dir_all(dir);
    }
}
