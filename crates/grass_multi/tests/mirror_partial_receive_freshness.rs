use grass_multi::{LocalTransport, Physics, RemoteMirrorPhysics, RemotePumpPhase, Transport, Wire};
use std::any::{type_name, TypeId};
use std::fmt::Debug;

fn assert_received<T: Wire + PartialEq + Debug>(mirror: &RemoteMirrorPhysics, expected: T) {
    assert!(mirror.resource_coherence::<T>().unwrap().fresh);
    let value = mirror.resource_cell(TypeId::of::<T>()).unwrap().borrow();
    assert_eq!(value.downcast_ref::<T>(), Some(&expected));
}

fn check_recovery<T: Wire + Default + PartialEq + Debug>(
    initial: T,
    malformed: &[&[u8]],
    recovered: T,
) {
    let (peer, transport) = LocalTransport::pair();
    let mut mirror = RemoteMirrorPhysics::new("peer", Box::new(transport));
    mirror.add_recv_each_iter::<u32>();
    mirror.add_recv_each_iter::<T>();

    peer.send(&11_u32.pack());
    peer.send(&initial.pack());
    mirror.try_step().unwrap();
    assert_received(&mirror, 11_u32);
    assert_received(&mirror, initial);

    for payload in malformed {
        peer.send(&22_u32.pack());
        peer.send(payload);
        let err = mirror.try_step().unwrap_err();
        let decode = err.unpack().expect("expected a decode failure");
        assert_eq!(decode.phase(), RemotePumpPhase::EachIter);
        assert_eq!(decode.recv_index(), 1);
        assert_eq!(decode.resource_type(), type_name::<T>());
        assert!(!mirror.resource_coherence::<u32>().unwrap().fresh);
        assert!(!mirror.resource_coherence::<T>().unwrap().fresh);
    }

    peer.send(&33_u32.pack());
    peer.send(&recovered.pack());
    mirror.try_step().unwrap();
    assert_received(&mirror, 33_u32);
    assert_received(&mirror, recovered);
}

#[test]
fn truncated_second_integer_invalidates_both_slots_until_recovery() {
    check_recovery(47_i64, &[&[1, 2, 3]], -91);
}

#[test]
fn repeated_invalid_booleans_keep_both_slots_stale_until_recovery() {
    check_recovery(true, &[&[2], &[255]], false);
}
