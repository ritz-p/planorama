pub(super) fn validate(prefix: String) -> Result<String, String> {
    if prefix.starts_with(|c: char| c.is_ascii_alphabetic())
        && prefix
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    {
        Ok(prefix)
    } else {
        Err("--svg-id-prefix must match [A-Za-z][A-Za-z0-9_-]*".into())
    }
}

pub(super) fn apply(svg: String, prefix: Option<&str>) -> Result<String, String> {
    let Some(prefix) = prefix else { return Ok(svg) };
    let document = roxmltree::Document::parse(&svg).map_err(|error| error.to_string())?;
    let mut result = String::with_capacity(svg.len());
    let mut cursor = 0;
    let mut insert = |at| {
        result.push_str(&svg[cursor..at]);
        result.push_str(prefix);
        cursor = at;
    };
    for attribute in document
        .descendants()
        .flat_map(|element| element.attributes())
    {
        let range = attribute.range_value();
        let value = &svg[range.clone()];
        match attribute.name() {
            "id"
            | "data-source"
            | "data-target"
            | "data-container"
            | "data-route-table"
            | "data-member-cluster"
            | "data-occluder" => insert(range.start),
            "aria-labelledby" | "aria-describedby" | "data-relationship-ids" => {
                let mut offset = 0;
                for part in value.split_inclusive(char::is_whitespace) {
                    if !part.trim().is_empty() {
                        insert(range.start + offset);
                    }
                    offset += part.len();
                }
            }
            "href" if value.starts_with('#') => insert(range.start + 1),
            "fill" | "stroke" | "mask" | "filter" | "clip-path" | "marker-start" | "marker-mid"
            | "marker-end" | "style" => {
                for (offset, _) in value.match_indices("url(#") {
                    insert(range.start + offset + 5);
                }
            }
            _ => {}
        }
    }
    result.push_str(&svg[cursor..]);
    Ok(result)
}
