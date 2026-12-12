# GRASS formal proofs (Lean 4)

Lean checks mathematical models, not code extracted from Rust. The correspondence tests compare executable Lean predictions with Rust observations on finite input sets.

## Verify

From the repository root, with Lean, Rust and Open MPI installed:

```sh
(cd proof && lake build)
cargo test -p grass_scheduler --test schedule --test topo --test predicate_coherence -- --include-ignored
cargo test -p grass_multi --features mpi --test bridge_failure -- --include-ignored
```

[Lean CI](../.github/workflows/lean.yml) also checks the axiom dependencies of every imported `GrassProof` declaration. Only `propext`, `Classical.choice` and `Quot.sound` are allowed.

## Phase dispatch

[Dispatch](GrassProof/Dispatch.lean) instantiates [Schedule](GrassProof/Schedule.lean)'s phase transition. For a successfully prepared, fixed update vector, each visit dispatches exactly the slots of the specified type and optional variant, in vector order. Matching slots occur once per matching visit; omitted slots never occur. The model distinguishes dispatch from running a conditional body. It covers registration, replacement while idle, rejection while suspended, and replay across seams without external state changes. It does not derive the vector order from Rust's organization pass.

[DispatchCases.lean](DispatchCases.lean) enumerates all 95 legal sequences of length one through three over three variants, their whole type and another whole type. Mixing a whole type with its own variants is invalid. The fixture has two systems in one variant and one late registration. [The Rust test](../crates/grass_scheduler/tests/schedule.rs) runs each sequence fresh and after replacing a completed schedule, both uninterrupted and yielding after every phase. It compares the ordered log at each yield and completion, plus the completed step count. The test requires Lean, so ordinary Cargo runs skip it.

Negative control: against scheduler commit `998270d`, scheduling only the first variant emitted five events instead of one. With the type-and-variant fix in `13864f6`, all 380 executions match. This is regression evidence, not a general refinement proof.

## Ordering, coherence and bridge failures

- [TopoLabels](GrassProof/TopoLabels.lean) resolves names and labels within one group, then uses the existing topological sort. A singleton rejects an ordering constraint that resolves to itself. [TopoCases](TopoCases.lean) generates 1,065 constraint lists, including every directed graph on one to three vertices. [Rust](../crates/grass_scheduler/tests/topo.rs) checks both flat and nested groups for cycle rejection or exact execution order. Group formation and validation of required labels are separate.
- [PredicateCoherence](GrassProof/PredicateCoherence.lean) proves that a device-dirty read downloads before evaluation, leaves other mirrors alone and uses the device value. A clean read needs no transfer. This assumes a faithful bridge and a resource distinct from the registry. [PredicateCases](PredicateCases.lean) covers five predicates, two initial values and all four-step combinations of no change, device false and device true. [Rust](../crates/grass_scheduler/tests/predicate_coherence.rs) compares the decision, mirror states and download counts at each step using a test bridge, not GPU hardware.
- [BridgeFailure](GrassProof/BridgeFailure.lean) proves that forwarding the peer frame before decoding supplies every waiting rank, even for malformed input. Decoding first can leave workers waiting. This assumes completed root transfer, consistent metadata, reliable delivery and peer participation in agreement. [BridgeCases](BridgeCases.lean) predicts results for ten frames. [Rust](../crates/grass_multi/tests/bridge_failure.rs) checks three receiving ranks and one injecting peer under a 15-second Open MPI timeout, including a valid round after errors.

Before the fixes, the singleton ran instead of reporting a cycle, built-in predicates skipped downloads, and the malformed-frame test timed out with only the receiving root entering agreement on that side.

## Model boundaries

| Module | Rust anchor | What the proof requires |
|---|---|---|
| [TopoSort](GrassProof/TopoSort.lean) | [topo_sort_group](../crates/grass_scheduler/src/param/mod.rs) | Kahn FIFO ordering and cycle detection start from an adjacency list. TopoLabels connects ordering constraints and the unconstrained shortcut to this graph. |
| [Schedule](GrassProof/Schedule.lean) | [advance_node](../crates/grass_scheduler/src/manager/mod.rs) | Nested sequence, branch, loop and rollback resumption uses pure predicates. Stateful Rust conditions must be modeled separately. |
| [Dispatch](GrassProof/Dispatch.lean) | [set_schedule and run_phase](../crates/grass_scheduler/src/manager/mod.rs) | Type tokens and variant indices reflect Rust identity. Namespace metadata does not select systems. |
| [Coherence](GrassProof/Coherence.lean) | [CoherenceRegistry](../crates/grass_scheduler/src/coherence.rs) | Mirror safety covers declared accesses and modeled traces, not whether each predicate declares every read. |
| [RoutedExchange](GrassProof/RoutedExchange.lean) | [exchange](../crates/grass_multi/src/routed_exchange.rs) | NBX termination bounds productive transitions, not empty polls. Tag safety and oracle delivery use transport hypotheses. Failure agreement assumes ranks reach the collective. |
| [Placement](GrassProof/Placement.lean) | [multi](../crates/grass_multi/src/multi.rs), [runner](../crates/grass_multi/src/runner.rs) | Local/split equivalence assumes compatible solver steps, reductions, predicates, seam behavior and transport. It does not establish floating-point equivalence for arbitrary solvers. |
