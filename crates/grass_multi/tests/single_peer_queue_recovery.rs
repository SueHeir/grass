use grass_multi::{
    RoleExchange, RoleExchangeError, SinglePeerTransport, Transport, TransportOperation,
};
use std::sync::{Arc, Mutex};

#[derive(Clone, Default)]
struct RecordingPeer {
    calls: Arc<Mutex<Vec<Vec<u8>>>>,
}

impl RoleExchange for RecordingPeer {
    fn role_position(&self) -> (i32, i32) {
        (0, 1)
    }

    fn peer_size(&self) -> i32 {
        1
    }

    fn exchange(&self, local: &[u8]) -> Result<Vec<Vec<u8>>, RoleExchangeError> {
        self.calls.lock().unwrap().push(local.to_vec());
        match local {
            b"first" => Ok(vec![vec![10]]),
            b"bad" => Err(RoleExchangeError::MalformedFrame),
            b"third" => Ok(vec![vec![30, 31]]),
            b"new" => Ok(vec![vec![40]]),
            _ => panic!("unexpected payload: {local:?}"),
        }
    }
}

fn queued(peer: &RecordingPeer) -> SinglePeerTransport {
    let transport = SinglePeerTransport::new(Box::new(peer.clone()));
    transport.try_send(b"first").unwrap();
    transport.try_send(b"bad").unwrap();
    transport.try_send(b"third").unwrap();
    transport
}

#[test]
fn malformed_middle_frame_is_consumed_once_in_fifo_order() {
    let peer = RecordingPeer::default();
    let transport = queued(&peer);
    assert!(peer.calls.lock().unwrap().is_empty());

    assert_eq!(transport.try_recv().unwrap(), [10]);
    let error = transport.try_recv().unwrap_err();
    assert_eq!(error.transport(), "SinglePeerTransport");
    assert_eq!(error.operation(), TransportOperation::Recv);
    assert_eq!(error.detail(), "malformed role-shard frame");
    assert_eq!(*peer.calls.lock().unwrap(), [b"first".as_slice(), b"bad"]);

    assert_eq!(transport.try_recv().unwrap(), [30, 31]);
    let empty = transport.try_recv().unwrap_err();
    assert_eq!(empty.operation(), TransportOperation::Recv);
    assert_eq!(empty.detail(), "recv called before send");
    assert_eq!(
        *peer.calls.lock().unwrap(),
        [b"first".as_slice(), b"bad", b"third"]
    );
}

#[test]
fn send_after_failure_stays_behind_pending_frame() {
    let peer = RecordingPeer::default();
    let transport = queued(&peer);
    assert_eq!(transport.try_recv().unwrap(), [10]);
    let error = transport.try_recv().unwrap_err();
    assert_eq!(error.detail(), "malformed role-shard frame");

    transport.try_send(b"new").unwrap();
    assert_eq!(transport.try_recv().unwrap(), [30, 31]);
    assert_eq!(transport.try_recv().unwrap(), [40]);
    assert_eq!(
        *peer.calls.lock().unwrap(),
        [b"first".as_slice(), b"bad", b"third", b"new"]
    );
}
