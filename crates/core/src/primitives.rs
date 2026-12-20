//! Starting points for ordinary inline components. Ports are copied once.
use super::*;
#[derive(Clone, Copy, Debug)]
pub struct Primitive {
    pub key: &'static str,
    pub label: &'static str,
    pub shape: &'static str,
    pub inputs: &'static [&'static str],
    pub outputs: &'static [&'static str],
}
impl Primitive {
    pub fn component(self, key: &str) -> Component {
        Component {
            key: key.into(),
            label: Some(self.label.into()),
            inline: Definition {
                shape: Some(self.shape.into()),
                inputs: self.inputs.iter().map(|v| v.to_string()).collect(),
                outputs: self.outputs.iter().map(|v| v.to_string()).collect(),
                ..Default::default()
            },
            ..Default::default()
        }
    }
}
pub fn primitive(key: &str) -> Option<Primitive> {
    PRIMITIVES.iter().find(|p| p.key == key).copied()
}

macro_rules! preset {
    ($key:literal,$label:literal,$shape:literal,$in:expr,$out:expr) => {
        Primitive {
            key: $key,
            label: $label,
            shape: $shape,
            inputs: &$in,
            outputs: &$out,
        }
    };
}

// r[impl creation.primitives]
pub const PRIMITIVES: &[Primitive] = &[
    preset!("client", "Client", "client", [], ["request"]),
    preset!("service", "Service", "service", ["request"], ["call"]),
    preset!("database", "Database", "database", ["query"], ["replicate"]),
    preset!("queue", "Queue", "queue", ["publish"], ["deliver"]),
    preset!("cache", "Cache", "database", ["lookup"], ["miss"]),
    preset!(
        "balancer",
        "Load balancer",
        "gateway",
        ["listen"],
        ["forward"]
    ),
    preset!("browser", "Browser", "client", [], ["http"]),
    preset!("mobile", "Mobile app", "mobile", [], ["request"]),
    preset!("cli", "CLI", "terminal", [], ["command"]),
    preset!(
        "external",
        "External system",
        "external",
        ["receive"],
        ["send"]
    ),
    preset!("worker", "Worker", "service", ["job"], ["result"]),
    preset!("schedule", "Scheduled job", "clock", ["trigger"], ["job"]),
    preset!("function", "Function", "function", ["invoke"], ["result"]),
    preset!("gateway", "API gateway", "gateway", ["request"], ["route"]),
    preset!("proxy", "Proxy", "gateway", ["connect"], ["forward"]),
    preset!("cdn", "CDN", "gateway", ["http"], ["origin"]),
    preset!("storage", "Object storage", "database", ["put", "get"], []),
    preset!("search", "Search index", "search", ["index", "query"], []),
    preset!("topic", "Topic", "queue", ["publish"], ["notify"]),
    preset!("stream", "Event stream", "queue", ["produce"], ["consume"]),
    preset!("region", "Region", "cluster", ["ingress"], ["egress"]),
    preset!("cluster", "Cluster", "cluster", ["ingress"], ["egress"]),
    preset!(
        "zone",
        "Availability zone",
        "cluster",
        ["ingress"],
        ["egress"]
    ),
];
