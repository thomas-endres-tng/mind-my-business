## MODIFIED Requirements

### Requirement: Layout and navigation test coverage
The test suite SHALL verify layout determinism, node measurement rules, spacing constants, placement of explicit and side-less root children, folded-subtree exclusion, non-overlap of sibling subtrees and node rectangles, bounds calculation, directional navigation rules with tie-breakers, fold-aware arrow behavior, and auto-reveal panning.

#### Scenario: Layout property tests
- **WHEN** property-based tests generate random valid trees with random fold states and text lengths
- **THEN** assertions confirm no node overlaps, every child is placed on the correct side at the exact gap, sibling subtree blocks have the required vertical gap, and layout is deterministic
