use grass_scheduler::{
    first_stage_only, in_stage, in_state, on_enter_stage, on_enter_state, AccessKind,
    CoherenceRegistry, Condition, CurrentState, MirrorBridge, MirrorState, SchedulerManager,
};
use std::any::{Any, TypeId};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

const STATE: usize = 1;
const MANAGER: usize = 2;
const PREDICATES: [&str; 5] = [
    "in_state",
    "on_enter_state",
    "in_stage",
    "on_enter_stage",
    "first_stage_only",
];

fn predicate(name: &str) -> (Box<dyn Condition>, usize) {
    match name {
        "in_state" => (Box::new(in_state(true)), STATE),
        "on_enter_state" => (Box::new(on_enter_state(true)), STATE),
        "in_stage" => (Box::new(in_stage("run")), MANAGER),
        "on_enter_stage" => (Box::new(on_enter_stage("run")), MANAGER),
        "first_stage_only" => (Box::new(first_stage_only()), MANAGER),
        _ => panic!("unknown predicate {name}"),
    }
}

fn resource(slot: usize, active: bool) -> Box<dyn Any> {
    match slot {
        STATE => Box::new(CurrentState(active)),
        MANAGER => Box::new(SchedulerManager {
            index: usize::from(!active),
            stage_name: active.then(|| "run".to_owned()),
            ..SchedulerManager::default()
        }),
        _ => panic!("unknown slot {slot}"),
    }
}

struct Device {
    slot: usize,
    active: Rc<Cell<bool>>,
}

impl MirrorBridge for Device {
    fn download(&self, resources: &[RefCell<Box<dyn Any>>]) {
        resources[self.slot].replace(resource(self.slot, self.active.get()));
    }
}

#[derive(Debug, PartialEq)]
struct Observation {
    passed: bool,
    state: (MirrorState, u64),
    manager: (MirrorState, u64),
}

fn observations(name: &str, initial: bool, plan: &str) -> Vec<Observation> {
    let (mut condition, target) = predicate(name);
    let types = [
        TypeId::of::<CoherenceRegistry>(),
        TypeId::of::<CurrentState<bool>>(),
        TypeId::of::<SchedulerManager>(),
    ];
    let index = HashMap::from([
        (types[0], 0),
        (types[STATE], STATE),
        (types[MANAGER], MANAGER),
    ]);
    let mut registry = CoherenceRegistry::new();
    registry.suppress_warnings = true;
    let active = Rc::new(Cell::new(initial));
    for slot in [STATE, MANAGER] {
        registry.register(
            types[slot],
            Box::new(Device {
                slot,
                active: active.clone(),
            }),
        );
        if slot != target {
            registry.mark_device_dirty(types[slot]);
        }
    }
    registry.resolve_indices(&index);
    let resources: [RefCell<Box<dyn Any>>; 3] = [
        RefCell::new(Box::new(registry)),
        RefCell::new(resource(STATE, initial)),
        RefCell::new(resource(MANAGER, initial)),
    ];
    assert!(condition.prepare(&index, &resources).is_empty());
    let mut results = Vec::new();
    for action in plan.chars() {
        match action {
            '.' => {}
            '0' | '1' => {
                active.set(action == '1');
                resources[0]
                    .borrow_mut()
                    .downcast_mut::<CoherenceRegistry>()
                    .unwrap()
                    .mark_device_dirty(types[target]);
            }
            _ => panic!("unknown action {action}"),
        }
        let passed = condition.evaluate_with_coherence(&resources, Some(0));
        let cell = resources[0].borrow();
        let registry = cell.downcast_ref::<CoherenceRegistry>().unwrap();
        let mirror = |ty| (registry.state(ty).unwrap(), registry.syncs(ty));
        results.push(Observation {
            passed,
            state: mirror(types[STATE]),
            manager: mirror(types[MANAGER]),
        });
    }
    results
}

#[test]
fn predicates_declare_only_the_resolved_read() {
    for name in PREDICATES {
        let (mut condition, target) = predicate(name);
        assert!(condition.accesses().is_empty(), "{name}");
        for offset in [0, 5] {
            let index = HashMap::from([
                (TypeId::of::<CurrentState<bool>>(), STATE + offset),
                (TypeId::of::<SchedulerManager>(), MANAGER + offset),
            ]);
            assert!(condition.prepare(&index, &[]).is_empty());
            assert_eq!(
                condition.accesses(),
                &[(target + offset, AccessKind::Read)],
                "{name}"
            );
        }
        assert_eq!(condition.prepare(&HashMap::new(), &[]).len(), 1);
        assert!(condition.accesses().is_empty(), "{name}");
    }
}

#[test]
fn predicates_download_before_testing_and_rearm_on_exit() {
    for name in PREDICATES {
        let results = observations(name, false, "1.01");
        let passed: Vec<_> = results.iter().map(|step| step.passed).collect();
        assert_eq!(
            passed,
            [true, !name.starts_with("on_enter"), false, true],
            "{name}"
        );
        for (step, syncs) in results.iter().zip([1, 1, 2, 3]) {
            let (read, untouched) = if predicate(name).1 == STATE {
                (step.state, step.manager)
            } else {
                (step.manager, step.state)
            };
            assert_eq!(read, (MirrorState::Coherent, syncs), "{name}");
            assert_eq!(untouched, (MirrorState::DeviceDirty, 0), "{name}");
        }
    }
}

#[test]
#[ignore = "requires lake build in proof/; run by Lean CI"]
fn predicate_coherence_matches_lean() {
    let oracle = std::process::Command::new("lake")
        .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../../proof"))
        .args(["env", "lean", "--run", "PredicateCases.lean"])
        .output()
        .expect("run Lean predicate coherence model");
    assert!(
        oracle.status.success(),
        "{}{}",
        String::from_utf8_lossy(&oracle.stdout),
        String::from_utf8_lossy(&oracle.stderr)
    );
    let cases = String::from_utf8(oracle.stdout).unwrap();
    let mut seen = HashSet::new();
    for line in cases.lines() {
        let (case, expected) = line.split_once(':').unwrap();
        let [name, initial, plan]: [&str; 3] = case
            .split_whitespace()
            .collect::<Vec<_>>()
            .try_into()
            .unwrap();
        let initial = initial.parse::<bool>().unwrap();
        assert_eq!(plan.len(), 4);
        assert!(seen.insert((name, initial, plan)), "duplicate case {case}");
        let actual = observations(name, initial, plan)
            .into_iter()
            .map(|step| {
                let (state, s) = step.state;
                let (manager, m) = step.manager;
                format!("{},{state:?},{s},{manager:?},{m}", step.passed)
            })
            .collect::<Vec<_>>()
            .join(";");
        assert_eq!(actual, expected, "{case}");
    }
    assert_eq!(seen.len(), PREDICATES.len() * 2 * 3usize.pow(4));
}
