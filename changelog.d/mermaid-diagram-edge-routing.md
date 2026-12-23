### Changed

- Route every Mermaid diagram edge through its own port on each node side, so arrows and lines never merge on one path.
- Keep a long Mermaid edge in one straight lane outside the intermediate nodes instead of bending through every rank.
- Route an edge that enters or leaves a subgraph around the nodes inside the box.
- Draw a small bridge arc where a Mermaid edge crosses another edge, order the lanes of a rank boundary to keep crossings few, and align a straight chain of nodes in one column.
- Keep a margin between channel lanes and node edges, let horizontal runs with disjoint extents share a lane, and split two edges that exchange ports so their vertical legs stay apart and each arrow keeps a straight stem.
- Keep a long Mermaid edge on its preferred side when that lane is free, and move a single-node rank to another column when that draws fewer edge crossings and no overlapping lines.
- Order the ports of a node that faces a group endpoint by the shifted port of the group, so a return edge from inside the group does not cross the edge into the group.
