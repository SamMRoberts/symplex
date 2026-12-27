use std::collections::{BTreeMap, BTreeSet};

use super::{Coverage, DependencyEdge, LogicalPath, UnresolvedDependency};

/// Version of the graph resolution and counting conventions.
pub const GRAPH_VERSION: u32 = 1;

/// Observations on the confirmed graph. Check input coverage for missing facts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DependencyMetrics {
    /// Distinct incoming sources, including a self-loop once.
    pub fan_in: usize,
    /// Distinct outgoing targets, including a self-loop once.
    pub fan_out: usize,
    /// Distinct neighbors in either direction, excluding this file.
    pub coupling: usize,
    /// Longest outgoing path in edges after collapsing strongly connected groups.
    pub depth: usize,
    /// Unresolved source sites in this file, excluding external imports.
    pub unresolved: usize,
}

/// Ordered scores and cycles for a single path table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GraphMetrics {
    pub version: u32,
    pub files: BTreeMap<LogicalPath, DependencyMetrics>,
    /// Sorted strongly connected groups and singleton self-loops.
    pub cycles: Vec<Vec<LogicalPath>>,
    /// Total unresolved source sites.
    pub unresolved: usize,
}

pub(super) fn measure(
    coverage: &Coverage,
    edges: &[DependencyEdge],
    unknown: &[UnresolvedDependency],
) -> GraphMetrics {
    let inputs = coverage.inputs();
    let ids: BTreeMap<_, _> = inputs
        .iter()
        .enumerate()
        .map(|(i, input)| (&input.path, i))
        .collect();
    let mut outgoing = vec![Vec::new(); inputs.len()];
    let mut incoming = vec![Vec::new(); inputs.len()];
    let mut cycles = Vec::new();
    for edge in edges {
        let (from, to) = (ids[&edge.from], ids[&edge.to]);
        outgoing[from].push(to);
        incoming[to].push(from);
        if from == to {
            cycles.push(vec![edge.from.clone()]);
        }
    }
    let (groups, membership) = components(&outgoing, &incoming);
    let depths = collapsed_depths(&outgoing, &groups, &membership);
    for group in groups.iter().filter(|group| group.len() > 1) {
        let mut paths: Vec<_> = group.iter().map(|&i| inputs[i].path.clone()).collect();
        paths.sort_unstable();
        cycles.push(paths);
    }
    cycles.sort_unstable();
    let mut missing = vec![0; inputs.len()];
    for link in unknown {
        missing[ids[&link.source.path]] += 1;
    }
    let files = inputs
        .iter()
        .enumerate()
        .map(|(i, input)| {
            let counts = counts(
                i,
                &incoming[i],
                &outgoing[i],
                depths[membership[i]],
                missing[i],
            );
            (input.path.clone(), counts)
        })
        .collect();
    GraphMetrics {
        version: GRAPH_VERSION,
        files,
        cycles,
        unresolved: unknown.len(),
    }
}

fn counts(
    node: usize,
    incoming: &[usize],
    outgoing: &[usize],
    depth: usize,
    unresolved: usize,
) -> DependencyMetrics {
    let neighbors: BTreeSet<_> = incoming
        .iter()
        .chain(outgoing)
        .filter(|&&j| j != node)
        .collect();
    DependencyMetrics {
        fan_in: incoming.len(),
        fan_out: outgoing.len(),
        coupling: neighbors.len(),
        depth,
        unresolved,
    }
}

// Kosaraju's two passes use explicit stacks so depth is independent of the
// thread stack limit. A node finishes after all its reachable children.
fn finish_order(outgoing: &[Vec<usize>]) -> Vec<usize> {
    let mut visited = vec![false; outgoing.len()];
    let mut order = Vec::with_capacity(outgoing.len());
    let mut stack = Vec::new();
    for root in 0..outgoing.len() {
        stack.push((root, false));
        while let Some((node, leaving)) = stack.pop() {
            if leaving {
                order.push(node);
            } else if !visited[node] {
                visited[node] = true;
                stack.push((node, true));
                stack.extend(outgoing[node].iter().map(|&next| (next, false)));
            }
        }
    }
    order
}

fn components(outgoing: &[Vec<usize>], incoming: &[Vec<usize>]) -> (Vec<Vec<usize>>, Vec<usize>) {
    let mut groups = Vec::new();
    let mut membership = vec![usize::MAX; outgoing.len()];
    for root in finish_order(outgoing).into_iter().rev() {
        if membership[root] != usize::MAX {
            continue;
        }
        let mut group = Vec::new();
        let mut stack = vec![root];
        membership[root] = groups.len();
        while let Some(node) = stack.pop() {
            group.push(node);
            for &source in &incoming[node] {
                if membership[source] == usize::MAX {
                    membership[source] = groups.len();
                    stack.push(source);
                }
            }
        }
        groups.push(group);
    }
    (groups, membership)
}

// The transpose pass numbers source groups before their dependencies.
// Visit in reverse so every outgoing group's longest path is already known.
fn collapsed_depths(
    outgoing: &[Vec<usize>],
    groups: &[Vec<usize>],
    membership: &[usize],
) -> Vec<usize> {
    let mut depths = vec![0; groups.len()];
    for (id, group) in groups.iter().enumerate().rev() {
        depths[id] = group
            .iter()
            .flat_map(|&node| &outgoing[node])
            .map(|&target| membership[target])
            .filter(|&next| next != id)
            .map(|next| depths[next] + 1)
            .max()
            .unwrap_or(0);
    }
    depths
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deep_chain_and_back_edge_fit_on_the_test_thread_stack() {
        // Isolate traversal from the cost of parsing thousands of source files.
        let count = 30_000;
        let mut outgoing = vec![vec![]; count];
        let mut incoming = vec![vec![]; count];
        for i in 1..count {
            outgoing[i - 1].push(i);
            incoming[i].push(i - 1);
        }
        let (groups, ids) = components(&outgoing, &incoming);
        assert_eq!(groups.len(), count);
        assert_eq!(
            collapsed_depths(&outgoing, &groups, &ids)[ids[0]],
            count - 1
        );

        outgoing[count - 1].push(0);
        incoming[0].push(count - 1);
        let (groups, ids) = components(&outgoing, &incoming);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].len(), count);
        assert_eq!(collapsed_depths(&outgoing, &groups, &ids), [0]);
    }
}
