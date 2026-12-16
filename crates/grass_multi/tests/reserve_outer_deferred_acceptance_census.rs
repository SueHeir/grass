use grass_multi::{OuterIteration, Relaxation};

type Order = [usize; 3];
type Profile = [Order; 6];
type State = [i32; 6];

const ORDERS: [Order; 6] = [
    [0, 1, 2],
    [0, 2, 1],
    [1, 0, 2],
    [1, 2, 0],
    [2, 0, 1],
    [2, 1, 0],
];
const CAP: u32 = 7;

fn profiles() -> impl Iterator<Item = Profile> {
    (0..6usize.pow(6)).map(|mut code| {
        std::array::from_fn(|_| {
            let order = ORDERS[code % 6];
            code /= 6;
            order
        })
    })
}

fn round(profile: &Profile, current: State) -> State {
    let mut next = current;
    for p in 0..3 {
        // Eligibility is frozen even if an earlier arrival displaces this proposer.
        if current[3..].contains(&(p as i32)) {
            continue;
        }
        let r = profile[p][current[p] as usize];
        next[p] += 1;
        let held = &mut next[3 + r];
        let winner = profile[3 + r]
            .iter()
            .copied()
            .find(|&candidate| candidate == p || candidate as i32 == *held)
            .unwrap();
        *held = winner as i32;
    }
    next
}

fn run(profile: &Profile, relaxation: Relaxation) -> (usize, State) {
    let initial: State = [0, 0, 0, -1, -1, -1];
    let mut outer = OuterIteration::new(initial.map(f64::from).to_vec(), relaxation, 0.0, CAP);
    assert_eq!(outer.input(), initial.map(f64::from));
    assert_eq!(outer.iters(), 0);
    assert!(!outer.done() && !outer.converged());

    for step in 1..=CAP {
        let current: State = std::array::from_fn(|i| outer.input()[i] as i32);
        let next = round(profile, current);
        let squared: i32 = (0..6).map(|i| (next[i] - current[i]).pow(2)).sum();
        let norm = f64::from(squared).sqrt();
        let (raw, expected_norm) = match relaxation {
            Relaxation::Fixed(1.0) => (next.map(f64::from), norm),
            Relaxation::Fixed(0.5) => (
                std::array::from_fn(|i| f64::from(2 * next[i] - current[i])),
                2.0 * norm,
            ),
            _ => unreachable!(),
        };
        let returned = outer.observe(&raw);
        assert_eq!(returned, next.map(f64::from), "{profile:?}, step {step}");
        let state: State = std::array::from_fn(|i| returned[i] as i32);
        assert_eq!(outer.input(), state.map(f64::from));
        assert_eq!(outer.iters(), step);
        let residual = outer.residual_norm();
        assert!(
            residual.is_finite() && (residual - expected_norm).abs() <= 1e-12,
            "{profile:?}, step {step}: {residual} vs {expected_norm}"
        );
        let unchanged = current == next;
        assert_eq!(outer.converged(), unchanged);
        assert_eq!(outer.done(), unchanged);
        if unchanged {
            assert!(step < CAP);
            return (step as usize - 1, state);
        }
    }
    panic!("no unchanged round for {profile:?}");
}

#[test]
fn full_step_round_and_proposal_census() {
    let mut rounds = [0usize; 5];
    let mut proposals = [0usize; 5];
    for profile in profiles() {
        let (changes, state) = run(&profile, Relaxation::Fixed(1.0));
        let total = state[..3].iter().sum::<i32>() as usize;
        rounds[changes - 1] += 1;
        proposals[total - 3] += 1;
    }
    assert_eq!(rounds, [10368, 18144, 14256, 3240, 648]);
    assert_eq!(proposals, [10368, 15552, 14256, 5832, 648]);
}

fn rank(order: Order, partner: usize) -> usize {
    order.iter().position(|&id| id == partner).unwrap()
}

// A matching maps each receiver to its proposer.
fn stable(profile: &Profile, matching: Order) -> bool {
    for (r, &incumbent) in matching.iter().enumerate() {
        for &p in profile[3 + r].iter().take_while(|&&p| p != incumbent) {
            let assigned = rank(matching, p);
            if rank(profile[p], r) < rank(profile[p], assigned) {
                return false;
            }
        }
    }
    true
}

#[test]
fn half_step_stable_matching_census_and_proposer_optimality() {
    let mut counts = [0usize; 3];
    for profile in profiles() {
        let (_, state) = run(&profile, Relaxation::Fixed(0.5));
        let held: Order = std::array::from_fn(|r| state[3 + r] as usize);
        let mut best = [3; 3];
        let mut count = 0;
        let mut found = false;
        for matching in ORDERS {
            if !stable(&profile, matching) {
                continue;
            }
            count += 1;
            found |= matching == held;
            for (r, p) in matching.into_iter().enumerate() {
                best[p] = best[p].min(rank(profile[p], r));
            }
        }
        assert!(found, "{profile:?}: {held:?} is not stable");
        counts[count - 1] += 1;
        for (r, p) in held.into_iter().enumerate() {
            assert_eq!(r, profile[p][best[p]], "{profile:?}, proposer {p}");
        }
    }
    assert_eq!(counts, [34080, 11484, 1092]);
}
