//! The main thread's stacks, taken in the process (`windows`, `linux`): how many and how often,
//! the file they go to and the line that's logged.

use std::path::Path;
use std::time::Duration;

/// How many times the stack is taken, and how far apart: two seconds in all, as `sample` on a Mac.
pub(super) const SAMPLES: usize = 10;
pub(super) const EVERY: Duration = Duration::from_millis(200);
/// Frames kept from each stack, innermost first.
pub(super) const MAX_FRAMES: usize = 96;

/// The samples into `path`, each frame as `name` says it, and the most frequent stack into the log.
pub(super) fn write(path: &Path, stacks: &[Vec<u64>], name: impl Fn(&[u64]) -> Vec<String>) {
    let image = crate::binary_image();
    let text = report(stacks, &image, &name);
    if let Err(e) = std::fs::write(path, &text) {
        tracing::warn!("freeze: couldn't write {} ({e})", path.display());
        return;
    }
    match heaviest(stacks) {
        Some((count, stack)) => {
            let shown = name(&stack[..stack.len().min(12)]);
            tracing::warn!(
                "freeze: the main thread's heaviest stack ({count} of its {} samples) in {image}, innermost first: {}",
                stacks.len(),
                shown.join(" < ")
            );
        }
        None => tracing::warn!("freeze: the main thread's stack couldn't be read"),
    }
}

/// The stack seen most often, and how often.
fn heaviest(stacks: &[Vec<u64>]) -> Option<(usize, Vec<u64>)> {
    let mut best: Option<(usize, &Vec<u64>)> = None;
    for s in stacks {
        let count = stacks.iter().filter(|o| *o == s).count();
        if best.is_none_or(|(c, _)| count > c) {
            best = Some((count, s));
        }
    }
    best.map(|(c, s)| (c, s.clone()))
}

/// The file: each distinct stack with how many samples it was in, most first, then which Trek.
fn report(stacks: &[Vec<u64>], image: &str, name: impl Fn(&[u64]) -> Vec<String>) -> String {
    let mut distinct: Vec<(usize, &Vec<u64>)> = vec![];
    for s in stacks {
        match distinct.iter_mut().find(|(_, d)| *d == s) {
            Some((c, _)) => *c += 1,
            None => distinct.push((1, s)),
        }
    }
    distinct.sort_by_key(|d| std::cmp::Reverse(d.0));
    let mut out = format!(
        "The main thread, {} samples {} ms apart, innermost frame first.\n",
        stacks.len(),
        EVERY.as_millis()
    );
    for (count, stack) in distinct {
        out.push_str(&format!("\n{count} of {}:\n", stacks.len()));
        for (i, frame) in name(stack).into_iter().enumerate() {
            out.push_str(&format!("  {i:>2} {frame}\n"));
        }
    }
    out.push_str(&format!("\nTrek: {image}\n"));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_report_puts_the_most_seen_stack_first() {
        let stacks = vec![vec![1, 2], vec![3, 4], vec![3, 4]];
        assert_eq!(heaviest(&stacks), Some((2, vec![3, 4])));
        let text = report(&stacks, "Trek 1.0 (x86_64)", |s| {
            s.iter().map(|f| format!("m+{f:#x}")).collect()
        });
        let first = text.find("2 of 3").unwrap();
        let second = text.find("1 of 3").unwrap();
        assert!(first < second, "{text}");
        assert!(
            text.contains("m+0x3") && text.ends_with("Trek: Trek 1.0 (x86_64)\n"),
            "{text}"
        );
    }
}
