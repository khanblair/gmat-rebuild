//! A bounded shortest edit search (Myers) for texts too large for the table in `line_diff`.
//! Its cost grows with the number of lines that differ, not with the square of the length.

/// The most removed and added lines the search follows before it gives up.
pub const MAX_EDIT_DISTANCE: usize = 500;

/// The pairs (old, new) of equal lines on a shortest edit path, in order. `None` when the path
/// removes and adds more than [`MAX_EDIT_DISTANCE`] lines.
pub(super) fn matching_lines(old: &[&str], new: &[&str]) -> Option<Vec<(usize, usize)>> {
    let max = (old.len() + new.len()).min(MAX_EDIT_DISTANCE) as isize;
    let (old_len, new_len) = (old.len() as isize, new.len() as isize);
    // `reach[offset + k]` is the furthest old line reached on diagonal `k`.
    let offset = max + 1;
    let mut reach = vec![0isize; (2 * offset + 1) as usize];
    // The reach of diagonals -d..=d as it was before step `d`, to walk the path back.
    let mut trace: Vec<Vec<isize>> = Vec::new();
    for d in 0..=max {
        trace.push(reach[(offset - d) as usize..=(offset + d) as usize].to_vec());
        for k in (-d..=d).step_by(2) {
            let at = (offset + k) as usize;
            let down = k == -d || (k != d && reach[at - 1] < reach[at + 1]);
            let mut x = if down {
                reach[at + 1]
            } else {
                reach[at - 1] + 1
            };
            let mut y = x - k;
            while x < old_len && y < new_len && old[x as usize] == new[y as usize] {
                x += 1;
                y += 1;
            }
            reach[at] = x;
            if x >= old_len && y >= new_len {
                return Some(walk_back(&trace, old_len, new_len));
            }
        }
    }
    None
}

fn walk_back(trace: &[Vec<isize>], old_len: isize, new_len: isize) -> Vec<(usize, usize)> {
    let mut pairs = Vec::new();
    let (mut x, mut y) = (old_len, new_len);
    for (d, reach) in trace.iter().enumerate().rev() {
        let d = d as isize;
        let k = x - y;
        let at = |k: isize| reach[(k + d) as usize];
        // Where the step left from, and where its run of equal lines began.
        let (from_x, from_y, start) = if d == 0 {
            (0, 0, 0)
        } else if k == -d || (k != d && at(k - 1) < at(k + 1)) {
            let from = at(k + 1);
            (from, from - (k + 1), from)
        } else {
            let from = at(k - 1);
            (from, from - (k - 1), from + 1)
        };
        while x > start {
            x -= 1;
            y -= 1;
            pairs.push((x as usize, y as usize));
        }
        (x, y) = (from_x, from_y);
    }
    pairs.reverse();
    pairs
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pairs(old: &str, new: &str) -> Option<Vec<(usize, usize)>> {
        let lines = |text: &str| {
            text.split_whitespace()
                .map(str::to_owned)
                .collect::<Vec<_>>()
        };
        let (old, new) = (lines(old), lines(new));
        let old: Vec<&str> = old.iter().map(String::as_str).collect();
        let new: Vec<&str> = new.iter().map(String::as_str).collect();
        matching_lines(&old, &new)
    }

    #[test]
    fn finds_the_equal_lines_around_edits() {
        assert_eq!(pairs("a b c", "a x c"), Some(vec![(0, 0), (2, 2)]));
        assert_eq!(pairs("a b c", "b c d"), Some(vec![(1, 0), (2, 1)]));
        assert_eq!(pairs("", "a b"), Some(Vec::new()));
        assert_eq!(pairs("a b", ""), Some(Vec::new()));
        assert_eq!(pairs("", ""), Some(Vec::new()));
    }

    #[test]
    fn matches_as_many_lines_as_the_longest_common_subsequence() {
        let old = "a b c a b b a";
        let new = "c b a b a c";
        let found = pairs(old, new).expect("within bounds");
        assert_eq!(found.len(), 4);
        let old: Vec<&str> = old.split_whitespace().collect();
        let new: Vec<&str> = new.split_whitespace().collect();
        for pair in &found {
            assert_eq!(old[pair.0], new[pair.1]);
        }
        for pair in found.windows(2) {
            assert!(pair[0].0 < pair[1].0 && pair[0].1 < pair[1].1);
        }
    }

    #[test]
    fn gives_up_when_too_many_lines_differ() {
        let old: Vec<String> = (0..=MAX_EDIT_DISTANCE).map(|n| format!("o{n}")).collect();
        let new: Vec<String> = (0..=MAX_EDIT_DISTANCE).map(|n| format!("n{n}")).collect();
        assert_eq!(pairs(&old.join(" "), &new.join(" ")), None);
    }
}
