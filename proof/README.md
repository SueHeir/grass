# GRASS Formal Proofs (`Lean 4`)

Machine-checked Lean 4 proofs (zero `sorry`, standard Lean axioms only) of the GRASS runtime foundation.

## Modules

| Module | Rust Anchor | Properties Proved |
|---|---|---|
| `GrassProof.TopoSort` | `crates/grass_scheduler/src/param/mod.rs` (`topo_sort_group`) | Kahn FIFO soundness, permutation, cycle-detection iff, deterministic registration-order tie-breaking |
| `GrassProof.Schedule` | `crates/grass_scheduler/src/schedule/mod.rs`, `manager/mod.rs` (`advance_node`) | Exported-seam resumption equivalence across arbitrary nesting, cursor progress, loop termination, and faithful embedding of structured integrators (sequences, conditionals, bounded/rollback loops) |
| `GrassProof.Coherence` | `crates/grass_scheduler/src/coherence.rs` (`CoherenceRegistry`) | 3-state host-device coherence safety over unbounded traces, skipped-conditional non-interference, self-managed producer invariance |
| `GrassProof.RoutedExchange` | `crates/grass_multi/src/routed_exchange.rs` (`MpiSparseRoutedExchange`) | NBX deadlock freedom & termination, tag non-aliasing across wraparound, root-bridge oracle equivalence, lockstep failure agreement |
| `GrassProof.Placement` | `crates/grass_multi/src/multi.rs`, `runner.rs`, `port.rs` | `Local SubApps ≡ Split P-rank MPI` placement invariance and constructive embeddings of Lie–Trotter (`K` solvers), Strang splitting, `m:n` multi-rate subcycling, and Picard/Aitken Δ² outer iteration with rollback |

## Verify

```bash
cd proof
lake build
```
