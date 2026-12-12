fn reorder(graph: &Graph, layout: &mut Layout<'_>, anneal: bool) {
    let mut options = Vec::new();
    let mut leaves: Vec<_> = (0..graph.nodes.len())
        .filter(|i| !layout.containers.contains(i) && layout.bounds[*i].width > 0)
        .collect();
    leaves.sort_by_key(|&i| {
        (
            layout.containment.parents[i],
            layout.bounds[i].origin.x,
            layout.bounds[i].origin.y,
        )
    });
    for pair in leaves.windows(2) {
        let [a, b] = [pair[0], pair[1]];
        let (x, y) = (layout.bounds[a], layout.bounds[b]);
        if x.origin.x == y.origin.x
            && (x.width, x.height) == (y.width, y.height)
            && layout.containment.parents[a] == layout.containment.parents[b]
            && graph.nodes[a].module == graph.nodes[b].module
            && graph.nodes[a].entity.scope == graph.nodes[b].entity.scope
        {
            options.push((a, b));
        }
    }
    if options.is_empty() {
        return;
    }
    let links: Vec<_> = graph
        .edges
        .iter()
        .filter(|e| layout.bounds[e.from].width > 0 && layout.bounds[e.to].width > 0)
        .map(|e| (e.from, e.to))
        .collect();
    let estimate = |boxes: &[Bounds]| {
        let mut distance = 0usize;
        let mut crossings = 0usize;
        for (i, &(u, v)) in links.iter().enumerate() {
            let (a, b) = (boxes[u].origin, boxes[v].origin);
            distance += a.x.abs_diff(b.x) + a.y.abs_diff(b.y);
            for &(p, q) in &links[..i] {
                let (c, d) = (boxes[p].origin, boxes[q].origin);
                if a.x == c.x
                    && b.x == d.x
                    && a.y != c.y
                    && b.y != d.y
                    && a.y.cmp(&c.y) != b.y.cmp(&d.y)
                {
                    crossings += 1
                }
            }
        }
        (crossings, distance)
    };
    let mut best = estimate(&layout.bounds);
    let mut current = best;
    let mut record = layout.bounds.clone();
    let original = layout.bounds.clone();
    let positions = layout.positions.clone();
    let mut occupants: Vec<_> = (0..layout.bounds.len()).collect();
    let mut seed = 1981u64;
    for turn in 0..48 {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        let (left, right) = options[if anneal {
            (seed >> 32) as usize % options.len()
        } else {
            turn % options.len()
        }];
        let (a, b) = (occupants[left], occupants[right]);
        layout.bounds.swap(a, b);
        let score = estimate(&layout.bounds);
        let energy = |s: (usize, usize)| (s.0 * 4096 + s.1) as f64;
        let temperature = 2048.0 * 0.9f64.powi(turn as i32);
        if score < current
            || (anneal
                && ((seed as u32) as f64 / u32::MAX as f64)
                    < ((energy(current) - energy(score)) / temperature).exp())
        {
            occupants.swap(left, right);
            current = score;
            if current < best {
                best = current;
                record.clone_from(&layout.bounds)
            }
        } else {
            layout.bounds.swap(a, b)
        }
    }
    for (i, b) in record.iter().enumerate() {
        if *b != original[i] {
            if let Some(j) = original.iter().position(|o| o == b) {
                layout.positions[i] = positions[j]
            }
        }
    }
    layout.bounds = record;
    eprintln!("experiment=ordering anneal={anneal} seed=1981 turns=48 estimate={best:?}");
}
