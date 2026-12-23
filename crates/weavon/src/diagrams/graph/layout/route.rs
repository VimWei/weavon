//! Edge waypoints for the layered layout.

use super::coordinate::Grid;

/// The bend points of each edge, in edge direction.
pub(super) fn edge_middle(
    chains: &[Vec<(usize, usize)>],
    reversed: &[bool],
    grid: &Grid,
) -> Vec<Vec<(f64, f64)>> {
    chains
        .iter()
        .zip(reversed)
        .map(|(chain, &backward)| {
            let mut middle: Vec<(f64, f64)> = chain
                .iter()
                .skip(1)
                .take(chain.len().saturating_sub(2))
                .filter_map(|&(layer, slot)| grid.centers.get(layer)?.get(slot).copied())
                .map(|point| grid.to_xy(point))
                .collect();
            if backward {
                middle.reverse();
            }
            middle
        })
        .collect()
}

/// The orthogonal waypoints of each edge, in edge direction. An edge leaves
/// the middle of its rank, turns in the channel after the rank, runs through
/// the virtual points of the intermediate ranks and turns again in the last
/// channel.
pub(super) fn orthogonal_edge_middle(
    chains: &[Vec<(usize, usize)>],
    reversed: &[bool],
    offsets: &[f64],
    grid: &Grid,
) -> Vec<Vec<(f64, f64)>> {
    chains
        .iter()
        .enumerate()
        .map(|(index, chain)| {
            let backward = reversed.get(index).copied().unwrap_or(false);
            let offset = offsets.get(index).copied().unwrap_or(0.0);
            let mut middle = orthogonal_chain(chain, grid, offset);
            if backward {
                middle.reverse();
            }
            middle
        })
        .collect()
}

/// The waypoints of one chain from its first rank to its last, in the
/// coordinates of [`Grid`]. An edge between two items of one rank keeps no
/// bend point, so it stays a straight line.
fn orthogonal_chain(chain: &[(usize, usize)], grid: &Grid, offset: f64) -> Vec<(f64, f64)> {
    let (Some(&(first_layer, first_slot)), Some(&(last_layer, last_slot))) =
        (chain.first(), chain.last())
    else {
        return Vec::new();
    };
    if first_layer == last_layer {
        return Vec::new();
    }
    let Some(first_at) = grid
        .centers
        .get(first_layer)
        .and_then(|row| row.get(first_slot))
    else {
        return Vec::new();
    };
    let Some(last_at) = grid
        .centers
        .get(last_layer)
        .and_then(|row| row.get(last_slot))
    else {
        return Vec::new();
    };
    let Some(first_channel) = grid.channel(first_layer) else {
        return Vec::new();
    };
    let Some(last_channel) = last_layer
        .checked_sub(1)
        .and_then(|layer| grid.channel(layer))
    else {
        return Vec::new();
    };
    let mut points = Vec::with_capacity(chain.len() * 2);
    points.push((first_at.0 + offset, first_channel));
    for &(layer, slot) in chain.iter().skip(1).take(chain.len().saturating_sub(2)) {
        let Some(at) = grid.centers.get(layer).and_then(|row| row.get(slot)) else {
            continue;
        };
        let Some(before) = layer.checked_sub(1).and_then(|rank| grid.channel(rank)) else {
            continue;
        };
        let Some(after) = grid.channel(layer) else {
            continue;
        };
        points.push((at.0 + offset, before));
        points.push((at.0 + offset, after));
    }
    points.push((last_at.0 + offset, last_channel));
    points.into_iter().map(|point| grid.to_xy(point)).collect()
}
