use std::cmp::Reverse;
use std::collections::BinaryHeap;

pub(super) struct Frontier {
    limited: bool,
    compact: BinaryHeap<Reverse<u64>>,
    wide: BinaryHeap<Reverse<(u128, u128, usize)>>,
}

impl Frontier {
    const COST_BITS: u32 = 21;
    const STATE_BITS: u32 = u64::BITS - 2 * Self::COST_BITS;
    const MAX_COST: u128 = (1 << Self::COST_BITS) - 1;
    const MAX_STATE: usize = (1 << Self::STATE_BITS) - 1;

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

    #[inline]
    pub fn push(&mut self, estimate: u128, distance: u128, state: usize) {
        debug_assert!(distance <= estimate);
        if !self.limited && estimate <= Self::MAX_COST && state <= Self::MAX_STATE {
            let priority = ((estimate as u64) << Self::COST_BITS) | distance as u64;
            self.compact
                .push(Reverse((priority << Self::STATE_BITS) | state as u64));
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

    #[inline]
    pub fn pop(&mut self) -> Option<(u128, usize)> {
        if let Some(&Reverse(key)) = self.compact.peek() {
            let priority = key >> Self::STATE_BITS;
            let estimate = (priority >> Self::COST_BITS) as u128;
            let distance = priority as u128 & Self::MAX_COST;
            let state = key as usize & Self::MAX_STATE;
            if self
                .wide
                .peek()
                .is_none_or(|&Reverse(other)| (estimate, distance, state) < other)
            {
                self.compact.pop();
                return Some((distance, state));
            }
        }
        self.wide
            .pop()
            .map(|Reverse((_, distance, state))| (distance, state))
    }
}
