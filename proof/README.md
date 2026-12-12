# GRASS formal proofs (Lean 4)

Lean checks mathematical models. For phase dispatch, it also checks that a restricted model renders to the exact Rust source text. The correspondence tests compare executable Lean predictions with Rust observations on finite input sets.

## Verify

From the repository root, with Lean, Rust and Open MPI installed:

```sh
(cd proof && lake build && lake env lean GrassProof/DispatchSource.lean)
cargo test -p grass_scheduler --test schedule --test topo --test predicate_coherence --test exported_seams --test stateful_schedule -- --include-ignored
cargo test -p grass_multi --features mpi --test bridge_failure --test routed_lean -- --include-ignored
cargo test -p grass-examples --features mpi --example oscillator_spmd lean::placement_matches_lean -- --include-ignored --exact
```

[Lean CI](../.github/workflows/lean.yml) also checks the axiom dependencies of every imported `GrassProof` declaration. Only `propext`, `Classical.choice` and `Quot.sound` are allowed.

## Phase dispatch

[Dispatch](GrassProof/Dispatch.lean) instantiates [Schedule](GrassProof/Schedule.lean)'s phase transition. For a successfully prepared, fixed update vector, each visit dispatches exactly the slots of the specified type and optional variant, in vector order. Matching slots occur once per matching visit; omitted slots never occur. The model distinguishes dispatch from running a conditional body. It covers registration, replacement while idle, rejection while suspended, and replay across seams without external state changes. It does not derive the vector order from Rust's organization pass.

[RustDispatch](GrassProof/RustDispatch.lean) interprets and renders the same restricted loop program. For any sequence of phase visits, `visits_correct` proves that all index reads succeed and the resulting state agrees with `Dispatch.expand`; `trace_correct` gives the exact ordered call indices. This assumes a fixed registry projection (slot order, type IDs and variant indices), faithful `TypeId` equality and total `run_update_entry` calls.

[DispatchSource](GrassProof/DispatchSource.lean)'s `source_eq` checks the entire [Rust module](../crates/grass_scheduler/src/manager/dispatch.rs) against the rendered text, including whitespace. The explicit `lake env lean` step rereads the file even after a cached build. This checks text, not Rust semantics: we trust the interpreter and renderer (including the loop skeleton), the Rust compiler and the scheduler's wiring. In temporary local checks, doubling the Rust call broke `source_eq`; changing the Lean program to test only the type broke `prefix_correct`.

**Rust differential test.** [DispatchCases.lean](DispatchCases.lean) enumerates all 95 legal sequences of length one through three over three variants, their whole type and another whole type. Mixing a whole type with its own variants is invalid. The fixture has two systems in one variant and one late registration. [The Rust test](../crates/grass_scheduler/tests/schedule.rs) runs each sequence fresh and after replacing a completed schedule, both uninterrupted and yielding after every phase. It compares the ordered log at each yield and completion, plus the completed step count. The test requires Lean, so ordinary Cargo runs skip it.

Negative control: against scheduler commit `998270d`, scheduling only the first variant emitted five events instead of one. With the type-and-variant fix in `13864f6`, all 380 executions match. This is regression evidence, not a general refinement proof.

## Stateful conditions and resumption

[StatefulSchedule](GrassProof/StatefulSchedule.lean) models each condition check as one event that updates memory and saves a decision. First-match branches and bounded loops read that decision without repeating the check. With all effects in the modeled state and no external changes at seams, `resume_correct` proves that resuming to completion matches direct execution in final state, ordered checks and phases, and terminal outcome.

[StatefulCases.lean](StatefulCases.lean) varies three repeating two-call conditions and loop limits from zero to three, including rollback on exhaustion. [The Rust test](../crates/grass_scheduler/tests/stateful_schedule.rs) checks 256 configurations over two consecutive timesteps in both uninterrupted and resumable modes. It compares condition results, phase logs and step counts, plus seam IDs at yields. The 2,032 `resume()` observations include completions.

On `07965d0`, both [the exported-seam test](../crates/grass_scheduler/tests/exported_seams.rs) and Lean-driven case 129 reproduced a rejected `run()` dropping the installed schedule. Both now pass: after catching the rejection, the caller can resume without losing its place. This is a Rust recovery regression test, not part of the theorem or a general panic-safety guarantee.

## Ordering, coherence and bridge failures

- [TopoLabels](GrassProof/TopoLabels.lean) resolves names and labels within one group, then uses the existing topological sort. A singleton rejects an ordering constraint that resolves to itself. [TopoCases](TopoCases.lean) generates 1,065 constraint lists, including every directed graph on one to three vertices. [Rust](../crates/grass_scheduler/tests/topo.rs) checks both flat and nested groups for cycle rejection or exact execution order. Group formation and validation of required labels are separate.
- [PredicateCoherence](GrassProof/PredicateCoherence.lean) proves that a device-dirty read downloads before evaluation, leaves other mirrors alone and uses the device value. A clean read needs no transfer. This assumes a faithful bridge and a resource distinct from the registry. [PredicateCases](PredicateCases.lean) covers five predicates, two initial values and all four-step combinations of no change, device false and device true. [Rust](../crates/grass_scheduler/tests/predicate_coherence.rs) compares the decision, mirror states and download counts at each step using a test bridge, not GPU hardware.
- [BridgeFailure](GrassProof/BridgeFailure.lean) proves that forwarding the peer frame before decoding supplies every waiting rank, even for malformed input. Decoding first can leave workers waiting. This assumes completed root transfer, consistent metadata, reliable delivery and peer participation in agreement. [BridgeCases](BridgeCases.lean) predicts results for ten frames. [Rust](../crates/grass_multi/tests/bridge_failure.rs) checks three receiving ranks and one injecting peer under a 15-second Open MPI timeout, including a valid round after errors.

Before the fixes, the singleton ran instead of reporting a cycle, built-in predicates skipped downloads, and the malformed-frame test timed out with only the receiving root entering agreement on that side.

## Sparse routed exchange (NBX)

[NbxPolling](GrassProof/NbxPolling.lean) allows each poll to take zero or more modeled steps. Under the transport hypotheses, every trace eventually stabilizes. On a nonempty communicator, completion also requires global fairness: if a step is enabled, the state must eventually change. Without fairness, even an empty round can stall forever.

[NbxPlacement](GrassProof/NbxPlacement.lean) packs both roles’ traffic into one round. With valid peer destinations and fair polling on a nonempty communicator, both roles eventually receive exactly the placement oracle’s records, in peer-source rank order and in send order within each source.

[RoutedCases.lean](RoutedCases.lean) generates sends and expected receives for seven patterns (35 role/rank rows), including empty traffic, a 256 KiB payload and duplicate records. [The Rust test](../crates/grass_multi/tests/routed_lean.rs) matched the ordered source ranks, entity IDs and payload bytes on five Open MPI ranks (2 + 3) across 1,027 rounds. As a negative control, temporarily reversing the received order in the test produced the first mismatch on rank 0 of both roles in round 2. This was an injected error, not a prior defect.

## Coupled oscillators

[Oscillator](GrassProof/Oscillator.lean) proves that local and split trajectories agree at every step, including both ports, given the same projected initial state. Both ensembles integrate before exchanging positions. Repartitioning preserves the result because the modeled NBX transport delivers contiguous shards in rank order and preserves order within each shard. Both sides sum positions left to right. The proof does not assume floating-point associativity or cover arbitrary `MPI_SUM` reduction trees.

[OscillatorCases.lean](OscillatorCases.lean) generates local traces. [The Rust test](../examples/oscillator_spmd/lean.rs) matched all 1,120 post-step `(position, velocity, peer position)` triples bit for bit over 40 steps per placement:

- The existing [two-oscillator contract](../examples/oscillator_spmd/main.rs) ran locally and split across 1 + 1 ranks.
- A test-only ensemble of 3 + 5 oscillators ran locally and split across 2 + 3 and 4 + 2 ranks, the latter with an empty shard. It uses the scheduler, [`oscillator_demo::integrate`](../crates/oscillator_demo/src/lib.rs) and [routed exchange](../crates/grass_multi/src/routed_exchange.rs), and checks the ordered reduction inputs. As a negative control, summing rank subtotals instead gave a different result on the first step of the 2 + 3 split.

## Model boundaries

| Module | Rust anchor | What the proof requires |
|---|---|---|
| [TopoSort](GrassProof/TopoSort.lean) | [topo_sort_group](../crates/grass_scheduler/src/param/mod.rs) | Kahn FIFO ordering and cycle detection start from an adjacency list. TopoLabels connects ordering constraints and the unconstrained shortcut to this graph. |
| [Schedule](GrassProof/Schedule.lean) | [advance_node](../crates/grass_scheduler/src/manager/mod.rs) | Nested sequence, branch, loop and rollback resumption uses pure predicates. StatefulSchedule represents condition effects explicitly before reading each decision. |
| [Dispatch](GrassProof/Dispatch.lean) | [set_schedule](../crates/grass_scheduler/src/manager/mod.rs), [run_phase](../crates/grass_scheduler/src/manager/dispatch.rs) | Type tokens and variant indices reflect Rust identity. Namespace metadata does not select systems. |
| [Coherence](GrassProof/Coherence.lean) | [CoherenceRegistry](../crates/grass_scheduler/src/coherence.rs) | Mirror safety covers declared accesses and modeled traces, not whether each predicate declares every read. |
| [RoutedExchange](GrassProof/RoutedExchange.lean) | [exchange](../crates/grass_multi/src/routed_exchange.rs) | NBX termination bounds productive transitions, not empty polls. Tag safety and oracle delivery use transport hypotheses. Failure agreement assumes ranks reach the collective. |
| [NbxPolling](GrassProof/NbxPolling.lean) | [exchange](../crates/grass_multi/src/routed_exchange.rs) | The model assumes MPI progress through fairness. It neither proves fairness for an MPI implementation nor bounds idle polls. |
| [NbxPlacement](GrassProof/NbxPlacement.lean) | [exchange and deliver_frames](../crates/grass_multi/src/routed_exchange.rs) | A transport must read source slots from a reachable, completed NBX round with correctly packed traffic. This discharges the placement transport requirement, not the solver or reduction assumptions. |
| [Placement](GrassProof/Placement.lean) | [multi](../crates/grass_multi/src/multi.rs), [runner](../crates/grass_multi/src/runner.rs) | Local/split equivalence assumes compatible solver steps, reductions, predicates, seam behavior and transport. It does not establish floating-point equivalence for arbitrary solvers. |
