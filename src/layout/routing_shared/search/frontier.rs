use std::cmp::Reverse;
use std::collections::BinaryHeap;

pub(super) const STANDARD_COST_BITS: usize = 21;
pub(super) const LARGE_GRID_COST_BITS: usize = 20;

pub(super) struct Frontier<const COST_BITS: usize> {
    limited: bool,
    base: u64,
    occupied: u32,
    bins: [Vec<Reverse<u64>>; COST_BITS],
    compact: BinaryHeap<Reverse<u64>>,
    wide: BinaryHeap<Reverse<(u128, u128, usize)>>,
}

impl<const COST_BITS: usize> Frontier<COST_BITS> {
    const MAX_RECYCLED_KEYS: usize = 4096;
    const STATE_BITS: usize = u64::BITS as usize - 2 * COST_BITS;
    const ESTIMATE_SHIFT: usize = Self::STATE_BITS + COST_BITS;
    const MAX_COST: u128 = (1 << COST_BITS) - 1;
    pub(super) const STATE_CAPACITY: usize = 1 << Self::STATE_BITS;
    const MAX_STATE: usize = Self::STATE_CAPACITY - 1;

    pub fn new(initial: usize) -> Self {
        let limited = crate::work::limited();
        let mut frontier = Self {
            limited,
            base: 0,
            occupied: 0,
            bins: [const { Vec::new() }; COST_BITS],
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
        if !self.limited
            && estimate <= Self::MAX_COST
            && state <= Self::MAX_STATE
            && estimate >= self.base as u128
        {
            let estimate = estimate as u64;
            let priority = (estimate << COST_BITS) | distance as u64;
            let key = Reverse((priority << Self::STATE_BITS) | state as u64);
            if estimate == self.base {
                self.compact.push(key);
            } else {
                self.defer(estimate, key);
            }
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

    fn defer(&mut self, estimate: u64, key: Reverse<u64>) {
        let bit = (estimate ^ self.base).ilog2();
        self.bins[bit as usize].push(key);
        self.occupied |= 1 << bit;
    }

    fn refill(&mut self) {
        let first = self.occupied.trailing_zeros() as usize;
        self.occupied &= self.occupied - 1;
        let mut items = std::mem::take(&mut self.bins[first]);
        self.base = items.iter().map(|k| k.0).min().unwrap() >> Self::ESTIMATE_SHIFT;
        items.retain(|&key| {
            let estimate = key.0 >> Self::ESTIMATE_SHIFT;
            if estimate == self.base {
                true
            } else {
                self.defer(estimate, key);
                false
            }
        });
        let old = std::mem::replace(&mut self.compact, BinaryHeap::from(items));
        if old.capacity() <= Self::MAX_RECYCLED_KEYS {
            self.bins[first] = old.into_vec();
        }
    }

    #[inline]
    pub fn pop(&mut self) -> Option<(u128, usize)> {
        if self.compact.is_empty() && self.occupied != 0 {
            self.refill();
        }
        if let Some(&Reverse(key)) = self.compact.peek() {
            let priority = key >> Self::STATE_BITS;
            let estimate = (priority >> COST_BITS) as u128;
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

#[cfg(test)]
#[path = "../../../../tests/unit/layout/routing_shared/search/frontier.rs"]
mod tests;
