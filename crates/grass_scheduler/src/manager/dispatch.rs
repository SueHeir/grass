#![deny(dead_code)]

use super::{Scheduler, TypeId};

impl Scheduler {
    pub(super) fn run_phase(&mut self, type_id: TypeId, variant: Option<u32>) {
        for idx in 0..self.update_systems.len() {
            let phase = &self.update_systems[idx].1;
            if phase.schedule_type_id == type_id && variant.is_none_or(|index| phase.index == index)
            {
                self.run_update_entry(idx);
            }
        }
    }
}
