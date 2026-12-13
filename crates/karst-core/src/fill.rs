//! Depression filling with Priority-Flood (Barnes, Lehman and Mulla 2014,
//! "Priority-Flood: An optimal depression-filling and watershed-labeling
//! algorithm for digital elevation models", Computers & Geosciences 62).
//!
//! This is the "improved" variant: cells raised to a spill level go through a
//! plain FIFO queue instead of the heap, which makes large flat fills cheap.
//! Written from the paper so the project carries no GPL code.

use std::cmp::Ordering;
use std::collections::{BinaryHeap, VecDeque};

use crate::raster::Raster;

pub(crate) const NEIGHBOURS: [(isize, isize); 8] = [
    (-1, -1),
    (0, -1),
    (1, -1),
    (-1, 0),
    (1, 0),
    (-1, 1),
    (0, 1),
    (1, 1),
];

#[derive(Copy, Clone, PartialEq)]
struct Cell {
    z: f32,
    idx: usize,
}

impl Eq for Cell {}

impl Ord for Cell {
    fn cmp(&self, other: &Self) -> Ordering {
        // BinaryHeap is a max-heap; reverse so the lowest cell pops first.
        other
            .z
            .total_cmp(&self.z)
            .then_with(|| other.idx.cmp(&self.idx))
    }
}

impl PartialOrd for Cell {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Return a copy of `dem` with every closed depression filled to its spill level.
/// NaN cells are nodata: they and the raster edge act as outlets.
pub fn priority_flood_fill(dem: &Raster<f32>) -> Raster<f32> {
    let (w, h) = (dem.width, dem.height);
    let mut z = dem.data.clone();
    let mut closed = vec![false; w * h];
    let mut open: BinaryHeap<Cell> = BinaryHeap::new();
    let mut pit: VecDeque<usize> = VecDeque::new();

    // Seed: valid cells on the edge or next to nodata.
    for row in 0..h {
        for col in 0..w {
            let i = row * w + col;
            if z[i].is_nan() {
                closed[i] = true;
                continue;
            }
            let on_edge = row == 0 || col == 0 || row == h - 1 || col == w - 1;
            let by_nodata = !on_edge
                && NEIGHBOURS.iter().any(|(dx, dy)| {
                    let j = (row as isize + dy) as usize * w + (col as isize + dx) as usize;
                    dem.data[j].is_nan()
                });
            if on_edge || by_nodata {
                closed[i] = true;
                open.push(Cell { z: z[i], idx: i });
            }
        }
    }

    while let Some(c) = pit
        .pop_front()
        .map(|i| Cell { z: z[i], idx: i })
        .or_else(|| open.pop())
    {
        let (col, row) = ((c.idx % w) as isize, (c.idx / w) as isize);
        for (dx, dy) in NEIGHBOURS {
            let (nc, nr) = (col + dx, row + dy);
            if nc < 0 || nr < 0 || nc >= w as isize || nr >= h as isize {
                continue;
            }
            let j = nr as usize * w + nc as usize;
            if closed[j] {
                continue;
            }
            closed[j] = true;
            if z[j] <= c.z {
                z[j] = c.z;
                pit.push_back(j);
            } else {
                open.push(Cell { z: z[j], idx: j });
            }
        }
    }

    Raster {
        data: z,
        nodata: Some(f64::NAN),
        ..dem.clone_header()
    }
}

impl Raster<f32> {
    /// Same grid and georeferencing with an empty data vector.
    pub fn clone_header(&self) -> Raster<f32> {
        Raster {
            width: self.width,
            height: self.height,
            data: Vec::new(),
            gt: self.gt,
            georef: self.georef.clone(),
            nodata: self.nodata,
        }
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
    fn fills_single_pit() {
        #[rustfmt::skip]
        let d = grid(5, 5, vec![
            5.0, 5.0, 5.0, 5.0, 5.0,
            5.0, 4.0, 4.0, 4.0, 5.0,
            5.0, 4.0, 1.0, 4.0, 5.0,
            5.0, 4.0, 4.0, 4.0, 5.0,
            5.0, 5.0, 3.0, 5.0, 5.0,
        ]);
        let f = priority_flood_fill(&d);
        // The pit can only leave over the 4.0 ring, so it fills to 4.0.
        assert_eq!(f.get(2, 2), 4.0);
        assert_eq!(f.get(1, 1), 4.0);
        assert_eq!(f.get(2, 4), 3.0);
    }

    #[test]
    fn nodata_acts_as_outlet() {
        #[rustfmt::skip]
        let d = grid(5, 5, vec![
            9.0, 9.0, 9.0, 9.0, 9.0,
            9.0, 2.0, 2.0, 2.0, 9.0,
            9.0, 2.0, 1.0, f32::NAN, 9.0,
            9.0, 2.0, 2.0, 2.0, 9.0,
            9.0, 9.0, 9.0, 9.0, 9.0,
        ]);
        let f = priority_flood_fill(&d);
        assert_eq!(f.get(2, 2), 1.0);
        assert_eq!(f.get(1, 1), 2.0);
    }

    #[test]
    fn nested_basins_fill_to_outer_spill() {
        #[rustfmt::skip]
        let d = grid(7, 3, vec![
            9.0, 9.0, 9.0, 9.0, 9.0, 9.0, 9.0,
            9.0, 1.0, 5.0, 2.0, 6.0, 8.0, 7.0,
            9.0, 9.0, 9.0, 9.0, 9.0, 9.0, 9.0,
        ]);
        let f = priority_flood_fill(&d);
        for c in 1..=5 {
            assert_eq!(f.get(c, 1), 8.0, "col {c}");
        }
    }
}
