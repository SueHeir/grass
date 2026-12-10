# GRASS Formal Proofs (`Lean 4`)

Machine-checked Lean 4 proofs (zero `sorry`, standard Lean axioms only) of the GRASS runtime foundation.

## Modules

| Module | Rust Anchor | Properties Proved |
|---|---|---|
| `GrassProof.TopoSort` | `crates/grass_scheduler/src/param/mod.rs` (`topo_sort_group`) | Kahn FIFO soundness, permutation, cycle-detection iff, deterministic registration-order tie-breaking |
| `GrassProof.Schedule` | `crates/grass_scheduler/src/schedule/mod.rs`, `manager/mod.rs` (`advance_node`) | Exported-seam resumption equivalence, state-machine progress, loop termination, single-solver scheduling universality |
| `GrassProof.Coherence` | `crates/grass_scheduler/src/coherence.rs` (`CoherenceRegistry`) | 3-state host-device coherence safety over unbounded traces, skipped-conditional non-interference, self-managed producer invariance |
| `GrassProof.RoutedExchange` | `crates/grass_multi/src/routed_exchange.rs` (`MpiSparseRoutedExchange`) | NBX deadlock freedom & termination, tag non-aliasing across wraparound, root-bridge oracle equivalence, lockstep failure agreement |
| `GrassProof.Placement` | `crates/grass_multi/src/multi.rs`, `runner.rs`, `port.rs` | Coupled multi-physics placement invariance (`Local SubApps` ≡ `Split MPI`) and multi-solver coupling universality |

## Verify

```bash
cd proof
lake build
```
