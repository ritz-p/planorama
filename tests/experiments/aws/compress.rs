fn compress(
    children: &[usize],
    sizes: &[(usize, usize)],
    offsets: &mut [Point],
    links: &[(usize, usize)],
    minimum: usize,
    adaptive: bool,
) -> (usize, usize) {
    for vertical in [true, false] {
        let axis = |p: Point| if vertical { p.y } else { p.x };
        let span = |i: usize| if vertical { sizes[i].1 } else { sizes[i].0 };
        let mut order = children.to_vec();
        order.sort_by_key(|&i| axis(offsets[i]));
        let mut high = 0;
        let mut cuts = Vec::new();
        for &i in &order {
            let low = axis(offsets[i]);
            let traffic = links
                .iter()
                .filter(|&&(a, b)| (axis(offsets[a]) < low) != (axis(offsets[b]) < low))
                .count();
            let reserve = if adaptive {
                (32 + traffic * 12).max(minimum / 2).min(minimum + 32)
            } else {
                minimum
            };
            if high > 0 && low > high + reserve {
                cuts.push((low, low - high - reserve))
            }
            high = high.max(low + span(i));
        }
        for &i in children {
            let shift = cuts
                .iter()
                .filter(|(low, _)| axis(offsets[i]) >= *low)
                .map(|(_, gap)| *gap)
                .sum::<usize>();
            if vertical {
                offsets[i].y -= shift
            } else {
                offsets[i].x -= shift
            }
        }
    }
    let width = children
        .iter()
        .map(|&i| offsets[i].x + sizes[i].0)
        .max()
        .unwrap_or(0);
    let height = children
        .iter()
        .map(|&i| offsets[i].y + sizes[i].1)
        .max()
        .unwrap_or(0);
    (width, height)
}
