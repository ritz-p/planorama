use super::*;

#[test]
fn refill_recycles_only_small_empty_heaps() {
    let limit = Frontier::MAX_RECYCLED_KEYS;
    for (size, retained) in [(limit, limit), (limit + 1, 0)] {
        let mut queue = Frontier::new(0);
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
