# GRASS formal proofs (Lean 4)

Lean checks mathematical models, not code extracted from Rust. The dispatch test also compares the executable model with Rust on a finite set of schedules.

## Verify

From the repository root:

```sh
(cd proof && lake build)
cargo test -p grass_scheduler --test schedule -- --include-ignored
```

[Lean CI](../.github/workflows/lean.yml) also checks the axiom dependencies of every imported `GrassProof` declaration. Only `propext`, `Classical.choice` and `Quot.sound` are allowed.

## Phase dispatch

[Dispatch](GrassProof/Dispatch.lean) instantiates [Schedule](GrassProof/Schedule.lean)'s phase transition. For a successfully prepared, fixed update vector, each visit dispatches exactly the slots of the specified type and optional variant, in vector order. Matching slots occur once per matching visit; omitted slots never occur. The model distinguishes dispatch from running a conditional body. It covers registration, replacement while idle, rejection while suspended, and replay across seams without external state changes. It does not derive the vector order from Rust's organization pass.

[DispatchCases.lean](DispatchCases.lean) enumerates all 95 legal sequences of length one through three over three variants, their whole type and another whole type. Mixing a whole type with its own variants is invalid. The fixture has two systems in one variant and one late registration. [The Rust test](../crates/grass_scheduler/tests/schedule.rs) runs each sequence fresh and after replacing a completed schedule, both uninterrupted and yielding after every phase. It compares the ordered log at each yield and completion, plus the completed step count. The test requires Lean, so ordinary Cargo runs skip it.

Negative control: against scheduler commit `998270d`, scheduling only the first variant emitted five events instead of one. With the type-and-variant fix in `13864f6`, all 380 executions match. This is regression evidence, not a general refinement proof.

## Model boundaries

| Module | Rust anchor | What the proof requires |
|---|---|---|
| [TopoSort](GrassProof/TopoSort.lean) | [topo_sort_group](../crates/grass_scheduler/src/param/mod.rs) | Kahn FIFO ordering and cycle detection start from an adjacency list. Rust label resolution and shortcuts before graph construction are separate. |
| [Schedule](GrassProof/Schedule.lean) | [advance_node](../crates/grass_scheduler/src/manager/mod.rs) | Nested sequence, branch, loop and rollback resumption uses pure predicates. Stateful Rust conditions must be modeled separately. |
| [Dispatch](GrassProof/Dispatch.lean) | [set_schedule and run_phase](../crates/grass_scheduler/src/manager/mod.rs) | Type tokens and variant indices reflect Rust identity. Namespace metadata does not select systems. |
| [Coherence](GrassProof/Coherence.lean) | [CoherenceRegistry](../crates/grass_scheduler/src/coherence.rs) | Mirror safety covers declared accesses and modeled traces, not whether each predicate declares every read. |
| [RoutedExchange](GrassProof/RoutedExchange.lean) | [exchange](../crates/grass_multi/src/routed_exchange.rs) | NBX termination bounds productive transitions, not empty polls. Tag safety and oracle delivery use transport hypotheses. Failure agreement assumes ranks reach the collective. |
| [Placement](GrassProof/Placement.lean) | [multi](../crates/grass_multi/src/multi.rs), [runner](../crates/grass_multi/src/runner.rs) | Local/split equivalence assumes compatible solver steps, reductions, predicates, seam behavior and transport. It does not establish floating-point equivalence for arbitrary solvers. |
