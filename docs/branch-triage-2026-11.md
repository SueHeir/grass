# Branch triage — grass, soil, field, dirt — 2026-11-28

Report only. **Nothing was merged, rebased, deleted or force-pushed** while producing this
document; the only change in the commit that carries it is this file. Every repository was
read through a throwaway bare mirror in `/tmp`, so no working checkout was touched.

Audience: Liz, deciding what new work should branch from.

---

## 1. The one thing to read

**`main` in all four substrates predates the November 2026 work entirely — its newest physics
commit is from July (September in `dirt`). That whole November line, the
`claude/project-thread-*` branches, exists only on GitHub branches, and six downstream repos
already depend on it.**

| repo  | gitea `main` tip | date | github `main` tip | date | commits on gitea `main` |
|-------|-----------------|------|-------------------|------|-------------------------|
| grass | `becbc61` | 2026-07-21 | `becbc61` | 2026-07-21 | 230 |
| soil  | `3c274b6` | 2026-07-19 | `3c274b6` | 2026-07-19 | 219 |
| field | `d46caf2` | 2026-07-12 | `4fd6b85` **+5** | 2026-11-28 | 59 |
| dirt  | `c34f74e` | 2026-09-09 | `65a1639` **+2** | 2026-11-28 | 724 |

**The two hosts went out of step while this document was being written.** They were identical
in all four repos at the first pass. By the final pass, three fleet goals had landed on GitHub
`main` and had not been pushed to Gitea: `field auto/fix-field-standalone-build` and
`field auto/sg-field-validation-index` (together `+5`, tip `4fd6b85`) and
`dirt auto/ch-dirt-validation-doc-consistency` (`+2`, tip `65a1639`). All five commits are
documentation and build-manifest only; none of them touches the November question this
document is about, and none of them makes GitHub `main` carry any `claude/project-thread-*`
work. Gitea is now a stale mirror of `main` in `field` and `dirt` — worth a push before
anyone branches from the Gitea side. Everything below is measured against **GitHub `main`**,
the newer of the two.

What neither host's `main` carries is the November work. GitHub does hold a chain of merge
commits labelled `Merge pull request #1…#21 from
SueHeir/claude/project-thread-*`, running to 2026-11-27, which is **strictly ahead of `main`
and reachable only from the `claude/*` branch tips**. Those PRs were merged into the thread
branches, not into `main`, so `main` never advanced.

Three consequences, all verified:

1. **Crates that downstream repos ask for by name do not exist on `main`.**
   `grass_linalg`, `grass_map`, `grass_precice` are absent from `grass main`;
   `soil_plugins`, `soil_follow_mesh` are absent from `soil main`.
   `dev_soil_pic`, `dev_field_fem` and `dev_couple_matrix` declare
   `grass_linalg = { git = …, branch = "main" }`, and `dev_soil_mpm` and `dev_soil_pic`
   declare `soil_follow_mesh = { …, branch = "main" }`. None of those names resolves against
   `main` — on `soil main` the crate list is exactly `soil_core`, `soil_deform`,
   `soil_derive`, `soil_fixes`, `soil_print`, `soil_verlet`; `soil_follow_mesh` and
   `soil_plugins` appear only from `claude/project-thread-mkv59u` onwards. Worse,
   `dev_soil_pic`, `dev_soil_mpm` and `dev_field_fem` have no `Cargo.lock` at all, so there is
   not even a recorded revision to fall back to: they cannot build today from any published
   state.

2. **`dirt main` itself depends on an unmerged `soil` branch.** `dirt/Cargo.toml` on `main`
   pins `soil_* rev = aa89792d` (`release: bump workspace to 0.1.4 and pin GRASS`,
   version 0.1.4). `soil main` is 0.1.3 and does **not** contain `aa89792d`; it exists only
   on `soil claude/project-thread-dntf7q`. DIRT `main` is therefore not reproducible from
   SOIL `main`.

3. **`dev_couple_matrix/Cargo.lock` is the manifest of the one coherent cross-repo November
   state.** It pins, simultaneously:

   | repo  | commit | reachable from (non-GPU) |
   |-------|--------|--------------------------|
   | grass | `1c78bb66` | `claude/project-thread-3qcor2`, `claude/project-thread-96h1vc` |
   | soil  | `8ec1cbe4` | `claude/project-thread-mkv59u` |
   | field | `28c532a8` | `claude/project-thread-mkv59u` |
   | dirt  | `35859def` | `claude/dirt-twist-sign` (also `claude/dirt-gpu*`) |

   `field claude/project-thread-mkv59u`'s own `Cargo.lock` pins the same `grass 1c78bb66`,
   independently confirming the set.

**Recommendation for new work:** do not branch from `main` in any of the four. Land the
November line first (section 5), then branch from `main`.

---

## 2. Method, and what was excluded

```
git clone --mirror /home/suehr/projects/<repo> /tmp/triage/<repo>.git
git -C <repo>.git remote set-url origin ssh://git@192.168.4.35:2222/SueHeir/<repo>.git
git -C <repo>.git fetch --prune origin '+refs/heads/*:refs/heads/*'
git -C <repo>.git fetch github       '+refs/heads/*:refs/remotes/github/*'
```

* "Unmerged" = `git merge-base --is-ancestor <branch> main` is false.
* `ahead` / `behind` = `git rev-list --left-right --count main...<branch>` (right / left).
* `last commit` is the committer date of the branch tip.
* **Two remotes.** In the `~/projects/{grass,soil,field,dirt}` checkouts `origin` is Gitea
  `192.168.4.35:2222` and GitHub (`github.com/SueHeir/<repo>`) is the second remote — but the
  naming is not consistent everywhere: in a fleet worktree of `grass`, `origin` is *GitHub* and
  Gitea is named `gitea`. So "origin" is not a reliable way to name either host; this document
  says `gitea` or `github` instead. Every `claude/project-thread-*` branch lives on GitHub
  only. Both are reported; the `remote` column says which.
  The goal named `claude/project-thread-*` explicitly, and those branches exist on GitHub only,
  so GitHub had to be in scope.
* **Excluded per the goal:** `gpu`, `dev/gpu`, and any branch whose name ends `-gpu`.
  Of these, seven were unmerged and so would otherwise have appeared in the tables below:
  `grass gpu`, `grass claude/grass-gpu`, `soil gpu`, `soil claude/soil-gpu`,
  `field claude/field-gpu`, `dirt gpu`, `dirt claude/dirt-gpu`. (`soil dev/gpu` also matches
  the pattern but is already an ancestor of `soil main`, so it was never an unmerged branch.)
  They stay as they are.
  Branches that are GPU *work* but do not match that pattern
  (`soil claude/slots-payload`, `dirt claude/dirt-gpu-sds`, the `auto/cubecl-*` series) **are**
  listed, flagged `GPU`, and recommended **hold** under the standing "GPU: aware, not active"
  directive (Liz, 2026-11-28) rather than land or drop.
* A pin "lands on" a branch when the pinned SHA is not on `main` and is reachable from that
  branch.

Counts: **125** unmerged branch/remote pairs — grass 22, soil 20, field 9, dirt 74.

Three of those 125 are live fleet work from today (2026-11-28) and are deliberately **not
triaged** — they are open or in-review PRs, not a backlog: `soil auto/sg-soil-validation-index`
(`fb0549c`, splits SOIL's validation index into `VALIDATION.md` / `VERIFICATION.md`) and
`grass auto/ch-substrate-branch-triage` on both remotes, which is this document. Excluding
them leaves **122** backlog branch/remote pairs — grass 20, soil 19, field 9, dirt 74 — which
is what sections 3–5 cover. Three further fleet branches (`field auto/fix-field-standalone-build`,
`field auto/sg-field-validation-index`, `dirt auto/ch-dirt-validation-doc-consistency`) merged
into GitHub `main` during the day and so are no longer unmerged at all.

Because those merges moved GitHub `main` in two repos, every `behind` count in the **field**
table (§4.3) is **5** larger than it would have been at the first pass, and every `behind`
count in the **dirt** tables (§4.4) is **2** larger. The `ahead` counts are unaffected: the
new commits are on `main`, not on any listed branch. The numbers printed below are the
post-merge ones, against GitHub `main`.

---

## 3. Downstream pin audit (all 15 sim repos)

The 15: `grass`, `soil`, `field`, `dirt`, `dev_soil_sph`, `dev_soil_peri`, `dev_soil_dsmc`,
`dev_soil_mpm`, `dev_soil_pic`, `dev_field_efvm`, `dev_field_fem`, `dev_field_lbm`,
`dev_couple_dem_cfd`, `dev_couple_sph_cfd`, `dev_couple_matrix`.
Six (`dev_soil_dsmc`, `dev_soil_mpm`, `dev_soil_pic`, `dev_field_fem`, `dev_field_lbm`,
`dev_couple_matrix`) are GitHub-only and were cloned from GitHub for this audit.

Every `Cargo.toml` and `Cargo.lock` in every repo (recursively, excluding `target/`) was
scanned for substrate git URLs.

| pinning repo | file | substrate | pinned commit | on `main`? | holds alive |
|---|---|---|---|---|---|
| `dev_couple_matrix` | `Cargo.lock` | grass | `1c78bb66` 2026-11-02 | **no** | `grass claude/project-thread-3qcor2`, `…-96h1vc` |
| `dev_couple_matrix` | `Cargo.lock` | soil  | `8ec1cbe4` 2026-11-02 | **no** | `soil claude/project-thread-mkv59u`, `claude/slots-payload` |
| `dev_couple_matrix` | `Cargo.lock` | field | `28c532a8` 2026-11-02 | **no** | `field claude/project-thread-mkv59u` |
| `dev_couple_matrix` | `Cargo.lock` | dirt  | `35859def` 2026-11-02 | **no** | `dirt claude/dirt-twist-sign` (and `claude/dirt-gpu*`) |
| `dev_field_lbm` | `Cargo.lock` | grass | `570b82ac`, `d9196abb` 2026-11-01 | **no** | `grass claude/project-thread-3qcor2`, `…-96h1vc`, `…-9mkpim`, `…-zipsx3` |
| `dev_field_lbm` | `Cargo.lock` | field | `ef94d931` 2026-11-01 | **no** | `field claude/project-thread-9mkpim`, `…-mkv59u` |
| `dev_soil_dsmc` | `Cargo.lock` | grass | `d16db6c1` 2026-11-01 | **no** | `grass claude/project-thread-3qcor2`, `…-96h1vc`, `…-9mkpim`, `…-zipsx3` |
| `dev_soil_dsmc` | `Cargo.lock` | soil  | `c5b8a40f` 2026-11-01 | **no** | `soil claude/project-thread-6guszj`, `…-9mkpim`, `…-mkv59u`, `…-zipsx3`, `claude/slots-payload` |
| `dirt` (own `Cargo.toml`, on `main`) | `Cargo.toml` | soil | `aa89792d` 2026-07-19 (v0.1.4) | **no** | `soil claude/project-thread-dntf7q` |
| `dirt` (own `Cargo.toml`, on `main`) | `Cargo.toml` | grass | `83198be9` 2026-07-19 | yes | — |
| `dev_soil_peri` | `Cargo.lock` | grass | `7b385076` 2026-07-12 | yes | — |
| `dev_soil_peri` | `Cargo.lock` | soil  | `5f575ba8` 2026-07-06 | yes | — |
| `soil` (own `Cargo.lock`) | `Cargo.lock` | grass | `18d0c5c2` 2026-07-11 | yes | — |

**No lockfile, cannot build:** `dev_soil_mpm`, `dev_soil_pic`, `dev_field_fem`. All three
declare `branch = "main"` against crates that are not on `main`
(`soil_follow_mesh`, `grass_linalg`).

**Not pinned at all — path dependencies on the sibling checkout:** `dev_field_efvm`,
`dev_couple_dem_cfd`, `dev_couple_sph_cfd`, `dev_soil_sph` (partly). They use
`path = "../soil/crates/…"` and so follow whatever is checked out in `~/projects`. They keep
no branch alive, but they also give no reproducibility.

**Dead host, will not fetch:** `dev_soil_sph`, `dev_couple_dem_cfd`, `dev_couple_sph_cfd` and
`soil`'s own `Cargo.lock` still reference `ssh://git@192.168.0.170:2222/SueHeir/…`. The
current Gitea is `192.168.4.35:2222`.

---

### 3.1 Substrate-to-substrate pins — the branches hold *each other* alive

The 15 downstream repos are not the only thing pinning unmerged commits. Every unmerged
`dirt` and `soil` branch tip's own `Cargo.toml` was read for a substrate `rev =` pin, and the
pinned SHA tested for reachability from GitHub `main`. Six distinct SOIL revisions are pinned
by DIRT branches; **four of the six are not on `soil main`**:

| SOIL rev pinned | date | on `soil main`? | alive only on | pinned by |
|---|---|---|---|---|
| `aa89792d` | 2026-07-19 | **no** | `soil claude/project-thread-dntf7q` | `dirt main`; `dirt claude/project-thread-hgl6ms`, `…-234loa`, `…-e2wmbj`, `python-preview`, `soil-0.1.4-migration`, `auto/dirt-wall-springs-atomdata`, `rescue/dirt128-current-fail-ensemble-final2` and 17 `auto/cubecl-*` branches — 24 refs in total |
| `992138cd` | 2026-11-26 | **no** | `soil claude/project-thread-dntf7q` (its tip) | `dirt claude/project-thread-dntf7q` |
| `0243592a` | 2026-11-01 | **no** | `soil` `zipsx3`/`9mkpim`/`mkv59u`/`slots-payload` | `dirt claude/project-thread-6guszj` |
| `c3dff024` | 2026-11-01 | **no** | `soil` `6guszj`/`lyr53s`/`r9jont`/`zipsx3`/`9mkpim`/`mkv59u`/`slots-payload` | `dirt claude/project-thread-wtb7s1` |
| `397c1a25` | 2026-07-14 | yes | — | `dirt review/dirt-material-api-cleanup`, `rescue/dirt160-soil69-compat`, `auto/cubecl-00-baseline`, `auto/dirt-sph-glass-mur-repose-calibration` |
| `f666410b` | 2026-07-13 | yes | — | `dirt` `column-collapse` (both remotes), `rescue/dirt128-rescue-20260720b`, `…-20260721` |

Every GRASS rev pinned by a SOIL or DIRT branch is `83198be9`, which **is** on `grass main`.
No `field` branch pins a substrate `rev` at all.

A further ten branches pin a substrate by **`branch = "gpu"`** rather than by revision:
`dirt auto/cubecl-38/-48/-49/-53/-54/-57` and `dirt gpu-wgpu-archive-20260703`, and
`soil auto/cubecl-20/-21/-22`. Those are floating pins at the Gitea `gpu` tip, which is
excluded from this triage and stays as it is — so these ten build only while `gpu` exists,
and their recorded state is not reproducible even today (the pin follows `gpu`). It is one
more reason the six `cubecl` branches above are `drop` rather than `land`: what they were
measured against has already moved.

Two consequences that change the landing order in section 5:

1. **`soil claude/project-thread-dntf7q` is the single most load-bearing unmerged branch in
   the four repos.** It is the only ref that keeps `aa89792d` and `992138cd` alive, and those
   two are pinned by `dirt main` plus 24 DIRT branch refs (count verified by reading every
   unmerged DIRT branch tip's `Cargo.toml`). It must not be deleted, and it should land first.
2. **`dirt claude/project-thread-hgl6ms` is not as independent as its ancestry suggests.** Its
   ancestry does fork straight from `main`, but its `Cargo.toml` pins `soil aa89792d`, so it
   cannot be built without `soil dntf7q`. Landing `dirt hgl6ms` therefore still waits on
   `soil dntf7q`; only `soil hgl6ms` is genuinely free-standing.

---

## 4. Per-repo branch tables

Recommendation vocabulary: **land** (take as is), **rebase-then-land** (wanted, but behind
`main` or needs a re-derive), **superseded** (its content is already on `main` or inside
another listed branch), **drop** (no remaining value), **hold** (deliberately kept, not to be
landed — GPU-frozen work or a named archive).

### 4.1 grass — 20 unmerged

| branch | remote | last commit | ahead | behind | what it changes | pinned? | recommendation |
|---|---|---|---|---|---|---|---|
| `claude/project-thread-96h1vc` | github | 2026-11-03 | 55 | 0 | the November integration head + `examples/icarus_legacy`, a legacy MPI-Fortran material-response code adapted into GRASS | **yes** (`1c78bb66`, `dev_couple_matrix`, `field mkv59u`) | **land** (tip A) |
| `claude/project-thread-3qcor2` | github | 2026-11-03 | 55 | 0 | the same November integration head + one commit, `README: list the full ecosystem with current capabilities` | **yes** (`1c78bb66`) | **land** (tip B — differs from 96h1vc by exactly one commit each way) |
| `claude/project-thread-9mkpim` | github | 2026-11-02 | 43 | 0 | non-serializable checkpoint state, `say!` through `println!`, shared MPI comm, `grass_mpi::OwnerMap`, `grass_linalg` extraction, MPI-reduced CG/Picard | yes (`570b82ac`, `d9196abb`, `d16db6c1`) | superseded by 96h1vc / 3qcor2 |
| `claude/project-thread-zipsx3` | github | 2026-11-02 | 38 | 0 | `MpiPlugin` single-init/finalize ownership, `OwnerMap`, one shared communicator per App, per-rank output | yes (`d9196abb`, `d16db6c1`) | superseded by 9mkpim |
| `claude/project-thread-3ygx67` | github | 2026-11-01 | 28 | 0 | checkpoints collect pre-plugin resources, one file per rank; `steps = 0` runs setup only (LAMMPS `run 0`); scheduler lifecycle and `Local` aliasing fixes | yes (`d16db6c1`) | superseded by zipsx3 |
| `claude/project-thread-k9vjky` | github | 2026-11-01 | 28 | 0 | moves the shared solvers into an MPI-aware `grass_linalg` crate | — | superseded by zipsx3 |
| `claude/project-thread-e2wmbj` | github | 2026-11-01 | 22 | 0 | `examples/mock_icarus` (Fortran ablator + C aeroheating under GRASS), `CoupledRunner` for N roles, `DistributedImplicit`, IQN-ILS secant filtering | — | superseded by 3ygx67 / k9vjky |
| `claude/project-thread-wtb7s1` | github | 2026-10-31 | 15 | 0 | adds `grass_map` (mapping between discretizations), mapped ports, `grass_precice`, IQN-ILS + implicit time windows, ensembles, checkpoint/restart + provenance | — | superseded by e2wmbj |
| `coupling-tests` | github | 2026-11-01 | 24 | 0 | `testbeds/coupling_matrix`: N-role coupling matrix against a serial reference, on top of e2wmbj | — | **rebase-then-land** — but decide first whether `dev_couple_matrix` is the home for this testbed; if so, drop |
| `python-preview` | github | 2026-10-31 | 19 | 0 | `grass_py` + `grass_pyo3` Python bindings and a stable C ABI for composing Apps across extension modules; commit messages say "not for main" | — | **hold** — long-lived preview by its author's own statement |
| `claude/quiet-timing` | github | 2026-09-30 | 1 | 0 | a switch to stop printing the per-system timing table | — | **land** — 1 commit, 0 behind, independent |
| `auto/cubecl-12-coherence-registry-bridge` | gitea | 2026-09-02 | 11 | 0 | `DualBuffer` coherence mediated through the scheduler registry (`GPU`) | — | superseded — already merged into `gpu` → drop the feature branch |
| `auto/cubecl-11-dualbuffer-resize` | gitea | 2026-09-02 | 9 | 0 | `DualBuffer` length can change without losing the device copy (`GPU`) | — | superseded (in `gpu`) → drop |
| `auto/cubecl-00d-ci-llvm-bundle` | gitea | 2026-09-02 | 5 | 0 | pins the `cubecl-cpu` LLVM bundle instead of trusting the network (`GPU`) | — | superseded (in `gpu`) → drop |
| `auto/cubecl-10-grass-compute` | gitea | 2026-09-02 | 3 | 0 | `grass_compute`: generic device machinery so physics crates never own a device (`GPU`) | — | superseded (in `gpu`) → drop |
| `auto/cubecl-00-spike` | gitea | 2026-09-01 | 1 | 0 | `docs/CUBECL-SPIKE.md`, the Stage-0 findings (`GPU`) | — | superseded (in `gpu`) → drop |
| `auto/cubecl-10-grass-compute` | github | 2026-09-01 | 1 | 21 | an earlier, smaller GitHub-side `grass_compute` (`GPU`) | — | superseded by the Gitea `gpu` branch → drop |
| `auto/sparse-routing-metadata` | gitea | 2026-07-12 | 1 | 23 | sparsify routed-exchange metadata with NBX rendezvous | — | superseded — `main` has `de33939 integrate routed failure and sparse nbx hardening` and `crates/grass_multi/tests/sparse_routing_scaling.rs` |
| `auto/routed-failure-agreement` | gitea | 2026-07-12 | 1 | 23 | agree coupled routed-exchange failure across both roles | — | superseded by `de33939` on `main` |
| `cleanup/clippy-strict-20260712` | gitea | 2026-07-12 | 1 | 23 | `needless_borrow` in plugin doc generation | — | superseded — `git diff main..branch -- crates/grass_app/src/plugin.rs` is **empty**; the fix is already on `main` → drop |

Containment chain (verified with `merge-base --is-ancestor`):
`wtb7s1` ⊂ `e2wmbj` ⊂ {`3ygx67`, `k9vjky`} ⊂ `zipsx3` ⊂ `9mkpim` ⊂ {`3qcor2`, `96h1vc`}.

### 4.2 soil — 19 unmerged

| branch | remote | last commit | ahead | behind | what it changes | pinned? | recommendation |
|---|---|---|---|---|---|---|---|
| `claude/project-thread-hgl6ms` | github | 2026-11-27 | 3 | 0 | static groups follow atoms through sort and MPI migration; appending particles is O(1) instead of cloning the store; an empty rank no longer forces a neighbour rebuild every step | — | **land** — newest work, independent, off `main` tip |
| `claude/project-thread-dntf7q` | github | 2026-11-26 | 2 | 0 | `release: bump workspace to 0.1.4 and pin GRASS` (= `aa89792d`) + `ParticleStore::push_default_locals` bulk append | **yes** (`aa89792d`, by `dirt main`) | **land first** — `dirt main` already pins `aa89792d`; until this lands, DIRT `main` cannot be built from SOIL `main` |
| `claude/slots-payload` | github | 2026-11-02 | 34 | 0 | `mkv59u` + `soil_gpu` (GPU storage and particle kernels on `grass_gpu`, neighbour slots with arbitrary payload) (`GPU`) | yes (`8ec1cbe4`, `c5b8a40f`) | **hold** — GPU frozen |
| `claude/project-thread-mkv59u` | github | 2026-11-02 | 30 | 0 | the November integration head: `soil_core::Tag` + `tag-u64`, SOIL particles in GRASS checkpoints, output through `say!`, `soil_follow_mesh` (cut the domain where a FIELD mesh does), partition directory implements `OwnerMap`, opt-in pair list, shared GRASS communicator | **yes** (`8ec1cbe4` by `dev_couple_matrix`; `c5b8a40f` by `dev_soil_dsmc`) | **land** |
| `claude/project-thread-9mkpim` | github | 2026-11-02 | 28 | 0 | as above minus `Tag` | yes (`c5b8a40f`) | superseded by mkv59u |
| `claude/project-thread-zipsx3` | github | 2026-11-02 | 24 | 0 | `soil_follow_mesh`, `OwnerMap`, opt-in pair list, shared communicator | yes (`c5b8a40f`) | superseded by 9mkpim |
| `claude/project-thread-6guszj` | github | 2026-11-01 | 14 | 0 | share infrastructure every particle tier was copying; bins-only neighbour mode; `CommunicationPlugin` provides the `comm` capability | yes (`c5b8a40f`) | superseded by zipsx3 |
| `claude/project-thread-lyr53s` | github | 2026-11-01 | 9 | 0 | multi-period PBC wrap; bins-only neighbour mode; LAMMPS-style atom sort | — | superseded by 6guszj |
| `claude/project-thread-r9jont` | github | 2026-11-01 | 8 | 0 | `CommunicationPlugin` provides the `comm` capability | — | superseded by 6guszj |
| `claude/project-thread-wtb7s1` | github | 2026-11-01 | 6 | 0 | O(changed-rows) particle-store ops, multi-axis shift load balancing, exchange handles slabs wider than half the box, trimmed ghost shell, auto processor grid | — | superseded by r9jont / lyr53s |
| `review/soil-dead-code-cleanup` | gitea | 2026-07-19 | 1 | 0 | removes dead substrate code and repairs MPI validations (−1521 lines) | — | superseded — `git diff aa89792d..branch` leaves **only** the version lines (`0.1.3` vs `0.1.4`) and the `branch = "main"`-vs-`rev` GRASS pin, in 6 `Cargo.toml` files; every one of the 1521 deleted lines is already in `aa89792d` on `claude/project-thread-dntf7q` → drop once dntf7q lands |
| `compat/dirt-0.1.4` | github | 2026-07-19 | 1 | 9 | `compat: pin GRASS for DIRT 0.1.4` (`Cargo.toml` only) | — | superseded by `dntf7q`, which carries the real 0.1.4 bump + pin → drop |
| `auto/cubecl-22-soil-comm` | gitea | 2026-09-02 | 12 | 0 | ghost exchange as a device gather, generated by the derive (`GPU`) | — | superseded (in `gpu`) → drop |
| `auto/cubecl-21-soil-neighbor` | gitea | 2026-09-02 | 10 | 0 | CSR neighbour list on the device, tied to the rebuild (`GPU`) | — | superseded (in `gpu`) → drop |
| `auto/cubecl-20-soil-buffers` | gitea | 2026-09-02 | 7 | 0 | device-resident Atom columns, `AtomDevice` joins the coherence bridge (`GPU`) | — | superseded (in `gpu`) → drop |
| `gpu-wgpu-archive-20260703` | gitea | 2026-07-03 | 7 | 189 | the archived wgpu-29/WGSL port: `soil_gpu` f32 velocity-Verlet kernel, `DualBuffer`, precision abstraction (`GPU`) | — | **hold** — named reference archive; read as a specification, never merged |
| `auto/spmd-role-runtime` | gitea | 2026-07-11 | 1 | 40 | `CommunicationPlugin` keeps an injected role `CommResource` instead of overwriting it, and only registers `finalize_mpi` when it owns the backend | — | superseded — the November line solves the same problem properly ("CommunicationPlugin uses GRASS's shared communicator (`grass_mpi::MpiPlugin`)"); `main` has neither |
| `cleanup/clippy-strict-20260712` | gitea | 2026-07-12 | 1 | 152 | gate MPI-only `comm` items on `mpi_backend` so a no-MPI build has no dead code | — | **rebase-then-land** as a re-derive — `comm.rs` has been restructured on `main` since (the `AtomicBool` import it guards is gone; `unpack_exchanged` is still there). Do not cherry-pick; re-run the no-MPI build and fix what it reports |
| `fix/mpi-exchange` | gitea | 2026-06-14 | 1 | 216 | multi-hop atom migration for >2 procs per periodic dimension (+118/−82 in `soil_core`) | — | superseded — `main` instead chose to *fail hard* on multi-hop migrants (`a4b9c0e`), and the November line genuinely handles it ("exchange handles slabs wider than half the box") → drop |

Containment chain: `wtb7s1` ⊂ {`r9jont`, `lyr53s`} ⊂ `6guszj` ⊂ `zipsx3` ⊂ `9mkpim` ⊂
`mkv59u` ⊂ `slots-payload`. `dntf7q` and `hgl6ms` are **independent of that chain** — both
fork from `main` directly, so they will conflict with it in `soil_core`.

### 4.3 field — 9 unmerged

| branch | remote | last commit | ahead | behind | what it changes | pinned? | recommendation |
|---|---|---|---|---|---|---|---|
| `claude/project-thread-mkv59u` | github | 2026-11-02 | 32 | 5 | the November integration head: `UnstructuredMesh` (partitioned polyhedral FvMesh) + `repartition`, global row numbering and a distributed CSR matrix, `StructuredMapView` as a `grass_map::Discretization`, `grass_linalg` instead of FIELD's own `LinearOperator`/`Vector`, `OwnerMap`, batched non-blocking halo exchange, fields in GRASS checkpoints | **yes** (`28c532a8` by `dev_couple_matrix`) | **land** |
| `claude/project-thread-9mkpim` | github | 2026-11-02 | 29 | 5 | as above minus `repartition` and the distributed CSR matrix | yes (`ef94d931`) | superseded by mkv59u |
| `claude/project-thread-mc1ww4` | github | 2026-11-02 | 23 | 5 | `field_derive` accepts generic stores; corner-complete halo plans for trilinear particle-mesh transfer | yes (`ef94d931`) | superseded by 9mkpim |
| `claude/project-thread-3cb2db` | github | 2026-11-02 | 21 | 5 | corner-complete halo plans; `PartitionDirectory` and the p4est directory implement `OwnerMap` | — | superseded by mc1ww4 |
| `claude/project-thread-zipsx3` | github | 2026-11-02 | 19 | 5 | `OwnerMap`, shared GRASS communicator, drop FIELD's own linear-algebra traits | — | superseded by 3cb2db |
| `claude/project-thread-r9jont` | github | 2026-11-01 | 10 | 5 | `field_transfer::stencil_grad` (CIC weights plus their gradients) from one locate | — | superseded by zipsx3 |
| `claude/project-thread-k9vjky` | github | 2026-11-01 | 10 | 5 | drop FIELD's `LinearOperator`/`Vector` in favour of `grass_linalg` | — | superseded by zipsx3 |
| `claude/project-thread-0q5pmy` | github | 2026-11-01 | 7 | 5 | per-store-per-link halo packing; one batched non-blocking halo exchange; periodic `UniformMesh` axes; `StructuredMapView` | — | superseded by k9vjky / r9jont |
| `auto/spmd-role-runtime` | gitea | 2026-07-11 | 2 | 16 | run p4est forests on an injected solver communicator; **deletes** `field_core/src/partition.rs`, `field_p4est/src/partition.rs` and `tests/partition_directory.rs` | — | **drop** — it removes exactly the partition-directory machinery the November line extends to implement `OwnerMap`. Taking it would undo `3cb2db`/`mkv59u`. If the injected-communicator fix is still wanted, re-derive it on top of `mkv59u` |

Containment chain: `0q5pmy` ⊂ {`k9vjky`, `r9jont`} ⊂ `zipsx3` ⊂ `3cb2db` ⊂ `mc1ww4` ⊂
`9mkpim` ⊂ `mkv59u`.

### 4.4 dirt — 74 unmerged

#### (a) Active November work

| branch | remote | last commit | ahead | behind | what it changes | pinned? | recommendation |
|---|---|---|---|---|---|---|---|
| `claude/project-thread-dntf7q` | github | 2026-11-27 | 44 | 2 | **the fibre/yarn line.** Merges the `soil-0.1.4-migration` (yarn) branch into current `main`, then adds LAMMPS `bpm/guo` bond formulation with Weibull breakage, `dirt_capsule` (sphero-cylinder particle type), bonds spanning MPI ranks, molecule-id intra-molecule contact exclusion, `coeff_restitution` damping, contact-point torque lever, TANGLE capsule handoff, `bench_capsule_yarn_pull` / `bench_yarn_pull_coarse19` / `fake_felted_tension` / `fake_needled_tension`, Schappe vendor calibration | — (but it pins `soil 992138c`, i.e. soil `dntf7q`) | **land** — highest value for the fibrous-TPS work; land the soil `dntf7q` pair first |
| `claude/project-thread-hgl6ms` | github | 2026-11-27 | 3 | 2 | three LAMMPS data-file reader bugs; create bonds whose two ends start on different MPI ranks; `bond_fiber_tensile` uses `Atom::nlocal()` | — | **land** — 3 commits, off `main` tip; pairs with soil `hgl6ms` |
| `claude/dirt-twist-sign` | github | 2026-11-02 | 21 | 2 | the November integration head (`35859def`) + `dirt_granular: twist history keeps its sign when a pair's order flips`. **No `dirt_gpu` crate** — this is the clean CPU-only November tip | **yes** (`35859def` by `dev_couple_matrix`) | **land** |
| `claude/dirt-gpu-sds` | github | 2026-11-02 | 29 | 2 | `dirt-twist-sign` + `dirt_gpu`: spring-based rolling and twisting (LAMMPS models), `examples/gpu_contact` spring-model comparison on both paths (`GPU`) | yes (`35859def`) | **hold** — GPU frozen |
| `claude/project-thread-9mkpim` | github | 2026-11-02 | 19 | 2 | follow SOIL `main`, print through `say!` | — | superseded by `dirt-twist-sign` |
| `claude/project-thread-6guszj` | github | 2026-11-01 | 17 | 2 | take `CorePlugins`, gravity and minimum image from SOIL; build tests/examples against SOIL's private layout | — | superseded by 9mkpim |
| `claude/project-thread-wtb7s1` | github | 2026-11-01 | 14 | 2 | build unit tests and examples against SOIL's private layout; rerun `perf_mpi_scaling` vs LAMMPS after the comm fixes | — | superseded by 6guszj |
| `claude/project-thread-e2wmbj` | github | 2026-10-31 | 1 | 2 | fix examples for SOIL's private Atom layout fields | — | superseded by wtb7s1 |
| `claude/project-thread-234loa` | github | 2026-09-25 | 2 | 2 | register `WallSpringStore` in wall-contact fixtures; migrate tests/examples to the SOIL `aa89792` Atom API | — | superseded — `dntf7q` carries `5d42f8d dirt_wall tests: register WallSpringStore…` and the same migration |
| `python-preview` | github | 2026-10-31 | 2 | 2 | `dirt_py` Python module on the shared `grass_pyo3` App layer; explicitly a preview | — | **hold** — pairs with `grass python-preview` |
| `soil-0.1.4-migration` | github | 2026-09-20 | 33 | 46 | the original yarn/TANGLE line: `dirt_capsule`, Schappe calibration, fake-felt tension workflows, soil-0.1.4 Atom API migration | — | superseded — fully contained in `claude/project-thread-dntf7q` → drop after dntf7q lands |

Containment: `e2wmbj` ⊂ `wtb7s1` ⊂ `6guszj` ⊂ `9mkpim` ⊂ `dirt-twist-sign` ⊂ `dirt-gpu-sds`;
`soil-0.1.4-migration` ⊂ `dntf7q`. `dntf7q` and `hgl6ms` are independent of the
`dirt-twist-sign` chain and of each other.

#### (b) CubeCL series — all GPU, 22 of 24 already on `gpu`

The 23 Gitea `auto/cubecl-*` branches all fork from `46a4eb7` (2026-07-22) and are 4 behind
GitHub `main` (the two 2026-09-09 wall-spring commits); each one's ahead-count below was verified
individually. All 23 are ancestors of Gitea `dirt/gpu` (tip `716e20d`,
`fleet: cubecl-54-mpi-scaling`) **except `auto/cubecl-56-fair-half-list-scaling`**.

**Two branches in this section are *not* contained in `gpu` and must not be deleted:**
`auto/cubecl-56-fair-half-list-scaling` and `auto/cubecl-00-baseline`. The latter is the
odd one out of this section in every respect — it is GitHub-only, forks from `b8ad121`
(2026-07-19) rather than `46a4eb7`, and is 55 behind `main` rather than 4.

| branch | last commit | ahead | what it changes | recommendation |
|---|---|---|---|---|
| `auto/cubecl-54-mpi-scaling` | 2026-09-05 | 77 | MPI scaling study; mechanical citation checking | superseded (= `gpu` tip) → drop |
| `auto/cubecl-38-drop-readback-copies` | 2026-09-05 | 73 | drop readback copies; re-derive the decomposition at the merge | superseded (in `gpu`) → drop |
| `auto/cubecl-48-bond-topology-atomdata` | 2026-09-04 | 62 | move a departing bond row in place rather than cloning the store | superseded (in `gpu`) → drop |
| `auto/cubecl-57-mpi-rank-invariance` | 2026-09-04 | 57 | the kernel path's rank-count dependence is **ordering**, not a bug | superseded (in `gpu`) → drop |
| `auto/cubecl-56-fair-half-list-scaling` | 2026-09-04 | 57 | rescued measurement chain including a **FAILED** MPI-invariance check; `cubecl-cpu` is 2.9×–5.0× slower than native at one thread per rank | **hold** — the only CubeCL branch **not** on `gpu`; it carries a failing check and a measurement others cite. Do not drop |
| `auto/cubecl-53-max-contacts` | 2026-09-04 | 55 | provision contact-history slots from a census instead of `MAX_CONTACTS = 32` | superseded (in `gpu`) → drop |
| `auto/cubecl-49-gitea-pins` | 2026-09-04 | 53 | repoint DIRT's substrate pins at Gitea `gpu`; register `WallSpringStore` in fixtures | superseded (in `gpu`) → drop |
| `auto/cubecl-55-flush-spin` | 2026-09-04 | 47 | price `cubecl-cpu`'s spinning client | superseded (in `gpu`) → drop |
| `auto/dirt-wall-springs-atomdata` | 2026-09-04 | 47 | `fix(dirt_wall): carry wall friction springs across rank boundaries` | superseded — landed on `main` as `41bc99d`/`c34f74e` (2026-09-09) and is in `gpu` → drop |
| `auto/cubecl-50-wall-springs-migration` | 2026-09-04 | 45 | price the wall-spring migration defect and find it is `dirt_wall`'s | superseded (in `gpu`) → drop |
| `auto/cubecl-47-mpi-residency` | 2026-09-04 | 42 | MPI + device residency, five reproductions | superseded (in `gpu`) → drop |
| `auto/cubecl-45-half-list-atomics` | 2026-09-04 | 33 | let the half neighbour list back in where the runtime can take it | superseded (in `gpu`) → drop |
| `auto/cubecl-43-break-instant-seam` | 2026-09-03 | 27 | the parity harness must not read a post-break bond store | superseded (in `gpu`) → drop |
| `auto/cubecl-46-contiguous-blocking` | 2026-09-03 | 27 | make the unit-to-atom mapping a choice; find what caps scaling | superseded (in `gpu`) → drop |
| `auto/cubecl-42-bond-law-revalidate` | 2026-09-03 | 25 | the beam law survives the whole BPM run; the gate agrees | superseded (in `gpu`) → drop |
| `auto/cubecl-41-bond-tag-permutation` | 2026-09-03 | 23 | permute device bond springs instead of rebuilding them | superseded (in `gpu`) → drop |
| `auto/cubecl-36-resident-launch-api` | 2026-09-03 | 21 | a resident launch API, because 91% of a per-call launch is memcpy | superseded (in `gpu`) → drop |
| `auto/cubecl-40-validate` | 2026-09-03 | 17 | prove the kernels on DIRT's own benchmarks; the BPM benchmark FAILS and why | superseded (in `gpu`) → drop |
| `auto/cubecl-35-jit-gap-diagnosis` | 2026-09-03 | 16 | the 8× was host memcpy, not the JIT | superseded (in `gpu`) → drop |
| `auto/cubecl-33-dirt-wall-clump` | 2026-09-03 | 10 | walls and clumps as `#[cube]`; a clump reduction needing no atomics | superseded (in `gpu`) → drop |
| `auto/cubecl-32-dirt-bond` | 2026-09-03 | 8 | the bonded-particle beam law as one `#[cube]` kernel | superseded (in `gpu`) → drop |
| `auto/cubecl-34-jit-cpu-cost` | 2026-09-03 | 7 | JIT-vs-native measurement; recommends against step 3 | superseded (in `gpu`) → drop |
| `auto/cubecl-31-dirt-history` | 2026-09-03 | 5 | a contact history that survives rebuilds and migration | superseded (in `gpu`) → drop |
| `auto/cubecl-30-dirt-granular` | 2026-09-03 | 3 | the granular contact force as one `#[cube]` kernel | superseded (in `gpu`) → drop |
| `auto/cubecl-00-baseline` | github, 2026-09-01 | 2 (−55) | capture the CPU baseline the port will be diffed against (`examples/CUBECL-BASELINE.md`, 803 lines); remove deprecated material constructors | **hold — do not drop.** Of its two commits, only the cleanup is on `main` (`e7f6bc6` has an identical `patch-id` to `main`'s `721a110`). The baseline doc is **not on `gpu`** and not on `main`: `examples/CUBECL-BASELINE.md` exists on this one ref and nowhere else in the repo, and `gpu` has no equivalent (only the `dirt_cubecl/docs/CUBECL-STAGE3*.md` design notes). It is the measured CPU reference the whole port is defined to be diffed against, so dropping this branch destroys it. Preserve the file — ideally re-derive it onto `main` as `examples/CUBECL-BASELINE.md`, after which the branch becomes droppable |

#### (c) Rescue and campaign branches — all stale, all superseded or droppable

| branch | remote | last commit | ahead | behind | what it changes | recommendation |
|---|---|---|---|---|---|---|
| `auto/dirt-column-collapse-current-fail-ensemble` | gitea | 2026-07-26 | 153 | 81 | column-collapse ensemble: lateral escape diagnosis, bed-edge support guard, transient-escape rejection | **drop** — `main` merged the honest-FAIL resolution; this is the longest of four parallel rescue attempts at the same bench |
| `auto/dirt-column-collapse-current-fail-ensemble` | github | 2026-07-25 | 80 | 81 | shorter GitHub-side variant of the same | drop |
| `rescue/dirt128-rescue-20260721` | gitea | 2026-07-21 | 75 | 81 | collapse LAMMPS neighbour cadence; bind figures to a qualified graph | drop (same bench, same dead end) |
| `rescue/dirt128-rescue-20260720b` | gitea | 2026-07-20 | 54 | 81 | require LAMMPS preparation-rest evidence; lengthen equilibration | drop |
| `rescue/dirt128-current-fail-ensemble-final2` | gitea | 2026-07-25 | 1 | 46 | retain frozen support in the LAMMPS terminal witness | drop |
| `rescue/dirt95-independent-20260717` | gitea | 2026-07-17 | 43 | 126 | match LAMMPS SDS pseudo-force and rolling sign conventions; honour the force-history Mindlin law at walls | **rebase-then-land, selectively** — the SDS sign work was redone independently on `claude/dirt-gpu-sds` (`dirt_gpu`: spring-based rolling and twisting, LAMMPS models) and the twist-sign fix is on `claude/dirt-twist-sign`. **The wall Mindlin fix does not survive anywhere — checked, see note below.** Re-derive that one commit (`1ee9c32`) and drop the rest |
| `rescue/dirt95-rederive-20260714` | gitea | 2026-07-14 | 8 | 126 | qualify the repose cross-code formation boundary; adversarial LAMMPS repose sentinel | superseded — contained in `rescue/dirt95-independent-20260717` → drop |
| `rescue/dirt-sph-glass-mur-repose-calibration` | gitea | 2026-07-11 | 7 | 173 | fail closed on unauditable repose calibration | superseded — `main` merged PR #95 ("Blocked: SPH glass-repose calibration needs owner re-scope") → drop |
| `auto/dirt-sph-glass-mur-repose-calibration` | github | 2026-07-20 | 26 | 65 | expose the retired SPH calibration boundary; cross-check the retired citation | superseded by `main` `02f3ddd`/`456e52f` → drop |
| `rescue/dirt160-soil69-compat` | gitea | 2026-07-14 | 1 | 72 | migrate DIRT to the locked particle-store surface | superseded — the SOIL-0.1.4 migration landed instead, via `dntf7q` → drop |
| `review/dirt-material-api-cleanup` | gitea | 2026-07-19 | 1 | 53 | remove deprecated material constructors | superseded — the identical commit is on `main` as `721a110` → drop |
| `auto/dirt-haff-ensemble-kinetic-tc-validation` | gitea | 2026-07-08 | 1 | 229 | run the Haff ensemble seeds from built binaries | drop — one commit, 227 behind |
| `auto/dirt-monkey-shear-lebc-campaign` | gitea | 2026-07-05 | 1 | 435 | `monkey_shear`: S-hook near-tangent monkey, fixes a BPM overlap blow-up | **rebase-then-land** if the LEBC shear campaign is still wanted — the fleet README notes four queued `monkey_shear` LEBC jobs still paused in the `monkey` group. Otherwise drop |
| `gb-bondbreak` | gitea | 2026-07-05 | 1 | 356 | embed bond-breakage benchmark figures | drop |

**The one commit on this branch that is not redone anywhere: `1ee9c32 dirt: honor
force-history Mindlin law at walls`.** It widens the wall tangential history from
`[f64; 3]` to a `WallTangentialHistory { value, contact_radius }` and passes
`tangential_model` into `wall_tangential_force`, so that a wall contact obeys the *same*
selected tangential law as a particle–particle contact. Searched for by identifier
(`WallTangentialHistory`, `contact_radius`, `tangential_model`, `mindlin_rescale`) in
`crates/dirt_wall` on `main`, `gpu`, `claude/dirt-twist-sign`,
`claude/project-thread-dntf7q` and `claude/dirt-gpu-sds`: **no hits on any of them.** On
today's `main` the wall path is still
`wall_tangential_force(…, old_spring: [f64; 3])` with `k_t = 8·g_eff·√(radius·delta)` and a
`WallSpring { tangential: [f64; 3] }` store (`crates/dirt_wall/src/contact.rs:27`,
`src/springs.rs:74`) — it never reads `tangential_model` at all, while
`crates/dirt_granular/src/contact/force.rs:495` implements both `mindlin_rescale` and
`mindlin_rescale/force` for particle–particle contacts with the contact-radius rescale.
So a run that selects `mindlin_rescale/force` gets the force-history law between particles
and the displacement law at walls, silently. That is a defect in shipped DIRT, not just a
stale branch, and it is the reason this branch is `rebase-then-land` rather than `drop`. It
is reported as a follow-up goal rather than fixed here, because fixing it means editing
substrate physics.

#### (d) Pre-history branches with **no common ancestor** with `main`

`git merge-base main <branch>` is **empty** for all of these: DIRT's history was re-rooted,
so they share no commit with today's `main` and cannot be rebased mechanically. Each shows
"726 behind" only because that is all of `main`.

`auto/dirt-timeout-benches-bounded-gate` (85), `auto/dirt-config-driver-4-getting-started-doc`
(84), `auto/dirt-hertz-rebound-lammps-cor-reconcile` (81),
`auto/dirt-config-driver-3-shear-stage` (81), `auto/dirt-column-collapse-status-honesty` (81),
`auto/dirt-convergence-study` (79), `auto/dirt-friendly-config-errors` (71),
`auto/dirt-config-driver-2-granular-case` (69), `auto/dirt-citation-changelog` (69),
`auto/dirt-chung-ooi-2011-benchmarks` (69), `auto/dirt-restart-determinism-bench` (67),
`auto/dirt-lammps-dem-parity` (61), `auto/dirt-config-driver-1-skeleton` (61),
`auto/dirt-kharaz2001-replication` (59), `auto/dirt-bond-breakage-sweep` (59),
`auto/dirt-dmt-sjkr-cohesion-bench` (55), `auto/dirt-twist-friction-bench` (53),
`auto/dirt-polydisperse-validation` (53), `auto/dirt-clump-haff-6of6` (53),
`cubecl` (62), `feat/gpu-bonds` (61, on both remotes), `gpu-wgpu-archive-20260703` (52),
`feat/calibration-benches` (18) — all last touched 2026-06-22 … 2026-07-03.

They form one old stack rooted at `feat/calibration-benches` (24 branch/remote pairs). Their
bench subject matter was redone on the new root and **is present on today's `main`** — I
checked each by name: `examples/bench_chung_ooi_impact`, `bench_kharaz_oblique`,
`bench_dmt_sjkr_cohesion`, `bench_twisting_friction`, `bench_polydisperse_mixing`,
`bench_convergence`, `bench_restart_determinism` and the config-only `examples/run` driver all
exist on `main`.

* **recommendation: drop 20 of them**, with these exceptions:
  * `auto/dirt-citation-changelog` — **drop. This recommendation was corrected.** An earlier
    pass of this document said "re-derive, do not drop", on the grounds that `CITATION.cff`
    and `CHANGELOG.md` are absent from `main`'s tree and so had never been recreated. The
    second half of that is wrong. The branch tip `e70d3d9` has `patch-id`
    `d0115130…`, **identical** to `main`'s own `9fafe36`
    (`docs: make DIRT citeable — CITATION.cff + CHANGELOG + How to cite`, 2026-07-03): the
    commit was recreated on the new root and *did* land on `main`. Both files were then
    removed from `main` deliberately and separately — `9d2aa26 Delete CITATION.cff` and
    `eb6ee8f Delete CHANGELOG.md`, both 2026-07-19 — and the README "How to cite" section
    went with them (`main`'s README has no citation text).
    So re-deriving this branch would **undo a deliberate decision**, not restore lost work.
    Nothing is at risk in dropping it: the content is reachable from `main`'s own history
    forever (`git show 9fafe36:CITATION.cff`), independent of any branch. If DIRT should be
    citeable again that is a fresh decision for Liz, not a branch to rescue — and it should
    be taken knowingly, since someone already reversed it once.
  * `gpu-wgpu-archive-20260703` — **hold**, named reference archive (`dirt_gpu`,
    `CONTACT_HISTORY_DESIGN.md`, `GPU_PLUGIN_DESIGN.md`, `compare_cpu`).
  * `cubecl` and `feat/gpu-bonds` (both remotes) — **hold** under the GPU freeze.
    `feat/gpu-bonds` claims a "3.4×–13×" speedup for a resident bonded-LEBC benchmark. That
    number cannot have been measured on this box (the only Vulkan device here is `llvmpipe`, a
    software rasterizer, `deviceType = PHYSICAL_DEVICE_TYPE_CPU`) and should not be quoted
    until real hardware confirms it.

---

## 5. What new work should branch from

`main` is the wrong base in all four repos today. The order below is forced by the pins.

**Step 1 — unblock DIRT `main` (smallest, highest urgency).**
Land `soil claude/project-thread-dntf7q` (2 commits). `dirt main` already pins `soil aa89792d`,
which lives only there. After this, `soil main` is 0.1.4 and DIRT `main` is reproducible.
`soil review/soil-dead-code-cleanup` and `soil compat/dirt-0.1.4` become droppable the moment
it lands.

**Step 2 — land the November integration line as one cross-repo set**, in dependency order,
pinning each repo to the previous one's new `main`:

1. `grass claude/project-thread-96h1vc` (55 commits) — then cherry-pick the one commit
   `3qcor2` has and `96h1vc` does not (`README: list the full ecosystem…`). Either tip works
   as the base; they differ by exactly one commit each way.
2. `soil claude/project-thread-mkv59u` (30)
3. `field claude/project-thread-mkv59u` (32)
4. `dirt claude/dirt-twist-sign` (21) — the GPU-free November dirt tip

Verification gate for the set: `dev_couple_matrix` must build with its existing `Cargo.lock`
re-pointed at the four new `main` tips. Its lock already names exactly this state
(`grass 1c78bb66`, `soil 8ec1cbe4`, `field 28c532a8`, `dirt 35859def`), so it is the natural
acceptance test. `field claude/project-thread-mkv59u`'s own lock agrees on the grass commit.

**Step 3 — land the two independent November heads, expect conflicts.**
`soil claude/project-thread-hgl6ms` (3) + `dirt claude/project-thread-hgl6ms` (3), and
`dirt claude/project-thread-dntf7q` (44). All three fork from `main` directly rather than from
the step-2 chain, and `dntf7q`/`hgl6ms` both rewrite `soil_core` particle-store internals that
`mkv59u` also rewrites. These need a real rebase, not a merge.

Ancestry is not the whole story here, and §3.1 is the reason: both DIRT branches in this step
pin a SOIL revision that lives only on `soil claude/project-thread-dntf7q`
(`dirt hgl6ms` → `soil aa89792d`, `dirt dntf7q` → `soil 992138cd`). So step 1 is a hard
prerequisite for both, and the only branch in step 3 that could in principle land on its own
is `soil hgl6ms`.

`dirt claude/project-thread-dntf7q` is the branch that matters most for the fibrous-TPS
programme: `dirt_capsule`, LAMMPS `bpm/guo` bonds with Weibull breakage, cross-rank bonds,
yarn-pull benchmarks validated against LAMMPS, TANGLE handoff, and the Schappe vendor
calibration. It is 44 commits ahead of `main` and nothing else contains it.

**Step 4 — then branch new work from `main`.**

**Do not touch** `gpu`, `dev/gpu`, `*-gpu`, and the `hold` rows: `soil claude/slots-payload`,
`dirt claude/dirt-gpu-sds`, `dirt auto/cubecl-56-fair-half-list-scaling`,
`dirt auto/cubecl-00-baseline` (sole copy of `examples/CUBECL-BASELINE.md`), `dirt cubecl`,
`dirt feat/gpu-bonds`, both `gpu-wgpu-archive-20260703` branches, and the two
`python-preview` branches.

**Exactly one branch in this whole triage holds content that exists nowhere else**, and is
therefore the only one whose accidental deletion is unrecoverable: `dirt
auto/cubecl-00-baseline`. `examples/CUBECL-BASELINE.md` appears in exactly one commit
(`ab2762e`) in the entire repository, reachable from that ref and from no other — not from
`main`, not from `gpu`, not from history. Verified with
`git log --all -- examples/CUBECL-BASELINE.md`, which returns that single commit. Everything
else recommended for `drop` below is either on `main`, inside a listed branch, or still in
`main`'s own reachable history.

### Deletion-safe list (nothing depends on these; all content verified present elsewhere)

grass: `cleanup/clippy-strict-20260712`, `auto/sparse-routing-metadata`,
`auto/routed-failure-agreement`, `auto/cubecl-00-spike`, `auto/cubecl-00d-ci-llvm-bundle`,
`auto/cubecl-10-grass-compute` (both remotes), `auto/cubecl-11-dualbuffer-resize`,
`auto/cubecl-12-coherence-registry-bridge`.
soil: `fix/mpi-exchange`, `auto/spmd-role-runtime`, `auto/cubecl-20…22`.
field: `auto/spmd-role-runtime`.
dirt: `auto/cubecl-30…57` except `-56`, `auto/dirt-wall-springs-atomdata`,
`review/dirt-material-api-cleanup`, the four
`column-collapse`/`dirt128` rescues, both `sph-glass-mur-repose-calibration` branches,
`rescue/dirt95-rederive-20260714`, `rescue/dirt160-soil69-compat`,
`auto/dirt-haff-ensemble-kinetic-tc-validation`, `gb-bondbreak`, and the 20 droppable
disjoint-history `auto/dirt-*` / `feat/calibration-benches` branches (i.e. all 24 except
`cubecl`, `feat/gpu-bonds` ×2 and `gpu-wgpu-archive-20260703`;
`auto/dirt-citation-changelog` is now in the droppable set — see §4.4(d)).
Still, after the November line lands: `soil review/soil-dead-code-cleanup`,
`soil compat/dirt-0.1.4`, `dirt soil-0.1.4-migration`,
`dirt claude/project-thread-234loa`, and the superseded intermediate
`claude/project-thread-*` branches in all four repos.

---

## 6. Hygiene problems found while triaging (not fixed here)

1. **`branch = "main"` + a lock pinning a commit that is not on `main`.** `dev_couple_matrix`,
   `dev_field_lbm` and `dev_soil_dsmc` all do this. Any `cargo update` silently drags them
   back to July and breaks the build; `cargo build --locked` cannot be trusted to agree with
   `cargo build`. These should be `rev = "…"` until `main` carries the work.
2. **Three repos have no `Cargo.lock`:** `dev_soil_mpm`, `dev_soil_pic`, `dev_field_fem`.
   Combined with (1) and the missing crates, they cannot build from any published state.
3. **A dead Gitea host is still referenced.** `ssh://git@192.168.0.170:2222/SueHeir/…` appears
   in `dev_soil_sph`, `dev_couple_dem_cfd`, `dev_couple_sph_cfd` and `soil`'s own `Cargo.lock`.
   Current host is `192.168.4.35:2222`.
4. **Four repos depend on sibling checkouts by path** (`dev_field_efvm`,
   `dev_couple_dem_cfd`, `dev_couple_sph_cfd`, `dev_soil_sph`), so their builds depend on
   whatever happens to be checked out in `~/projects` and are not reproducible.
5. **DIRT's history has no common ancestor with 23 of its own branches.** Anyone trying to
   rebase one of them will get an unrelated-histories error, not a conflict.
6. **GitHub carries a PR-merge chain that `main` does not.** Either `main` was rolled back or
   the PRs were merged into the wrong base. Worth settling before the next PR, or the same
   thing will happen again.
7. **Gitea `main` is now a stale mirror in `field` and `dirt`.** Today's fleet merges went to
   GitHub only (`field` `+5`, `dirt` `+2`; see §1). Anyone branching from the Gitea side gets
   yesterday's `main` without being told. Either push `main` to Gitea after each merge, or
   retire one of the two remotes — carrying both without a sync step is what let the July/
   November split in §1 go unnoticed for a month.
8. **Ten branches pin a substrate by `branch = "gpu"`** (§3.1), a floating pin. Their recorded
   state is not reproducible: re-resolving the dependency today gives a different `gpu` tip
   than the one they were measured against.

---

*Produced for goal `ch-substrate-branch-triage`. Data gathered 2026-11-28 against Gitea
`192.168.4.35:2222` and `github.com/SueHeir/*` as of that date. No branch, tag or working tree
outside this document's own worktree was modified.*

*Re-verification pass, same date and same goal, before this document was handed over: the four
`main` tips, dates and commit counts; the 122-branch count and the seven excluded `*-gpu`
branches; the four `dev_couple_matrix` pins and their reachability; the absence of
`grass_linalg`/`grass_map`/`grass_precice` from `grass main`; `dirt main`'s pin of the unmerged
`soil aa89792d`; all seven containment chains; every ahead-count in the CubeCL table; the
three missing lockfiles; and the dead-host references — all reproduced. Two `drop`
recommendations were checked by `patch-id` rather than by commit message:
`review/dirt-material-api-cleanup` is confirmed identical to `main`'s `721a110`, but
`auto/cubecl-00-baseline` was found **not** to be contained in `gpu` and its recommendation was
corrected from `drop` to `hold`. That is the only substantive change this pass made.*

*Third pass, same date and same goal, after re-fetching both remotes. Independently
re-derived rather than re-read: the unmerged-branch enumeration in all four repos (125 pairs,
of which 122 backlog — §2); every `ahead` and `behind` count in §4 (all 34 `behind` cells in
the `field` and `dirt` tables were rewritten, because today's fleet merges moved GitHub `main`
by `+5` and `+2`; every `ahead` count was unchanged); all 30 containment assertions in the
seven chains, each re-run with `merge-base --is-ancestor`; the whole §3 pin audit, by
re-scanning every `Cargo.toml` and `Cargo.lock` in all 15 repos; the reachability of all four
`dev_couple_matrix` pins; `field mkv59u`'s own lock agreeing on `grass 1c78bb66`; the seven
excluded `*-gpu` branches; the three missing lockfiles; and the dead `192.168.0.170` host
references. All reproduced.*

*This pass changed four things. (1) §1 and §2: the two remotes are no longer identical — three
fleet goals landed on GitHub `main` during the day — and the counts and `behind` columns were
corrected accordingly. (2) §3.1 is **new**: every unmerged `soil`/`dirt`/`field` branch tip's
own `Cargo.toml` was read for substrate pins, which had not been done before. It found that
`soil claude/project-thread-dntf7q` keeps two revisions alive that `dirt main` and 24 DIRT
branch refs pin, and that `dirt claude/project-thread-hgl6ms` — listed in step 3 as
independent — pins `soil aa89792d` and so also waits on step 1. (3)
`auto/dirt-citation-changelog` was corrected from **re-derive** to **drop**: its tip has an
identical `patch-id` to `main`'s own `9fafe36`, so the commit did land on `main` and was then
deliberately reverted by `9d2aa26` and `eb6ee8f`; the earlier pass had inferred "never
recreated" from the current tree alone. That also reduces the unrecoverable-content list to a
single branch, `auto/cubecl-00-baseline`, whose uniqueness was re-confirmed with
`git log --all -- examples/CUBECL-BASELINE.md` returning exactly one commit. (4) The
`review/soil-dead-code-cleanup` row now states what its residual diff actually is rather than
calling it a strict subset.*

*Weak spots, stated honestly. Nothing here was built or tested — the goal is report-only, so
no `land` recommendation has been shown to compile, and the acceptance gate proposed in step 2
(`dev_couple_matrix` building against the four new `main` tips) has not been run. The
one-line "what it changes" descriptions come from commit messages and `--stat`, not from
reading the diffs, so a branch could do less than its messages claim — the two exceptions are
`rescue/dirt95-independent-20260717`'s wall commit and `auto/dirt-citation-changelog`, whose
diffs were read in full because a recommendation turned on them. The open question the second
pass left on `rescue/dirt95-independent-20260717` is now **answered** (§4.4(c)): the wall
Mindlin fix survives nowhere, and the gap it closes is still open on `main`. And because
`main` moved twice while this was being written, any count here is a snapshot — re-run §2's
enumeration before acting on a deletion.*
