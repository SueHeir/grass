//! Lazy host-device mirror coherence mediated by the scheduler.

use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use crate::AccessKind;

/// Coherence state of a single host-device mirror.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MirrorState {
    /// Host and device copies agree.
    Coherent,
    /// Host copy was modified; device copy is stale.
    HostDirty,
    /// Device copy was modified; host copy is stale.
    DeviceDirty,
}

/// Transfers a mirror's data from device to host.
///
/// Implementations must not borrow the [`CoherenceRegistry`] cell during [`download`](Self::download).
pub trait MirrorBridge: 'static {
    /// Resolves any resource indices the bridge needs once the resource table is finalized.
    fn resolve(&mut self, _index: &HashMap<TypeId, usize>) {}

    /// Downloads the device copy into the corresponding host resource(s).
    fn download(&self, resources: &[RefCell<Box<dyn Any>>]);
}

struct MirrorEntry {
    trigger_type: TypeId,
    trigger_index: usize,
    state: MirrorState,
    syncs: u64,
    bridge: Box<dyn MirrorBridge>,
    warned: HashSet<String>,
}

/// Scheduler resource tracking host-device mirrors and their coherence state.
pub struct CoherenceRegistry {
    mirrors: Vec<MirrorEntry>,
    /// Suppresses per-sync residency-loss warnings when `true`.
    pub suppress_warnings: bool,
}

impl Default for CoherenceRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl CoherenceRegistry {
    /// Creates an empty registry; honors `SIM_SUPPRESS_WARNINGS`.
    pub fn new() -> Self {
        CoherenceRegistry {
            mirrors: Vec::new(),
            suppress_warnings: std::env::var("SIM_SUPPRESS_WARNINGS").is_ok(),
        }
    }

    /// Registers or replaces the mirror triggered by `trigger_type`.
    pub fn register(&mut self, trigger_type: TypeId, bridge: Box<dyn MirrorBridge>) {
        if let Some(existing) = self
            .mirrors
            .iter_mut()
            .find(|m| m.trigger_type == trigger_type)
        {
            existing.bridge = bridge;
            existing.state = MirrorState::Coherent;
            existing.trigger_index = usize::MAX;
            return;
        }
        self.mirrors.push(MirrorEntry {
            trigger_type,
            trigger_index: usize::MAX,
            state: MirrorState::Coherent,
            syncs: 0,
            bridge,
            warned: HashSet::new(),
        });
    }

    /// Resolves each mirror's trigger slot and bridge indices from the scheduler resource map.
    pub fn resolve_indices(&mut self, index: &HashMap<TypeId, usize>) {
        for m in &mut self.mirrors {
            m.trigger_index = index.get(&m.trigger_type).copied().unwrap_or(usize::MAX);
            m.bridge.resolve(index);
        }
    }

    /// Marks the device copy authoritative for `trigger_type`.
    pub fn mark_device_dirty(&mut self, trigger_type: TypeId) {
        if let Some(m) = self
            .mirrors
            .iter_mut()
            .find(|m| m.trigger_type == trigger_type)
        {
            m.state = MirrorState::DeviceDirty;
        }
    }

    /// Clears `HostDirty` to `Coherent` and returns `true` if the caller must upload to device.
    pub fn take_host_dirty(&mut self, trigger_type: TypeId) -> bool {
        if let Some(m) = self
            .mirrors
            .iter_mut()
            .find(|m| m.trigger_type == trigger_type)
        {
            if m.state == MirrorState::HostDirty {
                m.state = MirrorState::Coherent;
                return true;
            }
        }
        false
    }

    /// Returns the current coherence state for `trigger_type`, if registered.
    pub fn state(&self, trigger_type: TypeId) -> Option<MirrorState> {
        self.mirrors
            .iter()
            .find(|m| m.trigger_type == trigger_type)
            .map(|m| m.state)
    }

    /// Returns the number of device-to-host syncs forced by host consumers.
    pub fn syncs(&self, trigger_type: TypeId) -> u64 {
        self.mirrors
            .iter()
            .find(|m| m.trigger_type == trigger_type)
            .map(|m| m.syncs)
            .unwrap_or(0)
    }

    fn touches_any_trigger(&self, accesses: &[(usize, AccessKind)]) -> bool {
        accesses
            .iter()
            .any(|(idx, _)| self.mirrors.iter().any(|m| m.trigger_index == *idx))
    }
}

#[inline]
fn is_self_managed(coh_index: usize, accesses: &[(usize, AccessKind)]) -> bool {
    accesses.iter().any(|(idx, _)| *idx == coh_index)
}

pub(crate) fn ensure_coherent(
    resources: &[RefCell<Box<dyn Any>>],
    coh_index: usize,
    accesses: &[(usize, AccessKind)],
    sys_name: &str,
) {
    if accesses.is_empty() || is_self_managed(coh_index, accesses) {
        return;
    }
    let mut guard = resources[coh_index].borrow_mut();
    let reg = guard
        .downcast_mut::<CoherenceRegistry>()
        .expect("coherence: resource at coh_index is not a CoherenceRegistry");
    if !reg.touches_any_trigger(accesses) {
        return;
    }
    let suppress = reg.suppress_warnings;
    for (idx, _kind) in accesses {
        for m in reg.mirrors.iter_mut() {
            if m.trigger_index == *idx && m.state == MirrorState::DeviceDirty {
                // `resources[coh_index]` is held borrowed here; the bridge must only borrow other cells.
                m.bridge.download(resources);
                m.state = MirrorState::Coherent;
                m.syncs += 1;
                if !suppress && m.warned.insert(sys_name.to_string()) {
                    eprintln!(
                        "[coherence] system `{}` forced a device→host sync — residency lost this tick (mirror sync #{})",
                        sys_name, m.syncs
                    );
                }
            }
        }
    }
}

pub(crate) fn mark_writes(
    resources: &[RefCell<Box<dyn Any>>],
    coh_index: usize,
    accesses: &[(usize, AccessKind)],
) {
    if accesses.is_empty() || is_self_managed(coh_index, accesses) {
        return;
    }
    let mut guard = resources[coh_index].borrow_mut();
    let reg = guard
        .downcast_mut::<CoherenceRegistry>()
        .expect("coherence: resource at coh_index is not a CoherenceRegistry");
    for (idx, kind) in accesses {
        if *kind == AccessKind::Write {
            for m in reg.mirrors.iter_mut() {
                if m.trigger_index == *idx {
                    m.state = MirrorState::HostDirty;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeAtom(i32);
    struct FakeGpu(i32);

    struct FakeBridge {
        atom_idx: usize,
        gpu_idx: usize,
    }
    impl MirrorBridge for FakeBridge {
        fn download(&self, res: &[RefCell<Box<dyn Any>>]) {
            let gpu_val = res[self.gpu_idx]
                .borrow()
                .downcast_ref::<FakeGpu>()
                .unwrap()
                .0;
            res[self.atom_idx]
                .borrow_mut()
                .downcast_mut::<FakeAtom>()
                .unwrap()
                .0 = gpu_val;
        }
    }

    fn setup() -> (Vec<RefCell<Box<dyn Any>>>, usize, usize) {
        let (atom_idx, coh_idx, gpu_idx) = (0usize, 1usize, 2usize);
        let mut reg = CoherenceRegistry::new();
        reg.suppress_warnings = true;
        reg.register(
            TypeId::of::<FakeAtom>(),
            Box::new(FakeBridge { atom_idx, gpu_idx }),
        );
        let mut index = HashMap::new();
        index.insert(TypeId::of::<FakeAtom>(), atom_idx);
        reg.resolve_indices(&index);
        let resources: Vec<RefCell<Box<dyn Any>>> = vec![
            RefCell::new(Box::new(FakeAtom(0))),
            RefCell::new(Box::new(reg)),
            RefCell::new(Box::new(FakeGpu(99))),
        ];
        (resources, coh_idx, atom_idx)
    }

    fn reg_ref(resources: &[RefCell<Box<dyn Any>>], coh: usize) -> MirrorState {
        resources[coh]
            .borrow()
            .downcast_ref::<CoherenceRegistry>()
            .unwrap()
            .state(TypeId::of::<FakeAtom>())
            .unwrap()
    }

    #[test]
    fn device_dirty_read_pulls_and_counts() {
        let (res, coh, atom) = setup();
        res[coh]
            .borrow_mut()
            .downcast_mut::<CoherenceRegistry>()
            .unwrap()
            .mark_device_dirty(TypeId::of::<FakeAtom>());
        ensure_coherent(&res, coh, &[(atom, AccessKind::Read)], "reader_sys");
        assert_eq!(res[atom].borrow().downcast_ref::<FakeAtom>().unwrap().0, 99);
        assert_eq!(reg_ref(&res, coh), MirrorState::Coherent);
        let syncs = res[coh]
            .borrow()
            .downcast_ref::<CoherenceRegistry>()
            .unwrap()
            .syncs(TypeId::of::<FakeAtom>());
        assert_eq!(syncs, 1);
    }

    #[test]
    fn coherent_read_is_noop() {
        let (res, coh, atom) = setup();
        ensure_coherent(&res, coh, &[(atom, AccessKind::Read)], "reader_sys");
        assert_eq!(res[atom].borrow().downcast_ref::<FakeAtom>().unwrap().0, 0);
        assert_eq!(reg_ref(&res, coh), MirrorState::Coherent);
    }

    #[test]
    fn write_marks_host_dirty_and_take_clears() {
        let (res, coh, atom) = setup();
        mark_writes(&res, coh, &[(atom, AccessKind::Write)]);
        assert_eq!(reg_ref(&res, coh), MirrorState::HostDirty);
        let took = res[coh]
            .borrow_mut()
            .downcast_mut::<CoherenceRegistry>()
            .unwrap()
            .take_host_dirty(TypeId::of::<FakeAtom>());
        assert!(took);
        assert_eq!(reg_ref(&res, coh), MirrorState::Coherent);
        let took2 = res[coh]
            .borrow_mut()
            .downcast_mut::<CoherenceRegistry>()
            .unwrap()
            .take_host_dirty(TypeId::of::<FakeAtom>());
        assert!(!took2);
    }

    #[test]
    fn self_managed_system_is_skipped() {
        let (res, coh, atom) = setup();
        res[coh]
            .borrow_mut()
            .downcast_mut::<CoherenceRegistry>()
            .unwrap()
            .mark_device_dirty(TypeId::of::<FakeAtom>());
        ensure_coherent(
            &res,
            coh,
            &[(atom, AccessKind::Write), (coh, AccessKind::Write)],
            "resident_step",
        );
        assert_eq!(res[atom].borrow().downcast_ref::<FakeAtom>().unwrap().0, 0);
        assert_eq!(reg_ref(&res, coh), MirrorState::DeviceDirty);
        mark_writes(
            &res,
            coh,
            &[(atom, AccessKind::Write), (coh, AccessKind::Write)],
        );
        assert_eq!(reg_ref(&res, coh), MirrorState::DeviceDirty);
    }

    #[test]
    fn device_dirty_write_downloads_then_marks_host_dirty() {
        let (res, coh, atom) = setup();
        res[coh]
            .borrow_mut()
            .downcast_mut::<CoherenceRegistry>()
            .unwrap()
            .mark_device_dirty(TypeId::of::<FakeAtom>());

        ensure_coherent(&res, coh, &[(atom, AccessKind::Write)], "writer_sys");
        assert_eq!(res[atom].borrow().downcast_ref::<FakeAtom>().unwrap().0, 99);
        assert_eq!(reg_ref(&res, coh), MirrorState::Coherent);

        res[atom].borrow_mut().downcast_mut::<FakeAtom>().unwrap().0 += 1;
        mark_writes(&res, coh, &[(atom, AccessKind::Write)]);
        assert_eq!(reg_ref(&res, coh), MirrorState::HostDirty);
        assert_eq!(
            res[atom].borrow().downcast_ref::<FakeAtom>().unwrap().0,
            100
        );
    }

    #[test]
    fn multiple_mirrors_and_reregistration_transitions() {
        struct SecondHost(i32);
        struct SecondBridge {
            slot: usize,
            val: i32,
        }
        impl MirrorBridge for SecondBridge {
            fn resolve(&mut self, index: &HashMap<TypeId, usize>) {
                self.slot = index[&TypeId::of::<SecondHost>()];
            }
            fn download(&self, res: &[RefCell<Box<dyn Any>>]) {
                res[self.slot]
                    .borrow_mut()
                    .downcast_mut::<SecondHost>()
                    .unwrap()
                    .0 = self.val;
            }
        }

        let (atom_idx, coh_idx, gpu_idx, second_idx) = (0usize, 1usize, 2usize, 3usize);
        let mut reg = CoherenceRegistry::new();
        reg.suppress_warnings = true;
        reg.register(
            TypeId::of::<FakeAtom>(),
            Box::new(FakeBridge { atom_idx, gpu_idx }),
        );
        reg.register(
            TypeId::of::<SecondHost>(),
            Box::new(SecondBridge {
                slot: usize::MAX,
                val: 10,
            }),
        );
        reg.mark_device_dirty(TypeId::of::<SecondHost>());
        // Re-registering resets state to Coherent and replaces the bridge.
        reg.register(
            TypeId::of::<SecondHost>(),
            Box::new(SecondBridge {
                slot: usize::MAX,
                val: 77,
            }),
        );
        assert_eq!(
            reg.state(TypeId::of::<SecondHost>()),
            Some(MirrorState::Coherent)
        );

        let mut index = HashMap::new();
        index.insert(TypeId::of::<FakeAtom>(), atom_idx);
        index.insert(TypeId::of::<SecondHost>(), second_idx);
        reg.resolve_indices(&index);
        reg.mark_device_dirty(TypeId::of::<FakeAtom>());
        reg.mark_device_dirty(TypeId::of::<SecondHost>());

        let res: Vec<RefCell<Box<dyn Any>>> = vec![
            RefCell::new(Box::new(FakeAtom(0))),
            RefCell::new(Box::new(reg)),
            RefCell::new(Box::new(FakeGpu(42))),
            RefCell::new(Box::new(SecondHost(0))),
        ];

        ensure_coherent(
            &res,
            coh_idx,
            &[
                (atom_idx, AccessKind::Read),
                (second_idx, AccessKind::Write),
            ],
            "multi_mirror_sys",
        );
        mark_writes(
            &res,
            coh_idx,
            &[
                (atom_idx, AccessKind::Read),
                (second_idx, AccessKind::Write),
            ],
        );

        assert_eq!(
            res[atom_idx].borrow().downcast_ref::<FakeAtom>().unwrap().0,
            42
        );
        assert_eq!(
            res[second_idx]
                .borrow()
                .downcast_ref::<SecondHost>()
                .unwrap()
                .0,
            77
        );
        let coh = res[coh_idx]
            .borrow()
            .downcast_ref::<CoherenceRegistry>()
            .unwrap()
            .state(TypeId::of::<FakeAtom>());
        assert_eq!(coh, Some(MirrorState::Coherent));
        let coh2 = res[coh_idx]
            .borrow()
            .downcast_ref::<CoherenceRegistry>()
            .unwrap()
            .state(TypeId::of::<SecondHost>());
        assert_eq!(coh2, Some(MirrorState::HostDirty));
    }
}
