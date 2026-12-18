use super::ring;
use std::collections::BTreeMap;

type Path = Vec<usize>;

// Each bit is a link to a clockwise neighbour starting at north. Do not
// cut across a right angle with a diagonal and create a spurious cycle.
fn links(mask: &[u8], p: usize, stride: usize) -> u8 {
    let r = ring(p, stride).map(|q| mask[q]);
    let mut bits = 0;
    for k in 0..8 {
        if k % 2 == 0 || r[k - 1] + r[(k + 1) % 8] == 0 {
            bits |= r[k] << k;
        }
    }
    bits
}

// Collapse touching junction pixels to a single deterministic vertex.
// Endpoints stay separate, including one-pixel branches.
fn junctions(pixels: &[usize], adj: &[u8], stride: usize) -> BTreeMap<usize, usize> {
    let mut roots = BTreeMap::new();
    for &p in pixels {
        if adj[p].count_ones() < 3 || roots.contains_key(&p) {
            continue;
        }
        let mut stack = vec![p];
        roots.insert(p, p);
        while let Some(i) = stack.pop() {
            for (k, q) in ring(i, stride).into_iter().enumerate() {
                if adj[i] & (1 << k) != 0
                    && adj[q].count_ones() >= 3
                    && roots.insert(q, p).is_none()
                {
                    stack.push(q);
                }
            }
        }
    }
    roots
}

pub(super) fn walk(
    mask: &[u8],
    stride: usize,
    pixels: &[usize],
) -> Result<Vec<Path>, &'static str> {
    let mut adj = vec![0u8; mask.len()];
    for &p in pixels {
        adj[p] = links(mask, p, stride);
    }
    let roots = junctions(pixels, &adj, stride);
    let vertex = |p| roots.get(&p).copied().unwrap_or(p);
    let mut free = adj.clone();
    let mut paths = Vec::new();
    let mut edges = Vec::new();
    // Start at non-chain pixels. The second sweep catches isolated cycles.
    for cycles in [false, true] {
        for &p in pixels {
            if cycles != (adj[p].count_ones() == 2) {
                continue;
            }
            if adj[p] == 0 {
                paths.push(vec![p]);
            }
            while free[p] != 0 {
                let mut edge = vec![vertex(p)];
                let mut i = p;
                loop {
                    let k = free[i].trailing_zeros() as usize;
                    let q = ring(i, stride)[k];
                    free[i] &= !(1 << k);
                    free[q] &= !(1 << ((k + 4) % 8));
                    edge.push(vertex(q));
                    if adj[q].count_ones() != 2 || free[q] == 0 {
                        break;
                    }
                    i = q;
                }
                if edge.len() == 2 && edge[0] == edge[1] {
                    continue;
                }
                edges.push(edge);
                if edges.len() > 4096 {
                    return Err("too many skeleton edges");
                }
            }
        }
    }

    // Prune leaves up to two links long only while the junction still
    // branches. Keep detached marks and the two longest arms of a tiny Y.
    edges.sort_by_key(Vec::len);
    let mut degree = BTreeMap::<usize, usize>::new();
    for e in &edges {
        *degree.entry(e[0]).or_default() += 1;
        *degree.entry(*e.last().unwrap()).or_default() += 1;
    }
    edges.retain(|e| {
        let (a, b) = (e[0], *e.last().unwrap());
        for (u, v) in [(a, b), (b, a)] {
            if e.len() <= 3 && degree[&u] == 1 && degree[&v] >= 3 {
                *degree.get_mut(&v).unwrap() -= 1;
                return false;
            }
        }
        true
    });

    // Each edge can be entered at either end, but used only once.
    let mut incident = BTreeMap::<usize, Vec<(usize, bool)>>::new();
    for (id, edge) in edges.iter().enumerate() {
        incident.entry(edge[0]).or_default().push((id, false));
        incident
            .entry(*edge.last().unwrap())
            .or_default()
            .push((id, true));
    }
    let mut starts: Vec<_> = incident.keys().copied().collect();
    starts.sort_by_key(|&p| (degree[&p] != 1, p % stride, p / stride));
    for origin in starts {
        loop {
            let mut path = vec![origin];
            while let Some(&(id, reverse)) = incident[path.last().unwrap()]
                .iter()
                .filter(|&&(id, _)| !edges[id].is_empty())
                .max_by(|&&(a, ra), &&(b, rb)| {
                    let score = |id: usize, rev| continuation(&path, &edges[id], rev, stride);
                    score(a, ra).total_cmp(&score(b, rb))
                })
            {
                let edge = &mut edges[id];
                if reverse {
                    edge.reverse();
                }
                path.extend(edge.drain(1..));
                edge.clear();
            }
            if path.len() == 1 {
                break;
            }
            // Write broad bodies and bars rightwards, steep stems down.
            let (a, b) = (path[0], *path.last().unwrap());
            let steep = 2 * (a % stride).abs_diff(b % stride) < (a / stride).abs_diff(b / stride);
            if if steep {
                a > b
            } else {
                a % stride > b % stride
            } {
                path.reverse();
            }
            paths.push(path);
        }
    }
    // Delay short marks a little so a nearby body goes first.
    paths.sort_by_cached_key(|e| {
        let left = e.iter().map(|p| p % stride).min().unwrap();
        left + if e.len() <= 12 { 6 } else { 0 }
    });
    Ok(paths)
}

// Compare the incoming and outgoing tangents over up to four links.
fn continuation(path: &[usize], edge: &[usize], reverse: bool, stride: usize) -> f64 {
    let origin = *path.last().unwrap();
    let step = (edge.len() - 1).min(4);
    let target = edge[if reverse { edge.len() - 1 - step } else { step }];
    let vector = |a: usize, b: usize| {
        let x = (b % stride) as f64 - (a % stride) as f64;
        let y = (b / stride) as f64 - (a / stride) as f64;
        let length = (x * x + y * y).sqrt().max(1.);
        (x / length, y / length)
    };
    let (x, y) = vector(origin, target);
    if path.len() == 1 {
        return x;
    }
    let (u, v) = vector(path[path.len().saturating_sub(5)], origin);
    x * u + y * v
}
