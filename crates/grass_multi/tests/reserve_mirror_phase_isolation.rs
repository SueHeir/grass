use grass_multi::{Physics, RemoteMirrorPhysics, Transport, TransportError};
use std::any::{type_name, TypeId};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

#[derive(Clone)]
struct Script {
    sent: Arc<Mutex<Vec<Vec<u8>>>>,
    replies: Arc<Mutex<VecDeque<Vec<u8>>>>,
}

impl Transport for Script {
    fn try_send(&self, payload: &[u8]) -> Result<(), TransportError> {
        self.sent.lock().unwrap().push(payload.to_vec());
        Ok(())
    }

    fn try_recv(&self) -> Result<Vec<u8>, TransportError> {
        Ok(self
            .replies
            .lock()
            .unwrap()
            .pop_front()
            .expect("unexpected receive"))
    }
}

impl Script {
    fn assert_phase(&self, expected: &[u8], remaining: usize) {
        let frames = std::mem::take(&mut *self.sent.lock().unwrap());
        assert_eq!(frames, [expected]);
        assert_eq!(self.replies.lock().unwrap().len(), remaining);
    }
}

fn write<T: 'static>(mirror: &RemoteMirrorPhysics, value: T) {
    let ty = TypeId::of::<T>();
    let cell = mirror.resource_cell(ty).unwrap();
    *cell.borrow_mut().downcast_mut::<T>().unwrap() = value;
    Physics::mark_resource_written(mirror, ty);
}

fn read<T: Copy + 'static>(mirror: &RemoteMirrorPhysics) -> T {
    let ty = TypeId::of::<T>();
    mirror.validate_resource_read(ty, type_name::<T>());
    *mirror
        .resource_cell(ty)
        .unwrap()
        .borrow()
        .downcast_ref::<T>()
        .unwrap()
}

fn fixture() -> (RemoteMirrorPhysics, Script) {
    let script = Script {
        sent: Arc::default(),
        replies: Arc::new(Mutex::new(VecDeque::from([
            vec![0x78, 0x56, 0x34, 0x12],
            vec![1],
            vec![0],
        ]))),
    };
    let mut mirror = RemoteMirrorPhysics::new("peer", Box::new(script.clone()));
    mirror.add_send_at_setup::<f64>();
    mirror.add_send_each_iter::<i32>();
    mirror.add_recv_at_setup::<u32>();
    mirror.add_recv_each_iter::<bool>();
    write(&mirror, 3.25_f64);
    write(&mirror, -17_i32);
    (mirror, script)
}

#[test]
fn prepare_only_clears_and_freshens_setup_slots() {
    let (mut mirror, script) = fixture();
    assert!(mirror.resource_coherence::<f64>().unwrap().dirty);
    assert!(mirror.resource_coherence::<i32>().unwrap().dirty);
    assert!(!mirror.resource_coherence::<u32>().unwrap().fresh);
    assert!(!mirror.resource_coherence::<bool>().unwrap().fresh);

    mirror.try_prepare().unwrap();

    script.assert_phase(&3.25_f64.to_le_bytes(), 2);
    assert!(!mirror.resource_coherence::<f64>().unwrap().dirty);
    assert!(mirror.resource_coherence::<i32>().unwrap().dirty);
    assert!(mirror.resource_coherence::<u32>().unwrap().fresh);
    assert!(!mirror.resource_coherence::<bool>().unwrap().fresh);
    assert_eq!(read::<u32>(&mirror), 0x1234_5678);
}

#[test]
fn steps_resend_clean_iteration_data_and_preserve_setup_receive() {
    let (mut mirror, script) = fixture();
    mirror.try_prepare().unwrap();
    script.assert_phase(&3.25_f64.to_le_bytes(), 2);

    for (expected, remaining) in [(true, 1), (false, 0)] {
        mirror.try_step().unwrap();

        script.assert_phase(&(-17_i32).to_le_bytes(), remaining);
        assert!(!mirror.resource_coherence::<i32>().unwrap().dirty);
        assert!(mirror.resource_coherence::<bool>().unwrap().fresh);
        assert_eq!(read::<bool>(&mirror), expected);
        assert!(mirror.resource_coherence::<u32>().unwrap().fresh);
        assert_eq!(read::<u32>(&mirror), 0x1234_5678);
    }
}
