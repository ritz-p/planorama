use super::*;

#[test]
fn refill_recycles_only_small_empty_heaps() {
    let limit = Frontier::<STANDARD_COST_BITS>::MAX_RECYCLED_KEYS;
    for (size, retained) in [(limit, limit), (limit + 1, 0)] {
        let mut queue = Frontier::<STANDARD_COST_BITS>::new(0);
        queue.compact = BinaryHeap::from(vec![Reverse(0); size]);
        queue.push(8, 4, 2);
        queue.push(8, 4, 1);
        queue.push(9, 1, 3);
        for _ in 0..size {
            assert_eq!(queue.pop(), Some((0, 0)));
        }

        assert_eq!(queue.pop(), Some((4, 1)));
        assert_eq!(queue.bins[3].capacity(), retained);
        queue.push(7, 3, 4);
        queue.push(16, 1, 5);
        assert_eq!(queue.pop(), Some((3, 4)));
        assert_eq!(queue.pop(), Some((4, 2)));
        assert_eq!(queue.pop(), Some((1, 3)));
        assert_eq!(queue.pop(), Some((1, 5)));
        assert_eq!(queue.pop(), None);
    }
}

#[test]
fn large_grid_keys_preserve_priority_at_both_limits() {
    let first_large = 1 << 22;
    let max_state = (1 << 24) - 1;
    let max_cost = (1 << 20) - 1;
    let mut standard = Frontier::<STANDARD_COST_BITS>::new(first_large - 1);
    standard.push(max_cost + 1, max_cost + 1, first_large - 1);
    assert!(standard.wide.is_empty());
    standard.push(0, 0, first_large);
    assert_eq!(standard.wide.len(), 1);

    let mut queue = Frontier::<LARGE_GRID_COST_BITS>::new(first_large);
    queue.push(max_cost, max_cost, max_state);
    queue.push(max_cost, 2, first_large);
    queue.push(max_cost, 2, max_state);
    assert!(queue.wide.is_empty());
    queue.push(max_cost, 2, max_state + 1);
    queue.push(max_cost + 1, 1, 0);
    assert_eq!(queue.wide.len(), 2);
    assert_eq!(queue.pop(), Some((0, first_large)));
    assert_eq!(queue.pop(), Some((2, first_large)));
    queue.push(max_cost - 1, 3, max_state);
    assert_eq!(queue.pop(), Some((3, max_state)));
    assert_eq!(queue.pop(), Some((2, max_state)));
    assert_eq!(queue.pop(), Some((2, max_state + 1)));
    assert_eq!(queue.pop(), Some((max_cost, max_state)));
    assert_eq!(queue.pop(), Some((1, 0)));
    assert_eq!(queue.pop(), None);
}

#[test]
fn limited_frontier_reserves_wide_entries_before_insertion() {
    let mut run = std::pin::pin!(async {
        let mut queue = Frontier::<STANDARD_COST_BITS>::new(0);
        assert_eq!(queue.wide.len(), 1);
        for state in [1 << 22, 1, usize::MAX] {
            queue.check_capacity().await;
            assert!(queue.wide.len() < queue.wide.capacity());
            queue.push(1, 1, state);
        }
        assert!(queue.compact.is_empty());
        assert_eq!(queue.occupied, 0);
        assert_eq!(queue.pop(), Some((0, 0)));
        for state in [1, 1 << 22, usize::MAX] {
            assert_eq!(queue.pop(), Some((1, state)));
        }
        assert_eq!(queue.pop(), None);
    });
    assert_eq!(
        crate::work::step(run.as_mut(), usize::MAX, true).unwrap(),
        std::task::Poll::Ready(())
    );
}
