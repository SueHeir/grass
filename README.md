# GRASS

### One Rust scheduler for particles, grids, PDEs, and coupled multiphysics.

[![crates.io](https://img.shields.io/crates/v/grass_app.svg)](https://crates.io/crates/grass_app)
[![docs.rs](https://docs.rs/grass_app/badge.svg)](https://docs.rs/grass_app)
[![CI](https://github.com/SueHeir/grass/actions/workflows/ci.yml/badge.svg)](https://github.com/SueHeir/grass/actions/workflows/ci.yml)
[![Lean 4 Proofs](https://github.com/SueHeir/grass/actions/workflows/lean.yml/badge.svg)](https://github.com/SueHeir/grass/actions/workflows/lean.yml)
[![Miri](https://github.com/SueHeir/grass/actions/workflows/miri.yml/badge.svg)](https://github.com/SueHeir/grass/actions/workflows/miri.yml)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](#license)

<!-- disclaimer-banner -->
> *Research proof-of-concept built with heavy AI assistance to explore Bevy-style architecture for scientific simulation. GRASS, SOIL, and DIRT are the core stack; `dev_*` repos are experimental sandboxes. See [DISCLAIMER.md](DISCLAIMER.md).*
<!-- /disclaimer-banner -->

---

## What Can You Build With GRASS?

Most scientific frameworks lock you into one worldview. **GRASS is physics-agnostic** and gives you the application backbone: typed state, explicit time-step schedules, swappable plugins, TOML configuration, MPI plumbing, and optional multi-solver composition.

That means the **exact same scheduler** comfortably runs:

| Discretization | Built-in Example | Ecosystem Libraries |
|---|---|---|
| **Particles & Granular Mechanics** | [`verlet_minisolver`](examples/verlet_minisolver/README.md) | [SOIL](https://github.com/SueHeir/soil) → [DIRT](https://github.com/SueHeir/dirt) (DEM), [`dev_soil_sph`](https://github.com/SueHeir/dev_soil_sph), [`dev_soil_peri`](https://github.com/SueHeir/dev_soil_peri) |
| **Grids, Stencils & Linear Solvers** | [`heat_diffusion_1d`](examples/heat_diffusion_1d/README.md), [`matrix_free_poisson_cg`](examples/matrix_free_poisson_cg/README.md) | [FIELD](https://github.com/SueHeir/field) → [`dev_field_efvm`](https://github.com/SueHeir/dev_field_efvm) |
| **Coupled Multi-Solver Apps** | [`oscillator_coupling_schemes`](examples/oscillator_coupling_schemes/README.md), [`oscillator_mpmd`](examples/oscillator_mpmd/README.md) | `grass_multi` sub-apps ([`dev_couple_dem_cfd`](https://github.com/SueHeir/dev_couple_dem_cfd), [`dev_couple_peri_cfd`](https://github.com/SueHeir/dev_couple_peri_cfd), [`dev_couple_sph_cfd`](https://github.com/SueHeir/dev_couple_sph_cfd)) |

<p align="center">
  <img src="assets/coffee_ibm_roaster_2d.gif" alt="2-D Particle-Resolved IBM Coffee Roaster built on GRASS + SOIL + FIELD + DIRT" width="100%">
</p>
<p align="center">
  <em>Built on the GRASS ecosystem (<code>GRASS + SOIL + FIELD + DIRT</code>): a 2-D fluid-bed coffee roaster coupling hot-air fluid flow, vortex wakes, particle collisions, and roasting heat transfer on one scheduler.</em>
</p>

---

## How GRASS Fits Together

<p align="center">
  <img src="assets/grass_architecture.svg" alt="GRASS Architecture and Public Ecosystem Stack" width="100%">
</p>

| Layer | Public Repositories |
|---|---|
| **Substrates (Core)** | [**soil**](https://github.com/SueHeir/soil) *(distributed particles & MPI)* · [**field**](https://github.com/SueHeir/field) *(distributed meshes & grids)* |
| **Core Physics** | [**dirt**](https://github.com/SueHeir/dirt) *(granular & bonded DEM)* |
| **Experimental Solvers** | [**dev_soil_peri**](https://github.com/SueHeir/dev_soil_peri) *(peridynamics & fracture)* · [**dev_soil_sph**](https://github.com/SueHeir/dev_soil_sph) *(SPH fluids & granular)* · [**dev_field_efvm**](https://github.com/SueHeir/dev_field_efvm) *(finite-volume CFD & thermal)* |
| **Experimental Couplers** | [**dev_couple_dem_cfd**](https://github.com/SueHeir/dev_couple_dem_cfd) *(DEM ↔ CFD)* · [**dev_couple_peri_cfd**](https://github.com/SueHeir/dev_couple_peri_cfd) *(peridynamics ↔ CFD)* · [**dev_couple_sph_cfd**](https://github.com/SueHeir/dev_couple_sph_cfd) *(SPH ↔ CFD)* |

---

## A 2-Minute Guided Tour

In GRASS, you write normal Rust data structures (**Resources**) and normal Rust functions (**Systems**), then declare the order they run in (**Schedule**). Here is a complete 1-D spring-mass plugin:

```rust
use grass_app::prelude::*;
use grass_scheduler::prelude::*;

// 1. Declare the phases of each time step
#[derive(Clone, Copy, Debug, ScheduleSet)]
enum Step {
    UpdateVelocity,
    UpdatePosition,
    StopCondition,
}

// 2. Define your simulation state as ordinary structs
struct Oscillator {
    x: f64,
    v: f64,
    k: f64,
    dt: f64,
    step: u32,
}

// 3. Write systems as plain functions—only request the state you touch
fn kick(mut osc: ResMut<Oscillator>) {
    let accel = -osc.k * osc.x;
    osc.v += accel * osc.dt;
}

fn drift(mut osc: ResMut<Oscillator>) {
    osc.x += osc.v * osc.dt;
    osc.step += 1;
}

fn finish(osc: Res<Oscillator>, mut sm: ResMut<SchedulerManager>) {
    if osc.step >= 200 {
        sm.state = SchedulerState::End;
    }
}

// 4. Bundle everything into a reusable Plugin
struct OscillatorPlugin;

impl Plugin for OscillatorPlugin {
    fn build(&self, app: &mut App) {
        app.add_resource(Oscillator { x: 1.0, v: 0.0, k: 4.0, dt: 0.01, step: 0 })
            .add_update_system(kick, Step::UpdateVelocity)
            .add_update_system(drift, Step::UpdatePosition)
            .add_update_system(finish, Step::StopCondition);
    }
}

fn main() {
    let mut app = App::new();
    app.add_plugins(OscillatorPlugin);
    app.start(); // organizes schedules → setup → update loop → cleanup
}
```

### Need to couple two independent solvers?

With `grass_multi`, a parent `App` can host two complete solver `App`s as **sub-apps** and exchange data between them using typed namespaces—without either solver knowing the other exists:

```rust
#[derive(Namespace)] struct SolverA;
#[derive(Namespace)] struct SolverB;

fn exchange(
    a: MultiRes<OscillatorState, SolverA>,
    b: MultiRes<OscillatorState, SolverB>,
    mut a_peer: MultiResMut<PeerPosition, SolverA>,
    mut b_peer: MultiResMut<PeerPosition, SolverB>,
) {
    a_peer.0 = b.x;
    b_peer.0 = a.x;
}
```

Check out [`examples/oscillator_demo`](examples/oscillator_demo/README.md) and [`examples/oscillator_coupling_schemes`](examples/oscillator_coupling_schemes/README.md) to see explicit, staggered, and implicit sub-iteration loops in action.

### Same coupling, any process layout

The coupled solvers never assume where their partner lives. The same role code runs with both solvers in one process, as two separate MPI binaries (MPMD), or as one binary whose `[topology]` config decides at launch (SPMD). Only the transport carrying the exchange contract across the process boundary changes:

<p align="center">
  <img src="assets/grass_coupling_placement.svg" alt="One coupling, three process layouts: local (one process), MPMD (two binaries), and SPMD (one binary, topology TOML picks)" width="100%">
</p>

See [`examples/oscillator_mpmd`](examples/oscillator_mpmd/README.md) and [`examples/oscillator_spmd`](examples/oscillator_spmd/README.md) for runnable MPMD and SPMD launches.

---

## Formally Verified Core

Unit tests can check 4 ranks, a couple of nested coupling seams, and a handful of test graphs—but they can't exhaustively rule out subtle deadlocks, tag wraparound bugs, or skipped phases at scale. To back up the architecture, GRASS pairs **170 machine-checked Lean 4 theorems** (zero `sorry`, standard Lean axioms only) with **Miri** memory-safety checks on the Rust implementation:

- **Unbounded protocol guarantees (Lean 4).** The proofs in [`proof/`](proof/README.md) hold for *any* graph size `n`, *any* rank count `P ≥ 1`, *arbitrary* schedule nesting depth, *unbounded* host/device traces, and *all* tag wraparound rounds `r → ∞`.
- **Actual Rust memory safety (Miri).** Unlike Lean, Miri executes the real Rust code under both Stacked Borrows and Tree Borrows—checking `Res`/`ResMut`/`Local<T>`, `MultiRes`/`MultiResMut` aliasing and drop order, panic unwinding, and `CoherenceRegistry` transitions with zero UB.
- **Executable specs in CI.** Both [`lean.yml`](.github/workflows/lean.yml) and [`miri.yml`](.github/workflows/miri.yml) run in CI alongside live multi-rank OpenMPI integration tests ([`ci.yml`](.github/workflows/ci.yml)).

| Lean 4 Module | Rust Anchor | What It Proves |
|---|---|---|
| [`TopoSort.lean`](proof/GrassProof/TopoSort.lean) | `grass_scheduler/src/param/mod.rs` | Kahn FIFO topological sort soundness, permutation, cycle-detection iff, deterministic registration-order tie-breaking |
| [`Schedule.lean`](proof/GrassProof/Schedule.lean) | `grass_scheduler/src/{schedule,manager}/mod.rs` | Exported-seam resumption equivalence across arbitrary nesting (no skipped/duplicate phases, latched branches, preserved loop counters), cursor progress, loop termination, and faithful embedding of structured integrators (sequences, conditionals, bounded/rollback loops) |
| [`Coherence.lean`](proof/GrassProof/Coherence.lean) | `grass_scheduler/src/coherence.rs` | 3-state host/device coherence safety over unbounded traces, dirty-flag exactness, skipped-conditional & self-managed invariance |
| [`RoutedExchange.lean`](proof/GrassProof/RoutedExchange.lean) | `grass_multi/src/routed_exchange.rs` | NBX deadlock freedom & termination, wraparound tag non-aliasing (`round % M`, `M ≥ 2`), root-bridge oracle equivalence, and lockstep failure agreement |
| [`Placement.lean`](proof/GrassProof/Placement.lean) | `grass_multi/src/{multi,runner,port}.rs` | `Local SubApps ≡ Split P-rank MPI` trajectory equivalence and constructive embeddings of Lie–Trotter (`K` solvers), Strang splitting, `m:n` multi-rate subcycling, and Picard/Aitken Δ² outer iteration with rollback |

**Verify it yourself:**

```console
cd proof && lake build
cargo +nightly miri test -p grass_scheduler -p grass_app -p grass_io -p grass_multi
```

> **Scope note:** The Lean 4 proofs verify formal specifications modeled directly on GRASS's Rust algorithms—not automatic extraction from `rustc` output. OpenMPI's C FFI is verified by multi-rank integration tests rather than Miri, and verifying the scheduler/coupler says nothing about the numerical accuracy of a specific physics model built on top.

---

## Pick Your Starting Point

- **Just want to see it run?**
  ```console
  git clone https://github.com/SueHeir/grass && cd grass
  cargo run --example hello_app
  cargo run --example verlet_minisolver
  cargo run --example heat_diffusion_1d
  ```
- **Adding GRASS to your own Rust project?**
  ```toml
  [dependencies]
  grass_app       = "0.1.2"
  grass_scheduler = "0.1.2"

  # Pick and choose optional infrastructure:
  grass_io        = "0.1.2"   # TOML config, clocks, terminal output, dumps
  grass_mpi       = "0.1.2"   # Single-process / MPI communicator runtime
  grass_multi     = "0.1.2"   # Sub-apps & local/MPMD coupling
  ```
- **Looking for particles or meshes ready to go?**
  - Particle storage, neighbor lists, & MPI halos → **[SOIL](https://github.com/SueHeir/soil)** (and DEM physics in **[DIRT](https://github.com/SueHeir/dirt)**)
  - Mesh & grid substrate → **[FIELD](https://github.com/SueHeir/field)**
- **Want to verify every example and proof yourself?**
  - Browse [`examples/VALIDATION.md`](examples/VALIDATION.md) for runnable validation suites and comparison plots, and [`proof/README.md`](proof/README.md) for the Lean 4 proof suite.

---

## Workspace Crates

| Crate | What it gives you |
|---|---|
| [`grass_app`](crates/grass_app/README.md) | `App`, lifecycle management, `Plugin` / `PluginGroup`, & fallible setup/cleanup |
| [`grass_scheduler`](crates/grass_scheduler/README.md) | Typed `Res`/`ResMut` storage, phase ordering, run conditions, loops, & states |
| [`grass_derive`](crates/grass_derive/README.md) | Proc-macros: `ScheduleSet`, `StageEnum`, `Namespace`, & `ConfigDescription` |
| [`grass_io`](crates/grass_io/README.md) | Self-documenting TOML configs, clocks, stop conditions, & dump scheduling |
| [`grass_mpi`](crates/grass_mpi/README.md) | Shared MPI / single-rank communication traits and topology bootstrap |
| [`grass_multi`](crates/grass_multi/README.md) | Multi-solver sub-apps, typed namespaces, and MPMD/SPMD orchestration |

---

## Good to Know Before You Dive In

GRASS tries to be upfront about what it handles—and what it deliberately leaves to you:

- **Your physics, your parallelism.** `grass_scheduler` orders systems cleanly within each rank; it doesn't hide MPI decomposition or magically parallelize arbitrary loops.
- **Runtime borrow checking.** Conflicting `ResMut<T>` borrows are caught cleanly during schedule setup or execution rather than at compile time.
- **Coupling plumbing ≠ physics validation.** `grass_multi` makes exchanging fields between solvers clean and reproducible, while numerical stability and conservation remain the job of the coupled model.
- **CPU-first.** GPU host/device coherence traits exist and are tested, though production GPU execution is still future work.

---

## Get Involved

Whether you're a computational physicist tired of monolithic codebases, a Rust developer curious about scientific computing, or someone who just wants to test-drive a crazy multiphysics idea—jump into the issues or examples and say hi!

## License

Dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
