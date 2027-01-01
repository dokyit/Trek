//! Which of a transcript's rows changed since the list was last told of them. The list keeps each
//! row's height by where the row is, so a row that comes or goes in the middle (a pull request's
//! card moving down to the command that spoke of it) has to be said to have, or every row after
//! it is taken for its neighbour and the page jumps.

use std::{
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
    ops::Range,
};

/// What tells a row from the others: its item, and which part of it, for one drawn in several.
pub(super) fn row_id(item: Option<&str>, part: usize) -> u64 {
    let mut hash = DefaultHasher::new();
    (item, part).hash(&mut hash);
    hash.finish()
}

/// The stretches that differ between two lists of rows, first to last: where each was, and where
/// it is now. Every row outside them is the same row, in the same order. When rows changed
/// places, the most that can stay do.
pub(super) fn changes(old: &[u64], new: &[u64]) -> Vec<(Range<usize>, Range<usize>)> {
    let front = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let back = old[front..]
        .iter()
        .rev()
        .zip(new[front..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let (old_end, new_end) = (old.len() - back, new.len() - back);
    let mut out = vec![];
    let (mut o, mut n) = (front, front);
    let mut upto = |to_o: usize, to_n: usize| {
        if to_o > o || to_n > n {
            out.push((o..to_o, n..to_n));
        }
        (o, n) = (to_o + 1, to_n + 1);
    };
    for (at_old, at_new) in kept(&old[front..old_end], &new[front..new_end]) {
        upto(front + at_old, front + at_new);
    }
    upto(old_end, new_end);
    out
}

/// The longest run of rows in both lists in the same order, as (place in `old`, place in `new`).
fn kept(old: &[u64], new: &[u64]) -> Vec<(usize, usize)> {
    if old.is_empty() || new.is_empty() {
        return vec![];
    }
    let was: HashMap<u64, usize> = old.iter().enumerate().map(|(ix, id)| (*id, ix)).collect();
    let both: Vec<(usize, usize)> = new
        .iter()
        .enumerate()
        .filter_map(|(ix, id)| Some((*was.get(id)?, ix)))
        .collect();
    // `ends[n]`: the row of `both` that ends the run of n + 1 rows reaching least far down.
    let mut ends: Vec<usize> = vec![];
    let mut before: Vec<Option<usize>> = vec![None; both.len()];
    for (ix, (place, _)) in both.iter().enumerate() {
        let at = ends.partition_point(|e| both[*e].0 < *place);
        before[ix] = at.checked_sub(1).map(|b| ends[b]);
        match ends.get_mut(at) {
            Some(end) => *end = ix,
            None => ends.push(ix),
        }
    }
    let mut run = vec![];
    let mut next = ends.last().copied();
    while let Some(ix) = next {
        run.push(both[ix]);
        next = before[ix];
    }
    run.reverse();
    run
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The changes, checked by making them: `old` becomes `new`.
    fn made(old: &[u64], new: &[u64]) -> Vec<(Range<usize>, Range<usize>)> {
        let found = changes(old, new);
        let mut list = old.to_vec();
        for (was, now) in found.iter().rev() {
            list.splice(was.clone(), new[now.clone()].iter().copied());
        }
        assert_eq!(list, new);
        found
    }

    #[test]
    fn rows_that_stay_are_left_alone() {
        assert_eq!(made(&[1, 2, 3], &[1, 2, 3]), []);
        assert_eq!(made(&[], &[]), []);
        assert_eq!(made(&[1, 2], &[1, 2, 3]), [(2..2, 2..3)]);
        assert_eq!(made(&[1, 2, 3], &[1]), [(1..3, 1..1)]);
        assert_eq!(made(&[3, 4], &[1, 2, 3, 4]), [(0..0, 0..2)]);
        assert_eq!(made(&[], &[1, 2]), [(0..0, 0..2)]);
        assert_eq!(made(&[1, 2], &[]), [(0..2, 0..0)]);
    }

    #[test]
    fn a_row_that_moves_goes_from_one_place_and_comes_to_another() {
        assert_eq!(
            made(&[1, 9, 2, 3, 4], &[1, 2, 3, 4, 9]),
            [(1..2, 1..1), (5..5, 4..5)]
        );
        assert_eq!(
            made(&[1, 9, 2, 3, 4], &[1, 2, 3, 4, 5, 9]),
            [(1..2, 1..1), (5..5, 4..6)]
        );
        assert_eq!(
            made(&[1, 2, 3, 9], &[1, 9, 2, 3]),
            [(1..1, 1..2), (3..4, 4..4)]
        );
    }

    #[test]
    fn a_row_under_another_name_is_one_row_changed() {
        assert_eq!(made(&[1, 2, 3], &[1, 7, 3]), [(1..2, 1..2)]);
        assert_eq!(made(&[1, 2], &[8, 9]), [(0..2, 0..2)]);
    }
}
