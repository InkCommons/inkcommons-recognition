//! Stroke membership metrics for disjoint page partitions. Score each page
//! separately before pooling counts, since stroke ordinals restart at zero.
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub matched: u64,
    pub reference: u64,
    pub predicted: u64,
}

impl Counts {
    pub fn f1(&self) -> Option<f64> {
        let n = self.reference + self.predicted;
        (n > 0).then_some(2. * self.matched as f64 / n as f64)
    }
}

#[derive(Debug, Default)]
pub struct Groups {
    pub exact: Counts,
    pub iou_half: Counts,
    /// Missing pairs are splits, extra pairs are merges.
    pub pairs: Counts,
    /// Delayed stroke and labelled host retained in the same group.
    pub attached: usize,
}

fn index(groups: &[Vec<u32>]) -> Result<BTreeMap<u32, usize>, &'static str> {
    let mut membership = BTreeMap::new();
    for (i, group) in groups.iter().enumerate() {
        if group.is_empty() {
            return Err("empty group");
        }
        for &id in group {
            if membership.insert(id, i).is_some() {
                return Err("duplicate stroke");
            }
        }
    }
    Ok(membership)
}

fn pairs(size: usize) -> u64 {
    let n = size as u64;
    n * (n - 1) / 2
}

/// Match by stroke ID set within one kind. Each delayed pair is [mark, host].
pub fn score_groups(
    reference: &[Vec<u32>],
    predicted: &[Vec<u32>],
    delayed: &[[u32; 2]],
) -> Result<Groups, &'static str> {
    let truth = index(reference)?;
    let guess = index(predicted)?;
    let mut counts = Groups::default();
    for &[mark, host] in delayed {
        if mark == host || !truth.contains_key(&mark) || truth.get(&mark) != truth.get(&host) {
            return Err("invalid mark host");
        }
        if guess.contains_key(&mark) && guess.get(&mark) == guess.get(&host) {
            counts.attached += 1;
        }
    }
    let mut intersections = BTreeMap::new();
    for (id, i) in truth {
        if let Some(&j) = guess.get(&id) {
            *intersections.entry((i, j)).or_default() += 1usize;
        }
    }
    for c in [&mut counts.exact, &mut counts.iou_half] {
        c.reference = reference.len() as u64;
        c.predicted = predicted.len() as u64;
    }
    counts.pairs.reference = reference.iter().map(|g| pairs(g.len())).sum();
    counts.pairs.predicted = predicted.iter().map(|g| pairs(g.len())).sum();
    // With disjoint groups, two neighbours at IoU >= 1/2 must each
    // be exactly half of their common group. Both have degree one and
    // equal weight, so either tie gives a maximum one-to-one matching.
    let (mut used_ref, mut used_pred) = (BTreeSet::new(), BTreeSet::new());
    for ((i, j), common) in intersections {
        counts.pairs.matched += pairs(common);
        let union = reference[i].len() + predicted[j].len() - common;
        counts.exact.matched += u64::from(union == common);
        if common >= union.div_ceil(2) && !used_ref.contains(&i) && !used_pred.contains(&j) {
            counts.iou_half.matched += 1;
            used_ref.insert(i);
            used_pred.insert(j);
        }
    }
    Ok(counts)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn halves_match_only_once_and_missing_marks_count_as_splits() {
        let r = [vec![0, 1], vec![2], vec![3], vec![4, 5]];
        let p = [vec![0], vec![1], vec![2, 3], vec![4]];
        let g = score_groups(&r, &p, &[[5, 4]]).unwrap();
        assert_eq!(g.exact.f1(), Some(0.));
        assert_eq!(g.iou_half.f1(), Some(0.75));
        assert_eq!(
            g.pairs,
            Counts {
                matched: 0,
                reference: 2,
                predicted: 1
            }
        );
        assert_eq!(g.attached, 0);
        let g = score_groups(&r, &r, &[[1, 0]]).unwrap();
        assert_eq!(g.exact.f1(), Some(1.));
        assert_eq!(g.attached, 1);
        assert!(score_groups(&r, &[vec![1], vec![1]], &[]).is_err());
        assert_eq!(score_groups(&[], &[], &[]).unwrap().exact.f1(), None);
    }
}
