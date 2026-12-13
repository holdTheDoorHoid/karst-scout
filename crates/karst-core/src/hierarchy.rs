//! Depression hierarchy (merge tree), after Barnes, Callaghan and Wickert 2020,
//! "Computing water flow through complex landscapes, Part 2: Finding hierarchies
//! in depressions and morphological segmentations", Earth Surface Dynamics 8.
//!
//! Plain depression filling merges a cluster of sinkholes into one region at the
//! level where the whole cluster spills. Karst plains are full of such compound
//! depressions, so we instead build the tree of nested depressions: every local
//! minimum is a leaf, and two depressions merge into a parent at the saddle
//! where water would first pass between them. We then pick the smallest
//! depressions that are deep and large enough on their own, which splits a
//! compound sinkhole into its individual members.

use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};

use crate::fill::NEIGHBOURS;
use crate::raster::Raster;

pub const OCEAN: u32 = 0;
const NONE: u32 = u32::MAX;

#[derive(Copy, Clone, PartialEq)]
struct Cell {
    z: f32,
    idx: usize,
}
impl Eq for Cell {}
impl Ord for Cell {
    fn cmp(&self, o: &Self) -> Ordering {
        o.z.total_cmp(&self.z).then_with(|| o.idx.cmp(&self.idx))
    }
}
impl PartialOrd for Cell {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

#[derive(Debug, Clone)]
pub struct Node {
    pub parent: u32,
    pub children: Vec<u32>,
    /// Water level at which this depression spills into its sibling or out of the map.
    pub spill: f32,
    pub min_z: f32,
    /// Cells below the spill level.
    pub n_cells: u64,
}

pub struct Hierarchy {
    /// Node 0 is the "ocean" (map edge and nodata). Leaves come next, one per pit.
    pub nodes: Vec<Node>,
    /// Leaf label per cell (OCEAN for cells that drain off the map, NONE for nodata).
    pub leaf: Vec<u32>,
}

struct Dsu {
    p: Vec<u32>,
}
impl Dsu {
    fn find(&mut self, mut x: u32) -> u32 {
        while self.p[x as usize] != x {
            let gp = self.p[self.p[x as usize] as usize];
            self.p[x as usize] = gp;
            x = gp;
        }
        x
    }
}

pub fn build(dem: &Raster<f32>) -> Hierarchy {
    let (w, h) = (dem.width, dem.height);
    let z = &dem.data;
    let mut leaf = vec![NONE; w * h];
    let mut nodes = vec![Node {
        parent: NONE,
        children: vec![],
        spill: f32::INFINITY,
        min_z: f32::NEG_INFINITY,
        n_cells: 0,
    }];
    let mut open = BinaryHeap::new();

    let nb = |i: usize| {
        let (c, r) = ((i % w) as isize, (i / w) as isize);
        NEIGHBOURS.iter().filter_map(move |(dx, dy)| {
            let (nc, nr) = (c + dx, r + dy);
            (nc >= 0 && nr >= 0 && nc < w as isize && nr < h as isize)
                .then(|| nr as usize * w + nc as usize)
        })
    };

    // Seeds: ocean at edges and next to nodata.
    for i in 0..w * h {
        if z[i].is_nan() {
            continue;
        }
        let (c, r) = (i % w, i / w);
        if c == 0 || r == 0 || c == w - 1 || r == h - 1 || nb(i).any(|j| z[j].is_nan()) {
            leaf[i] = OCEAN;
            open.push(Cell { z: z[i], idx: i });
        }
    }
    // A new leaf at every pit: a cell, or flat plateau of equal cells, with no lower
    // neighbour and no contact with the ocean.
    let mut visited = vec![false; w * h];
    let mut plateau = Vec::new();
    for i in 0..w * h {
        if visited[i] || leaf[i] != NONE || z[i].is_nan() || nb(i).any(|j| z[j] < z[i]) {
            continue;
        }
        plateau.clear();
        plateau.push(i);
        visited[i] = true;
        let mut k = 0;
        let mut is_pit = true;
        while k < plateau.len() {
            let c = plateau[k];
            k += 1;
            if leaf[c] == OCEAN {
                is_pit = false;
            }
            for j in nb(c) {
                if z[j] < z[c] {
                    is_pit = false;
                } else if z[j] == z[c] && !visited[j] {
                    visited[j] = true;
                    plateau.push(j);
                }
            }
        }
        if is_pit {
            let id = nodes.len() as u32;
            nodes.push(Node {
                parent: NONE,
                children: vec![],
                spill: f32::INFINITY,
                min_z: z[i],
                n_cells: 0,
            });
            for &c in &plateau {
                leaf[c] = id;
                open.push(Cell { z: z[c], idx: c });
            }
        }
    }

    // Priority-flood watershed labelling, recording the lowest saddle between each pair of labels.
    let mut saddles: HashMap<(u32, u32), f32> = HashMap::new();
    while let Some(Cell { z: zc, idx: i }) = open.pop() {
        let li = leaf[i];
        for j in nb(i) {
            if z[j].is_nan() {
                continue;
            }
            let lj = leaf[j];
            if lj == NONE {
                leaf[j] = li;
                open.push(Cell {
                    z: z[j].max(zc),
                    idx: j,
                });
            } else if lj != li {
                let key = if li < lj { (li, lj) } else { (lj, li) };
                let s = z[i].max(z[j]);
                saddles
                    .entry(key)
                    .and_modify(|v| *v = v.min(s))
                    .or_insert(s);
            }
        }
    }

    // Kruskal-style merging in order of saddle height.
    let mut edges: Vec<(f32, u32, u32)> =
        saddles.into_iter().map(|((a, b), s)| (s, a, b)).collect();
    edges.sort_by(|a, b| a.0.total_cmp(&b.0));
    let n_leaves = nodes.len();
    let mut dsu = Dsu {
        p: (0..n_leaves as u32).collect(),
    };
    let mut set_node: Vec<u32> = (0..n_leaves as u32).collect();
    for (s, a, b) in edges {
        let (ra, rb) = (dsu.find(a), dsu.find(b));
        if ra == rb {
            continue;
        }
        let (na, nb_) = (set_node[ra as usize], set_node[rb as usize]);
        if ra == OCEAN || rb == OCEAN {
            let inner = if ra == OCEAN { nb_ } else { na };
            nodes[inner as usize].spill = s;
            nodes[inner as usize].parent = OCEAN;
            let (keep, gone) = if ra == OCEAN { (ra, rb) } else { (rb, ra) };
            dsu.p[gone as usize] = keep;
            continue;
        }
        let id = nodes.len() as u32;
        nodes[na as usize].spill = s;
        nodes[nb_ as usize].spill = s;
        nodes[na as usize].parent = id;
        nodes[nb_ as usize].parent = id;
        let min_z = nodes[na as usize].min_z.min(nodes[nb_ as usize].min_z);
        nodes.push(Node {
            parent: NONE,
            children: vec![na, nb_],
            spill: f32::INFINITY,
            min_z,
            n_cells: 0,
        });
        dsu.p[rb as usize] = ra;
        set_node[ra as usize] = id;
    }

    // Cell counts: each cell belongs to the lowest ancestor whose spill is above it.
    let mut own = vec![0u64; nodes.len()];
    for i in 0..w * h {
        let l = leaf[i];
        if l == NONE || l == OCEAN {
            continue;
        }
        if let Some(n) = lowest_submerging(&nodes, l, z[i]) {
            own[n as usize] += 1;
        }
    }
    // Children have lower ids than parents, so one forward pass accumulates subtree totals.
    for n in 1..nodes.len() {
        nodes[n].n_cells += own[n];
        let p = nodes[n].parent;
        if p != NONE && p != OCEAN {
            let c = nodes[n].n_cells;
            nodes[p as usize].n_cells += c;
        }
    }
    Hierarchy { nodes, leaf }
}

/// Lowest node, starting from `leaf` and walking up, whose spill level is above `z`.
pub fn lowest_submerging(nodes: &[Node], leaf: u32, z: f32) -> Option<u32> {
    let mut n = leaf;
    loop {
        if n == NONE || n == OCEAN {
            return None;
        }
        let node = &nodes[n as usize];
        if node.spill > z && node.spill.is_finite() {
            return Some(n);
        }
        n = node.parent;
    }
}

/// How depressions are chosen from the hierarchy.
#[derive(Debug, Clone)]
pub struct SelectParams {
    /// A depression must be at least this deep (m) to be reported.
    pub min_depth: f32,
    /// ...and cover at least this many cells.
    pub min_cells: u64,
    /// Larger depressions are always split into their members.
    pub max_cells: u64,
    /// A compound depression is split only when both members are at least this deep (m)...
    pub split_depth: f32,
    /// ...and at least this share of the compound depression's depth.
    pub split_frac: f32,
}

impl Hierarchy {
    pub fn depth(&self, n: u32) -> f32 {
        let nd = &self.nodes[n as usize];
        if nd.spill.is_finite() {
            nd.spill - nd.min_z
        } else {
            0.0
        }
    }

    /// Choose depressions top-down: start from each outermost depression and
    /// split it into its two members only when both are substantial on their
    /// own (or it is too large to be a single sinkhole). Small pits on a
    /// sinkhole floor therefore stay part of that sinkhole, while two real
    /// sinkholes joined by a saddle are reported separately.
    ///
    /// Returns, per node, the selected ancestor-or-self (u32::MAX if none).
    pub fn select(&self, p: &SelectParams) -> Vec<u32> {
        let n = self.nodes.len();
        let mut selected = vec![false; n];
        let mut stack: Vec<u32> = (1..n as u32)
            .filter(|&i| {
                let par = self.nodes[i as usize].parent;
                par == OCEAN || par == NONE
            })
            .collect();
        while let Some(i) = stack.pop() {
            let nd = &self.nodes[i as usize];
            if !nd.spill.is_finite() {
                continue;
            }
            let d = self.depth(i);
            if d < p.min_depth {
                continue; // nothing below can be deeper than its parent
            }
            let sig = |c: u32| {
                self.depth(c) >= p.split_depth.max(p.split_frac * d)
                    && self.nodes[c as usize].n_cells >= p.min_cells
            };
            let split = nd.children.len() == 2
                && ((sig(nd.children[0]) && sig(nd.children[1])) || nd.n_cells > p.max_cells);
            if split {
                stack.extend(nd.children.iter().copied());
            } else if nd.n_cells >= p.min_cells && nd.n_cells <= p.max_cells {
                selected[i as usize] = true;
            }
        }
        // Top-down propagation: parents have higher ids than children.
        let mut sel_anc = vec![NONE; n];
        for i in (1..n).rev() {
            if selected[i] {
                sel_anc[i] = i as u32;
            } else {
                let par = self.nodes[i].parent;
                if par != NONE && par != OCEAN {
                    sel_anc[i] = sel_anc[par as usize];
                }
            }
        }
        sel_anc
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::raster::{GeoRef, GeoTransform};

    fn grid(w: usize, h: usize, data: Vec<f32>) -> Raster<f32> {
        Raster {
            width: w,
            height: h,
            data,
            gt: GeoTransform {
                origin_x: 0.0,
                origin_y: 0.0,
                cell_x: 1.0,
                cell_y: 1.0,
            },
            georef: GeoRef {
                xy_unit_m: 1.0,
                ..Default::default()
            },
            nodata: None,
        }
    }

    #[test]
    fn two_pits_merge_under_one_parent() {
        // Two pits (1 and 2) separated by a saddle at 5, rim at 9.
        #[rustfmt::skip]
        let d = grid(7, 3, vec![
            9.0, 9.0, 9.0, 9.0, 9.0, 9.0, 9.0,
            9.0, 1.0, 3.0, 5.0, 4.0, 2.0, 9.0,
            9.0, 9.0, 9.0, 9.0, 9.0, 9.0, 9.0,
        ]);
        let hy = build(&d);
        // ocean + 2 leaves + 1 parent
        assert_eq!(hy.nodes.len(), 4);
        let (a, b) = (hy.leaf[8], hy.leaf[12]);
        assert_ne!(a, b);
        assert_eq!(hy.nodes[a as usize].spill, 5.0);
        assert_eq!(hy.nodes[b as usize].spill, 5.0);
        let p = hy.nodes[a as usize].parent;
        assert_eq!(p, hy.nodes[b as usize].parent);
        assert_eq!(hy.nodes[p as usize].spill, 9.0);
        assert_eq!(hy.nodes[p as usize].n_cells, 5);
        assert_eq!(hy.nodes[a as usize].n_cells, 2);
        let sp = |split_depth: f32| SelectParams {
            min_depth: 1.0,
            min_cells: 1,
            max_cells: 1000,
            split_depth,
            split_frac: 0.25,
        };
        // Both members are 3-4 deep on their own: report them separately.
        let sel = hy.select(&sp(2.0));
        assert_eq!(sel[a as usize], a);
        assert_eq!(sel[b as usize], b);
        assert_eq!(sel[p as usize], NONE);
        // If members must be 5 m deep to count, the compound depression is reported whole.
        let sel = hy.select(&sp(5.0));
        assert_eq!(sel[a as usize], p);
        assert_eq!(sel[p as usize], p);
    }
}
