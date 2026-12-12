use grass_multi::{
    Physics, RemoteMirrorPhysics, RemotePumpDirection, RemotePumpError, RemotePumpPhase, Transport,
    TransportError, TransportOperation, Wire,
};
use std::any::TypeId;
use std::sync::{Arc, Mutex};

#[derive(Default, Clone, Copy)]
struct Tag<const ID: u8>;

impl<const ID: u8> Wire for Tag<ID> {
    fn pack(&self) -> Vec<u8> {
        vec![ID]
    }

    fn unpack(buf: &[u8]) -> Self {
        assert_eq!(buf, &[ID]);
        Self
    }
}

type Attempts = Arc<Mutex<Vec<Vec<u8>>>>;

struct FailSecondSend(Attempts);

impl Transport for FailSecondSend {
    fn try_send(&self, payload: &[u8]) -> Result<(), TransportError> {
        let mut attempts = self.0.lock().unwrap();
        attempts.push(payload.to_vec());
        if attempts.len() == 2 {
            return Err(TransportError::new(
                self.transport_name(),
                TransportOperation::Send,
                "second send failed",
            ));
        }
        Ok(())
    }

    fn try_recv(&self) -> Result<Vec<u8>, TransportError> {
        panic!("unexpected receive on send-only mirror")
    }
}

fn dirty_flags(mirror: &RemoteMirrorPhysics) -> [bool; 2] {
    [
        mirror.resource_coherence::<Tag<17>>().unwrap().dirty,
        mirror.resource_coherence::<Tag<42>>().unwrap().dirty,
    ]
}

fn dirty_mirror() -> (RemoteMirrorPhysics, Attempts) {
    let attempts = Attempts::default();
    let mut mirror = RemoteMirrorPhysics::new("peer", Box::new(FailSecondSend(attempts.clone())));
    mirror.add_send_each_iter::<Tag<17>>();
    mirror.add_send_each_iter::<Tag<42>>();
    assert_eq!(dirty_flags(&mirror), [false, false]);
    Physics::mark_resource_written(&mirror, TypeId::of::<Tag<17>>());
    Physics::mark_resource_written(&mirror, TypeId::of::<Tag<42>>());
    assert_eq!(dirty_flags(&mirror), [true, true]);
    (mirror, attempts)
}

#[test]
fn second_send_failure_reports_slot_one_and_keeps_both_types_dirty() {
    let (mut mirror, attempts) = dirty_mirror();
    let RemotePumpError::Transport(err) = mirror.try_step().unwrap_err() else {
        panic!("expected a transport error");
    };

    assert_eq!(err.phase(), RemotePumpPhase::EachIter);
    assert_eq!(err.direction(), RemotePumpDirection::Send);
    assert_eq!(err.slot_index(), 1);
    assert_eq!(attempts.lock().unwrap().as_slice(), [vec![17], vec![42]]);
    assert_eq!(dirty_flags(&mirror), [true, true]);
}

#[test]
fn retry_resends_the_entire_batch_and_clears_both_types() {
    let (mut mirror, attempts) = dirty_mirror();
    mirror.try_step().unwrap_err();
    assert_eq!(dirty_flags(&mirror), [true, true]);
    assert_eq!(attempts.lock().unwrap().len(), 2);

    mirror.try_step().unwrap();

    assert_eq!(
        attempts.lock().unwrap().as_slice(),
        [vec![17], vec![42], vec![17], vec![42]]
    );
    assert_eq!(dirty_flags(&mirror), [false, false]);
}
