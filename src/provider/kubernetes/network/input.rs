use super::super::{Object, Value, manifest};

#[derive(Clone, Copy)]
pub(super) enum Shape {
    Provider,
    Manifest,
}

impl Shape {
    pub(super) fn field<'a>(self, value: &'a Value, typed: &str, native: &str) -> &'a Value {
        match self {
            Self::Provider => &value[typed],
            Self::Manifest => &value[native],
        }
    }

    pub(super) fn block(self, value: &Value) -> &Value {
        match self {
            Self::Provider => &value[0],
            Self::Manifest => value,
        }
    }
}

pub(super) struct Input<'a> {
    pub kind: &'a str,
    pub shape: Shape,
    pub spec: &'a Value,
}

impl<'a> Input<'a> {
    pub fn read(object: &'a Object) -> Option<Self> {
        if object.kind == "Manifest" {
            let kind = manifest::native(object.data)?;
            matches!(kind, "Ingress" | "Service" | "Deployment").then(|| Self {
                kind,
                shape: Shape::Manifest,
                spec: &object.data["manifest"]["spec"],
            })
        } else {
            Some(Self {
                kind: object.kind,
                shape: Shape::Provider,
                spec: &object.data["spec"][0],
            })
        }
    }

    pub fn labels(&self, object: &'a Object) -> Option<&'a Value> {
        match self.shape {
            Shape::Manifest if self.kind == "Deployment" => {
                self.spec.pointer("/template/metadata/labels")
            }
            Shape::Manifest => None,
            Shape::Provider => object
                .pod_template()
                .map(|template| &template["metadata"][0]["labels"]),
        }
    }
}
