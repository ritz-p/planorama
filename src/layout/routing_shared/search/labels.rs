const PAGED_STATES: usize = 2 * 131_072;
const PAGE_STATES: usize = 128;
type Page = Box<[[u32; 2]; PAGE_STATES]>;

pub(super) enum Labels {
    Compact(Vec<[u32; 2]>),
    Paged {
        pages: Vec<Option<Page>>,
        size: usize,
    },
    Wide {
        distances: Vec<u128>,
        previous: Vec<usize>,
    },
}

impl Labels {
    pub async fn new_step(size: usize) -> Self {
        if !crate::work::limited() && size <= u32::MAX as usize {
            if size >= PAGED_STATES {
                Self::Paged {
                    pages: vec![None; size.div_ceil(PAGE_STATES)],
                    size,
                }
            } else {
                Self::Compact(vec![[0; 2]; size])
            }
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
            Self::Paged { pages, .. } => {
                pages[state / PAGE_STATES].as_ref().map_or(u128::MAX, |p| {
                    (p[state % PAGE_STATES][0] as u128).wrapping_sub(1)
                })
            }
            Self::Wide { distances, .. } => distances[state],
        }
    }

    #[inline]
    pub fn previous(&self, state: usize) -> usize {
        match self {
            Self::Compact(entries) => (entries[state][1] as usize).wrapping_sub(1),
            Self::Paged { pages, .. } => {
                pages[state / PAGE_STATES].as_ref().map_or(usize::MAX, |p| {
                    (p[state % PAGE_STATES][1] as usize).wrapping_sub(1)
                })
            }
            Self::Wide { previous, .. } => previous[state],
        }
    }

    #[inline]
    pub fn set(&mut self, state: usize, distance: u128, parent: usize) {
        let size = match self {
            Self::Wide {
                distances,
                previous,
            } => {
                distances[state] = distance;
                previous[state] = parent;
                return;
            }
            Self::Compact(entries) => {
                if distance < u32::MAX as u128 {
                    entries[state] = [distance as u32 + 1, parent.wrapping_add(1) as u32];
                    return;
                }
                entries.len()
            }
            Self::Paged { pages, size } => {
                if distance < u32::MAX as u128 {
                    let page = pages[state / PAGE_STATES]
                        .get_or_insert_with(|| Box::new([[0; 2]; PAGE_STATES]));
                    page[state % PAGE_STATES] =
                        [distance as u32 + 1, parent.wrapping_add(1) as u32];
                    return;
                }
                *size
            }
        };
        self.promote(size, state, distance, parent);
    }

    #[cold]
    fn promote(&mut self, size: usize, state: usize, distance: u128, parent: usize) {
        let mut distances: Vec<_> = (0..size).map(|i| self.distance(i)).collect();
        let mut previous: Vec<_> = (0..size).map(|i| self.previous(i)).collect();
        distances[state] = distance;
        previous[state] = parent;
        *self = Self::Wide {
            distances,
            previous,
        };
    }
}
