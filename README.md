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

Lean 4 checks properties of mathematical models of the GRASS runtime. The models cover arbitrary input sizes under their stated assumptions; the Rust implementation is tested separately. See the [proof index and verification commands](proof/README.md).

- **Order and cycles ([`TopoSort.lean`](proof/GrassProof/TopoSort.lean)):** Kahn's algorithm detects cycles and gives a deterministic FIFO order for acyclic graphs. [TopoLabels](proof/GrassProof/TopoLabels.lean) connects phase-local ordering constraints to that graph, including singleton self-cycles.
- **Seam resumption ([`Schedule.lean`](proof/GrassProof/Schedule.lean)):** Interrupted and uninterrupted evaluation agree for nested schedules with pure predicates.
- **Phase dispatch ([`Dispatch.lean`](proof/GrassProof/Dispatch.lean)):** Each phase visit selects exactly the matching type and optional variant, in registry order. CI compares Lean predictions with Rust event logs, including at exported seams.
- **Host–device coherence ([`Coherence.lean`](proof/GrassProof/Coherence.lean)):** Mediation protects declared host accesses and skips the bodies of disabled systems. [PredicateCoherence](proof/GrassProof/PredicateCoherence.lean) covers five built-in state and stage predicates. Other conditions must declare their reads accurately.
- **MPI routing ([`RoutedExchange.lean`](proof/GrassProof/RoutedExchange.lean)):** The model covers NBX progress, tag reuse, delivery order and collective failure agreement. The progress bound counts productive steps, not unsuccessful MPI polls. [BridgeFailure](proof/GrassProof/BridgeFailure.lean) covers malformed frames in the root bridge.
- **Placement ([`Placement.lean`](proof/GrassProof/Placement.lean)):** Local and split executions agree given compatible solver steps, reductions, predicates and transport. The model includes Lie–Trotter, Strang, multi-rate and Picard/Aitken coupling.

[Lean CI](.github/workflows/lean.yml) checks the proofs for placeholders and nonstandard axioms. [Miri](.github/workflows/miri.yml) checks exercised non-MPI Rust paths for undefined behavior, and [Rust CI](.github/workflows/ci.yml) runs multi-rank OpenMPI tests. These checks do not prove arbitrary Rust callbacks, the MPI implementation or physical accuracy.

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
