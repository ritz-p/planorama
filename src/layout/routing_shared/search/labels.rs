pub(super) enum Labels {
    Compact(Vec<[u32; 2]>),
    Wide {
        distances: Vec<u128>,
        previous: Vec<usize>,
    },
}

impl Labels {
    pub async fn new_step(size: usize) -> Self {
        if !crate::work::limited() && size <= u32::MAX as usize {
            Self::Compact(vec![[0; 2]; size])
        } else {
            Self::Wide {
                distances: crate::work::filled_vec(u128::MAX, size).await,
                previous: crate::work::filled_vec(usize::MAX, size).await,
            }
        }
    }

    #[inline]
    pub fn distance(&self, state: usize) -> u128 {
        match self {
            Self::Compact(entries) => (entries[state][0] as u128).wrapping_sub(1),
            Self::Wide { distances, .. } => distances[state],
        }
    }

    #[inline]
    pub fn previous(&self, state: usize) -> usize {
        match self {
            Self::Compact(entries) => (entries[state][1] as usize).wrapping_sub(1),
            Self::Wide { previous, .. } => previous[state],
        }
    }

    #[inline]
    pub fn set(&mut self, state: usize, distance: u128, parent: usize) {
        if let Self::Compact(entries) = self {
            if distance < u32::MAX as u128 {
                entries[state] = [distance as u32 + 1, parent.wrapping_add(1) as u32];
                return;
            }
            *self = Self::Wide {
                distances: entries
                    .iter()
                    .map(|e| (e[0] as u128).wrapping_sub(1))
                    .collect(),
                previous: entries
                    .iter()
                    .map(|e| (e[1] as usize).wrapping_sub(1))
                    .collect(),
            };
        }
        if let Self::Wide {
            distances,
            previous,
        } = self
        {
            distances[state] = distance;
            previous[state] = parent;
        }
    }
}
