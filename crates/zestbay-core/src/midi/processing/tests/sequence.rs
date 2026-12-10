use super::*;

fn read(seq: &[u8]) -> Vec<(u32, Vec<u8>)> {
    super::controls(seq)
        .map(|control| (control.offset, control.value.to_vec()))
        .collect()
}

fn chunk_with(pod: &[u8], capacity: usize) -> Vec<u8> {
    let mut buffer = vec![0xAAu8; capacity];
    buffer[..pod.len()].copy_from_slice(pod);
    buffer
}

#[test]
fn a_sequence_is_read_back_event_by_event() {
    let seq = build_sequence(&[(0, &[0x90, 60, 100]), (64, &[0xF8]), (512, &[0x80, 60, 0])]);
    assert_eq!(
        read(&seq),
        vec![
            (0, vec![0x90, 60, 100]),
            (64, vec![0xF8]),
            (512, vec![0x80, 60, 0])
        ]
    );
}

#[test]
fn a_pod_is_only_taken_from_inside_its_buffer() {
    let seq = build_sequence(&[(0, &[0x90, 60, 100])]);
    let size = seq.len() as u32;
    let buffer = chunk_with(&seq, 64);
    assert_eq!(pod_in_chunk(&buffer, 0, size), Some(&seq[..]));
    assert_eq!(pod_in_chunk(&buffer, 0, 0), None);
    assert_eq!(pod_in_chunk(&buffer, 0, 7), None);
    assert_eq!(pod_in_chunk(&buffer, 0, 65), None);
    assert_eq!(pod_in_chunk(&buffer, 33, size), None);
    assert_eq!(pod_in_chunk(&buffer, u32::MAX, size), None);
    assert_eq!(pod_in_chunk(&buffer, 0, u32::MAX), None);
    assert_eq!(pod_in_chunk(&[], 0, 8), None);
}

#[test]
fn a_pod_that_claims_more_than_its_chunk_is_refused() {
    let mut seq = build_sequence(&[(0, &[0x90, 60, 100])]);
    let size = seq.len() as u32;
    seq[0..4].copy_from_slice(&u32::MAX.to_ne_bytes());
    let buffer = chunk_with(&seq, 4096);
    assert_eq!(pod_in_chunk(&buffer, 0, size), None);
    seq[0..4].copy_from_slice(&(size - 7).to_ne_bytes());
    let buffer = chunk_with(&seq, 4096);
    assert_eq!(pod_in_chunk(&buffer, 0, size), None);
}

#[test]
fn a_pod_at_an_offset_is_found() {
    let seq = build_sequence(&[(3, &[0xB0, 7, 99])]);
    let mut buffer = vec![0u8; 128];
    buffer[40..40 + seq.len()].copy_from_slice(&seq);
    let pod = pod_in_chunk(&buffer, 40, seq.len() as u32).unwrap();
    assert_eq!(read(pod), vec![(3, vec![0xB0, 7, 99])]);
}

#[test]
fn an_event_that_runs_past_the_sequence_ends_the_read() {
    let mut seq = build_sequence(&[(0, &[0x90, 60, 100]), (8, &[0x80, 60, 0])]);
    let second = SEQ_HEADER_SIZE + 24;
    seq[second + 8..second + 12].copy_from_slice(&u32::MAX.to_ne_bytes());
    assert_eq!(read(&seq), vec![(0, vec![0x90, 60, 100])]);
    let mut events = [RawMidiEvent::EMPTY; MAX_MIDI_EVENTS];
    assert_eq!(extract_midi_events(&seq, &mut events), 1);
}

#[test]
fn a_sequence_size_larger_than_the_data_is_clamped() {
    let mut seq = build_sequence(&[(0, &[0x90, 60, 100])]);
    seq[0..4].copy_from_slice(&u32::MAX.to_ne_bytes());
    assert_eq!(read(&seq), vec![(0, vec![0x90, 60, 100])]);
    seq.truncate(SEQ_HEADER_SIZE + 10);
    assert!(read(&seq).is_empty());
}

#[test]
fn data_that_is_not_a_sequence_reads_as_nothing() {
    assert!(read(&[]).is_empty());
    assert!(read(&[0u8; 15]).is_empty());
    let mut seq = build_sequence(&[(0, &[0x90, 60, 100])]);
    seq[4..8].copy_from_slice(&(libspa::sys::SPA_TYPE_Bytes).to_ne_bytes());
    assert!(read(&seq).is_empty());
    let mut events = [RawMidiEvent::EMPTY; MAX_MIDI_EVENTS];
    assert_eq!(extract_midi_events(&seq, &mut events), 0);
}

#[test]
fn copy_sequence_empty_input_clears_output() {
    let mut out = [0xAAu8; 64];
    let n = copy_sequence_bounded(&[], &mut out);
    assert_eq!(n, 16);
    assert_eq!(read_u32(&out, 0), 8);
    assert_eq!(read_u32(&out, 4), libspa::sys::SPA_TYPE_Sequence);
}

#[test]
fn copy_sequence_full_copy() {
    let input = build_sequence(&[(0, &[0x90, 60, 100]), (10, &[0x80, 60, 0])]);
    let mut out = vec![0u8; 256];
    let n = copy_sequence_bounded(&input, &mut out);
    assert_eq!(n, input.len());
    assert_eq!(&out[..n], &input[..]);
}

#[test]
fn copy_sequence_truncates_to_capacity() {
    let input = build_sequence(&[(0, &[0x90, 60, 100]), (10, &[0x80, 60, 0])]);
    let mut out = vec![0u8; 50];
    let n = copy_sequence_bounded(&input, &mut out);
    assert_eq!(n, 40);
    assert_eq!(read_u32(&out, 0), 32);
    assert_eq!(&out[16..40], &input[16..40]);
}

#[test]
fn copy_sequence_tiny_output() {
    let input = build_sequence(&[(0, &[0x90, 60, 100])]);
    let mut out = [0u8; 8];
    assert_eq!(copy_sequence_bounded(&input, &mut out), 0);
}

#[test]
fn copy_sequence_rejects_truncated_input_control() {
    let mut input = build_sequence(&[(0, &[0x90, 60, 100])]);
    input[24..28].copy_from_slice(&100u32.to_ne_bytes());
    let mut out = vec![0u8; 256];
    assert_eq!(copy_sequence_bounded(&input, &mut out), 16);
}
