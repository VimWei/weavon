//! Small horizontal placement search that reduces edge crossings.

use crate::diagrams::budget::Budget;
use crate::diagrams::metrics::Metrics;

use super::coordinate::node_centers;
use super::route::{self, OrthogonalInput};
use super::{Endpoint, Ranks};
use crate::diagrams::graph::{Direction, orthogonal_rect_boundary};

/// The number of nodes and edges below which the search is worth its cost.
const MAX_NODES: usize = 24;
const MAX_EDGES: usize = 48;
const SEARCH_PASSES: usize = 2;

/// Shifts single-node ranks to other existing columns when that removes
/// crossings between routed edges.
pub(super) fn optimize_columns(
    ranks: &Ranks,
    reversed: &[bool],
    edges: &[(Endpoint, Endpoint)],
    sizes: &[(f64, f64)],
    metrics: &Metrics,
    grid: &mut super::coordinate::Grid,
    budget: &Budget,
) {
    if sizes.len() > MAX_NODES || edges.len() > MAX_EDGES || grid.direction != Direction::TopBottom
    {
        return;
    }
    let Some(initial) = evaluate(ranks, reversed, edges, sizes, metrics, grid, budget) else {
        return;
    };
    let mut best_cost = initial;
    let mut columns: Vec<f64> = ranks
        .position
        .iter()
        .filter_map(|&(layer, slot)| grid.centers.get(layer)?.get(slot).map(|point| point.0))
        .collect();
    columns.sort_by(f64::total_cmp);
    columns.dedup_by(|a, b| (*a - *b).abs() < 0.5);
    let mut real_in_layer = vec![0usize; ranks.layers.len()];
    let mut real_slot = vec![None; ranks.layers.len()];
    for (layer_index, layer) in ranks.layers.iter().enumerate() {
        for (slot, item) in layer.iter().enumerate() {
            if item.node.is_some()
                && let Some(count) = real_in_layer.get_mut(layer_index)
            {
                *count += 1;
                if *count == 1
                    && let Some(entry) = real_slot.get_mut(layer_index)
                {
                    *entry = Some(slot);
                }
            }
        }
    }
    for _ in 0..SEARCH_PASSES {
        if budget.spent() {
            break;
        }
        let mut improved = false;
        for layer in 0..ranks.layers.len() {
            if real_in_layer.get(layer).copied() != Some(1) {
                continue;
            }
            let Some(slot) = real_slot.get(layer).copied().flatten() else {
                continue;
            };
            let Some(point) = grid
                .centers
                .get(layer)
                .and_then(|points| points.get(slot))
                .copied()
            else {
                continue;
            };
            let original = point.0;
            let mut best_x = original;
            for &column in &columns {
                if budget.spent() {
                    break;
                }
                if (column - original).abs() < 0.5 {
                    continue;
                }
                if let Some(points) = grid.centers.get_mut(layer)
                    && let Some(target) = points.get_mut(slot)
                {
                    target.0 = column;
                }
                let Some(cost) = evaluate(ranks, reversed, edges, sizes, metrics, grid, budget)
                else {
                    break;
                };
                if cost < best_cost {
                    best_cost = cost;
                    best_x = column;
                    improved = true;
                }
            }
            if let Some(points) = grid.centers.get_mut(layer)
                && let Some(target) = points.get_mut(slot)
            {
                target.0 = best_x;
            }
        }
        if !improved {
            break;
        }
    }
}

/// A cost of one routed layout: crossings, overlaps, bends and length.
type Cost = (usize, usize, usize, f64);

/// The crossings, overlaps, bends and length of the routed edges for the current grid.
fn evaluate(
    ranks: &Ranks,
    reversed: &[bool],
    edges: &[(Endpoint, Endpoint)],
    sizes: &[(f64, f64)],
    metrics: &Metrics,
    grid: &super::coordinate::Grid,
    budget: &Budget,
) -> Option<Cost> {
    if budget.spent() {
        return None;
    }
    let node_center = node_centers(grid, &ranks.position);
    let input = OrthogonalInput {
        chains: &ranks.chains,
        reversed,
        edges,
        node_center: &node_center,
        sizes,
        group_boxes: &[],
        layers: &ranks.layers,
        grid,
        metrics,
    };
    let middle = route::orthogonal_edge_middle(&input);
    let mut routes: Vec<Vec<(f64, f64)>> = Vec::with_capacity(edges.len());
    for (index, &(from, to)) in edges.iter().enumerate() {
        let (Endpoint::Node(from), Endpoint::Node(to)) = (from, to) else {
            routes.push(Vec::new());
            continue;
        };
        let (Some(&from_center), Some(&to_center)) = (node_center.get(from), node_center.get(to))
        else {
            routes.push(Vec::new());
            continue;
        };
        let (Some(&from_size), Some(&to_size)) = (sizes.get(from), sizes.get(to)) else {
            routes.push(Vec::new());
            continue;
        };
        if from == to {
            routes.push(Vec::new());
            continue;
        }
        let mid = middle.get(index).map(Vec::as_slice).unwrap_or(&[]);
        let first = mid.first().copied().unwrap_or(to_center);
        let last = mid.last().copied().unwrap_or(from_center);
        let start = orthogonal_rect_boundary(from_size, from_center, first, grid.direction);
        let end = orthogonal_rect_boundary(to_size, to_center, last, grid.direction);
        let mut points = vec![start];
        points.extend_from_slice(mid);
        points.push(end);
        points.dedup_by(|a, b| (a.0 - b.0).abs() < 0.05 && (a.1 - b.1).abs() < 0.05);
        routes.push(points);
    }
    let mut bends = 0usize;
    let mut length = 0.0_f64;
    for points in &routes {
        for pair in points.windows(2) {
            length += (pair[0].0 - pair[1].0).abs() + (pair[0].1 - pair[1].1).abs();
        }
        if points.len() > 2 {
            bends += points.len() - 2;
        }
    }
    let mut overlaps = 0usize;
    for (index, points) in routes.iter().enumerate() {
        for pair in points.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let vertical = (a.0 - b.0).abs() < 0.05 && (a.1 - b.1).abs() >= 0.05;
            let horizontal = (a.1 - b.1).abs() < 0.05 && (a.0 - b.0).abs() >= 0.05;
            if !vertical && !horizontal {
                continue;
            }
            for (other_index, other) in routes.iter().enumerate() {
                if index == other_index {
                    continue;
                }
                for other_pair in other.windows(2) {
                    let (c, d) = (other_pair[0], other_pair[1]);
                    if vertical && (c.0 - d.0).abs() < 0.05 && (a.0 - c.0).abs() < 0.5 {
                        let overlap =
                            a.1.max(b.1).min(c.1.max(d.1)) - a.1.min(b.1).max(c.1.min(d.1));
                        if overlap > 0.5 {
                            overlaps += 1;
                        }
                    }
                    if horizontal && (c.1 - d.1).abs() < 0.05 && (a.1 - c.1).abs() < 0.5 {
                        let overlap =
                            a.0.max(b.0).min(c.0.max(d.0)) - a.0.min(b.0).max(c.0.min(d.0));
                        if overlap > 0.5 {
                            overlaps += 1;
                        }
                    }
                }
            }
        }
    }
    let mut crossings = 0usize;
    for (index, points) in routes.iter().enumerate() {
        for pair in points.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            if (a.1 - b.1).abs() >= 0.05 || (a.0 - b.0).abs() < 0.05 {
                continue;
            }
            let (low, high) = if a.0 < b.0 { (a.0, b.0) } else { (b.0, a.0) };
            for (other_index, other) in routes.iter().enumerate() {
                if index == other_index {
                    continue;
                }
                if budget.spent() {
                    return None;
                }
                for other_pair in other.windows(2) {
                    let (c, d) = (other_pair[0], other_pair[1]);
                    if (c.0 - d.0).abs() >= 0.05 || (c.1 - d.1).abs() < 0.05 {
                        continue;
                    }
                    let x = c.0;
                    let y = a.1;
                    let (bottom, top) = if c.1 < d.1 { (c.1, d.1) } else { (d.1, c.1) };
                    if x > low + 0.5 && x < high - 0.5 && y > bottom + 0.5 && y < top - 0.5 {
                        crossings += 1;
                    }
                }
            }
        }
    }
    Some((crossings + 2 * overlaps, crossings, bends, length))
}
