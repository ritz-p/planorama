use super::Facts;
use serde_json::Value;

struct Block<'a> {
    value: &'a Value,
    masks: [&'a Value; 3],
}

impl<'a> Block<'a> {
    fn rows(&self, key: &str) -> Vec<Self> {
        if self
            .masks
            .iter()
            .any(|m| m == &&Value::Bool(true) || m[key] == true)
        {
            return Vec::new();
        }
        self.value[key]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
            .map(|(i, value)| Self {
                value,
                masks: self.masks.map(|m| &m[key][i]),
            })
            .collect()
    }
    fn text(&self, key: &str) -> Option<&'a str> {
        if self
            .masks
            .iter()
            .any(|m| m == &&Value::Bool(true) || m[key] == true)
        {
            return None;
        }
        self.value[key].as_str().filter(|s| !s.is_empty())
    }
    fn named(&self, block: &str, name: &str) -> Option<Self> {
        let mut found = None;
        for row in self.rows(block) {
            if row.text("name")?.eq_ignore_ascii_case(name) {
                if found.is_some() {
                    return None;
                }
                found = Some(row);
            }
        }
        found
    }
}

pub(super) fn routes(i: usize, v: &Value, masks: [&Value; 3], facts: &mut Facts) {
    let gateway = Block { value: v, masks };
    for rule in gateway.rows("request_routing_rule") {
        let Some(name) = rule.text("name") else {
            continue;
        };
        let Some(listener) = rule
            .text("http_listener_name")
            .and_then(|s| gateway.named("http_listener", s))
        else {
            continue;
        };
        let Some(front) = listener
            .text("frontend_ip_configuration_name")
            .and_then(|s| gateway.named("frontend_ip_configuration", s))
        else {
            continue;
        };
        let Some(pool) = rule
            .text("backend_address_pool_name")
            .and_then(|s| gateway.named("backend_address_pool", s))
        else {
            continue;
        };
        if let (Some(front), Some(listener), Some(pool)) =
            (front.text("name"), listener.text("name"), pool.text("name"))
        {
            facts.notes.push((
                i,
                "request_routing_rule",
                "Gateway route",
                format!("{front} → {listener} → {name} → {pool}"),
            ));
        }
    }
}

pub(super) fn frontend(
    i: usize,
    rule: (&Value, [&Value; 3]),
    parent: (&Value, [&Value; 3]),
    facts: &mut Facts,
) {
    let rule = Block {
        value: rule.0,
        masks: rule.1,
    };
    let lb = Block {
        value: parent.0,
        masks: parent.1,
    };
    let blocks = rule.rows("frontend_ip_configuration");
    let names = rule
        .text("frontend_ip_configuration_name")
        .into_iter()
        .chain(blocks.iter().filter_map(|row| row.text("name")));
    for name in names {
        if lb.named("frontend_ip_configuration", name).is_some() {
            facts.notes.push((
                i,
                "frontend_ip_configuration_name",
                "Load balancer frontend",
                name.to_owned(),
            ));
        }
    }
}

pub(super) fn has_pool(parent: (&Value, [&Value; 3]), name: &str) -> bool {
    Block {
        value: parent.0,
        masks: parent.1,
    }
    .named("backend_address_pool", name)
    .is_some()
}

pub(super) fn frontend_reference(attr: &str) -> bool {
    attr.strip_prefix("frontend_ip_configuration[")
        .and_then(|s| s.strip_suffix("].id"))
        .or_else(|| {
            attr.strip_prefix("frontend_ip_configuration.")
                .and_then(|s| s.strip_suffix(".id"))
        })
        .is_some_and(|index| index.parse::<usize>().is_ok())
}
pub(super) fn has_frontend(parent: (&Value, [&Value; 3]), name: &str) -> bool {
    Block {
        value: parent.0,
        masks: parent.1,
    }
    .named("frontend_ip_configuration", name)
    .is_some()
}
