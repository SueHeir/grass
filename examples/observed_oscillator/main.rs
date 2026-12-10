//! Harmonic oscillator wired to `grass_io` (`InputPlugin`, `TermOutPlugin`, `DumpPlugin`, `RunPlugin`).

use grass_app::prelude::*;
use grass_io::{
    Config, DumpPlugin, DumpSchedule, InputPlugin, RunPlugin, TermOut, TermOutSchedule,
};
use grass_scheduler::prelude::*;
use grass_scheduler::{Res, ResMut};

const CONFIG: &str = include_str!("config.toml");

#[derive(Debug, Clone, Copy, ScheduleSet)]
enum Sim {
    Integrate,
}

struct OscState {
    x: f64,
    v: f64,
    dt: f64,
}

fn integrate(mut s: ResMut<OscState>) {
    let dt = s.dt;
    let a = -s.x;
    s.v += a * dt;
    let dv = s.v;
    s.x += dv * dt;
}

fn report_columns(s: Res<OscState>, mut term_out: ResMut<TermOut>) {
    term_out.set("x", s.x);
    term_out.set("v", s.v);
}

fn main() {
    let mut app = App::new();
    let generating_config = std::env::args().any(|arg| arg == "--generate-config");

    if std::env::args().len() == 1 {
        app.add_resource(Config::from_str(CONFIG));
    }
    app.add_plugins(InputPlugin);

    app.add_resource(OscState {
        x: 1.0,
        v: 0.0,
        dt: 0.05,
    });
    app.add_update_system(integrate, Sim::Integrate);
    app.add_update_system(report_columns, TermOutSchedule::Compute);

    app.add_plugins(grass_io::TermOutPlugin);
    app.add_plugins(DumpPlugin::default());

    app.add_update_system(
        |s: Res<OscState>, mut buf: ResMut<grass_io::DumpBuffer>| {
            buf.payload = format!("{{\"x\":{},\"v\":{}}}", s.x, s.v).into_bytes();
        },
        DumpSchedule::Build,
    );

    app.add_plugins(RunPlugin);
    app.start();
    if generating_config {
        return;
    }

    let s = app.get_resource_ref::<OscState>().expect("OscState");
    println!(
        "observed_oscillator: finished at x = {:.4}, v = {:.4}",
        s.x, s.v
    );
}
