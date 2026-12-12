use grass_multi::{LocalTransport, Transport, TransportError, TransportOperation};

#[test]
fn interleaved_sends_preserve_owned_frames_in_each_direction() -> Result<(), TransportError> {
    let (left, right) = LocalTransport::pair();
    let right: Box<dyn Transport> = Box::new(right);
    let mut buffer = [0x00, 0xff, 0x80, 0x00];

    left.try_send(&buffer)?;
    buffer.copy_from_slice(&[0xfe, 0x00, 0x01, 0x02]);
    right.try_send(&buffer[..3])?;
    left.try_send(&[])?;
    buffer.reverse();
    right.try_send(&buffer)?;
    buffer.copy_from_slice(&[0x00, 0xff, 0x80, 0x00]);
    left.try_send(&buffer)?;
    buffer.fill(0x55);
    left.try_send(&buffer[..1])?;
    buffer.fill(0x33);

    assert_eq!(left.try_recv()?, [0xfe, 0x00, 0x01]);
    let mut first = right.try_recv()?;
    assert_eq!(first, [0x00, 0xff, 0x80, 0x00]);
    first.fill(0xaa);
    assert!(right.try_recv()?.is_empty());
    assert_eq!(right.try_recv()?, [0x00, 0xff, 0x80, 0x00]);
    assert_eq!(right.try_recv()?, [0x55]);
    assert_eq!(left.try_recv()?, [0x02, 0x01, 0x00, 0xfe]);
    Ok(())
}

#[test]
fn dropped_peer_leaves_queued_frames_before_typed_errors() -> Result<(), TransportError> {
    let (peer, survivor) = LocalTransport::pair();
    let survivor: Box<dyn Transport> = Box::new(survivor);
    peer.try_send(&[0xff, 0x00])?;
    peer.try_send(&[])?;
    peer.try_send(&[0x80])?;
    drop(peer);

    assert_eq!(survivor.try_recv()?, [0xff, 0x00]);
    assert!(survivor.try_recv()?.is_empty());
    assert_eq!(survivor.try_recv()?, [0x80]);

    let recv_error = survivor.try_recv().unwrap_err();
    assert_eq!(recv_error.operation(), TransportOperation::Recv);
    assert_eq!(recv_error.transport(), "LocalTransport");
    let send_error = survivor.try_send(&[0x01]).unwrap_err();
    assert_eq!(send_error.operation(), TransportOperation::Send);
    assert_eq!(send_error.transport(), "LocalTransport");
    Ok(())
}
