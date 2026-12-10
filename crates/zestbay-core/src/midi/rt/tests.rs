use super::*;

#[test]
fn held_plugin_passes_each_input_to_the_same_output() {
    let (l, r, side) = ([0.1f32, 0.2, 0.3], [0.4f32, 0.5, 0.6], [9.0f32; 3]);
    let inputs: Vec<&[f32]> = vec![&l, &r, &side];
    let (mut a, mut b) = ([7.0f32; 3], [7.0f32; 3]);
    {
        let mut outputs: Vec<&mut [f32]> = vec![&mut a, &mut b];
        pass_through(&inputs, &mut outputs, 3);
    }
    assert_eq!(a, l);
    assert_eq!(b, r);
}

#[test]
fn held_plugin_silences_outputs_without_an_input() {
    let mono = [0.5f32, 0.5];
    let inputs: Vec<&[f32]> = vec![&mono];
    let (mut a, mut b) = ([7.0f32; 4], [7.0f32; 4]);
    {
        let mut outputs: Vec<&mut [f32]> = vec![&mut a, &mut b];
        pass_through(&inputs, &mut outputs, 3);
    }
    assert_eq!(a, [0.5, 0.5, 0.0, 7.0]);
    assert_eq!(b, [0.0, 0.0, 0.0, 7.0]);
}

#[test]
fn block_chunks_small_cycle_is_one_block() {
    let v: Vec<_> = block_chunks(256, MAX_BLOCK).collect();
    assert_eq!(v, vec![(0, 256)]);
}

#[test]
fn block_chunks_exact_max() {
    let v: Vec<_> = block_chunks(MAX_BLOCK, MAX_BLOCK).collect();
    assert_eq!(v, vec![(0, MAX_BLOCK)]);
}

#[test]
fn block_chunks_splits_large_cycle() {
    let v: Vec<_> = block_chunks(20000, 8192).collect();
    assert_eq!(v, vec![(0, 8192), (8192, 8192), (16384, 20000 - 16384)]);
    assert_eq!(v.iter().map(|c| c.1).sum::<usize>(), 20000);
}

#[test]
fn available_frames_bounds() {
    assert_eq!(available_frames(true, 8192, 0, 256), 0);
    assert_eq!(available_frames(false, 8192, 0, 256), 256);
    assert_eq!(available_frames(false, 10000, 8192, 8192), 10000 - 8192);
    assert_eq!(available_frames(false, 8192, 8192, 100), 0);
    assert_eq!(available_frames(false, 4096, 8192, 100), 0);
}

#[test]
fn block_chunks_empty() {
    assert_eq!(block_chunks(0, 8192).count(), 0);
}

#[test]
fn mapping_swap_retires_until_rt_moves_on() {
    let swap = MappingSwap::new(Arc::new(ResolvedMappings::empty()));
    let (e0, p0) = swap.rt_enter();
    let initial = p0;

    let (epoch, old) = swap.publish(Arc::new(ResolvedMappings::empty()));
    assert_eq!(Arc::as_ptr(&old), initial);
    assert!(!swap.releasable()(epoch));

    swap.rt_exit(e0);
    assert!(swap.releasable()(epoch));

    let (e1, p1) = swap.rt_enter();
    assert_eq!(e1, epoch);
    assert_ne!(p1, initial);
    assert!(!swap.releasable()(epoch));
    swap.rt_exit(e1);
    assert!(swap.releasable()(epoch));
}

#[test]
fn mapping_swap_in_cycle_blocks_release_of_newer_epochs() {
    let swap = MappingSwap::new(Arc::new(ResolvedMappings::empty()));
    let (e, _) = swap.rt_enter();
    swap.rt_exit(e);
    let (e_in, _) = swap.rt_enter();
    let (epoch, _old) = swap.publish(Arc::new(ResolvedMappings::empty()));
    assert!(epoch > e_in);
    assert!(!swap.releasable()(epoch));
    swap.rt_exit(e_in);
    assert!(swap.releasable()(epoch));
}
