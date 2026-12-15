use std::cmp::Reverse;
use std::collections::BinaryHeap;

pub(super) struct Frontier {
    limited: bool,
    compact: BinaryHeap<Reverse<(u64, usize)>>,
    wide: BinaryHeap<Reverse<(u128, u128, usize)>>,
}

impl Frontier {
    pub fn new(initial: usize) -> Self {
        let limited = crate::work::limited();
        let mut frontier = Self {
            limited,
            compact: BinaryHeap::new(),
            wide: if limited {
                BinaryHeap::with_capacity(1)
            } else {
                BinaryHeap::new()
            },
        };
        frontier.push(0, 0, initial);
        frontier
    }

    pub fn push(&mut self, estimate: u128, distance: u128, state: usize) {
        debug_assert!(distance <= estimate);
        if !self.limited && estimate <= u32::MAX as u128 {
            let priority = ((estimate as u64) << 32) | distance as u64;
            self.compact.push(Reverse((priority, state)));
        } else {
            self.wide.push(Reverse((estimate, distance, state)));
        }
    }

    pub async fn check_capacity(&mut self) {
        if !self.limited {
            return;
        }
        let queue = &mut self.wide;
        crate::generation::budget::Limit::Routing
            .check(queue.len().saturating_add(1), 262_144)
            .await;
        if queue.len() == queue.capacity() {
            crate::work::check_memory(
                (queue.capacity() as u64)
                    .saturating_mul(64)
                    .saturating_add(256),
            )
            .await;
            crate::work::check_allocation(queue.try_reserve(1).is_ok()).await;
        }
    }

    pub fn pop(&mut self) -> Option<(u128, usize)> {
        if let Some(Reverse((priority, state))) = self.compact.pop() {
            Some((priority as u32 as u128, state))
        } else {
            self.wide
                .pop()
                .map(|Reverse((_, distance, state))| (distance, state))
        }
    }
}
