# grass_derive

Proc-macro derives for the GRASS framework.

A `proc-macro = true` crate providing four derives that implement traits defined
elsewhere in the workspace. The generated code references `grass_scheduler::*`,
`grass_multi::*`, and `grass_io::*` literally, so the corresponding crate must
be in your dependency graph.

## Derives

| derive | trait | what it does |
|---|---|---|
| `#[derive(ScheduleSet)]` | [`grass_scheduler::ScheduleSet`](../grass_scheduler/) | For a unit-variant enum, assigns sequential indices in declaration order (0, 1, 2, …) and `name()` from each variant identifier. For a unit struct (`struct Foo;`), assigns `to_index() = 0`. |
| `#[derive(StageEnum)]` | [`grass_scheduler::StageName`](../grass_scheduler/) | For a unit-variant enum whose variants each carry `#[stage("name")]`, binds multi-stage `[[run]]` workflows in TOML to a Rust enum. |
| `#[derive(Namespace)]` | [`grass_multi::Namespace`](../grass_multi/) | For a unit struct, sets `NAME` to the struct identifier. Use [`grass_multi::namespace!`](../grass_multi/) for a custom string. |
| `#[derive(ConfigDescription)]` | [`grass_io::DescribedConfig`](../grass_io/) / `ConfigChoices` | For a named-field config struct with `#[config_description(section = "...")]`, generates `DescribedConfig` from its fields, `serde` attributes, `Default` values, and doc comments. For a unit-variant enum, generates `ConfigChoices`. |

Each derive rejects unsupported inputs with a compile-time error.

## Usage

```rust
use grass_derive::{ConfigDescription, Namespace, ScheduleSet, StageEnum};

#[derive(Clone, Copy, Debug, PartialEq, ScheduleSet)]
enum CfdSchedule { Setup, ComputeFluxes, Integrate, PostStep }

#[derive(Clone, PartialEq, Default, StageEnum)]
enum Phase {
    #[default]
    #[stage("settle")]   Settle,
    #[stage("compress")] Compress,
}

#[derive(Namespace)]
pub struct Cfd; // Namespace::NAME = "Cfd"

#[derive(Default, serde::Deserialize, serde::Serialize, ConfigDescription)]
#[config_description(section = "solver")]
struct SolverConfig {
    /// Time step size.
    #[serde(default)]
    dt: f64,
}
```

## See also

- [`grass_scheduler`](../grass_scheduler/) — defines `ScheduleSet` and `StageName`.
- [`grass_multi`](../grass_multi/) — defines `Namespace` and the `namespace!` macro.
- [`grass_io`](../grass_io/) — defines `DescribedConfig` and `ConfigChoices`.

## License

MIT OR Apache-2.0
