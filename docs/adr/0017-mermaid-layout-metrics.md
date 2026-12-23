# 0017. Measured layout metrics and edge routing of Mermaid diagrams

Status. Accepted. Recorded and accepted on 2026-12-23.

## Context

The visual oracle showed that Weavon diagrams were narrower and more compact than the Mermaid 12.4.1 reference. Weavon nodes used 14 by 9 pixels of padding, ranks were 60 pixels apart, the canvas kept 16 pixels around the drawing, and an edge was a sharp polyline between its virtual points, so edges between different columns became diagonals. The reference draws a plain one-line node 152 by 45 pixels, keeps 40 pixels between ranks and between nodes of one rank, keeps 8 pixels around the drawing, and routes an edge along the ranks with corners of radius 7 pixels. Two edges in opposite directions between the same two nodes are two parallel lines in the reference, each with its own label, while Weavon drew them on one line.

## Decision

1. `Metrics` in `crates/weavon/src/diagrams/metrics.rs` holds the measured sizes and spacing of one diagram language. `Metrics::mermaid()` holds the values of the Mermaid 12.4.1 reference and `Metrics::weavon()` holds the earlier values for DOT and D2.
2. The diagram kind selects the metrics, as it selects the theme. Flowchart, ER, class and state layouts receive the Mermaid metrics. DOT and D2 keep the Weavon metrics and the sharp polyline.
3. A plain Mermaid node has a label of at least 120 pixels, 16 pixels of horizontal padding and 12 pixels of vertical padding. The line height of a label is 21 pixels, which is 1.5 times the 14 pixel font.
4. When `Metrics::orthogonal_edges` is true, `route::orthogonal_edge_middle` builds waypoints that leave the middle of the first rank, turn in the channel after each rank and pass through the virtual points of the intermediate ranks. The renderer draws the path with a corner radius of `bend_radius`. A rank boundary between groups adds `group_rank_extra`, which is the group padding and one title line, so stacked group boxes do not overlap.
5. An edge that has an opposite edge between the same two ends moves to one side by `parallel_edge_offset`. A label tries small distances across its edge before it moves one label width away, so the labels of two parallel edges stay beside their own lines.
6. `Svg` holds its canvas margin and the renderers of Mermaid diagrams set it from the metrics.
7. The renderer version changes, because the drawing of every Mermaid diagram changes and the cache key holds the version.

## Reasons

- The values are measured from the reference SVGs like the values of the theme, so the comparison stays a black-box check with a number.
- One struct keeps the spacing of the shared layered layout in one place and leaves the DOT and D2 output unchanged.
- Orthogonal edges with rounded corners follow the reference drawing and remove the long diagonals of crossing edges.
- Separate parallel lines keep both direction markers and give each edge label a place beside its own line.
- A margin field on `Svg` keeps one canvas calculation for every renderer.

## Rejected options

- **Change the shared constants for every language.** DOT and D2 would change without a reference of their own.
- **Read the layout constants of Mermaid source.** The values come from the oracle output, as ADR 0015 requires for themes.
- **Round every polyline in `Svg`.** Lifelines, dividers and member rules are not routed edges and keep their sharp corners.
- **Draw opposite edges as one double-headed line.** The two labels then compete for one place and the direction of each edge is lost.
