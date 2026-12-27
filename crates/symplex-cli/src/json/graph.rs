use super::*;

pub(super) struct Graph<'a>(pub &'a DependencyGraph);

impl Serialize for Graph<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let graph = self.0;
        let mut map = serializer.serialize_map(None)?;
        map.serialize_entry("edges", &Rows(graph.edges(), edge))?;
        map.serialize_entry("external", &Rows(graph.external(), location))?;
        map.serialize_entry("unresolved", &Rows(graph.unresolved(), unresolved))?;
        map.serialize_entry("metrics", &metrics(graph.metrics()))?;
        map.end()
    }
}

fn metrics(m: &GraphMetrics) -> Value {
    let cycles = m
        .cycles
        .iter()
        .map(|group| group.iter().map(LogicalPath::as_str).collect::<Vec<_>>())
        .collect::<Vec<_>>();
    let files = m
        .files
        .iter()
        .map(|(path, scores)| {
            json!({
                "path":path.as_str(),"fan_in":scores.fan_in,"fan_out":scores.fan_out,
                "coupling":scores.coupling,"depth":scores.depth,"unresolved":scores.unresolved
            })
        })
        .collect::<Vec<_>>();
    json!({"files":files,"cycles":cycles,"version":m.version,"unresolved":m.unresolved})
}

fn location(source: &SourceLocation) -> Value {
    json!({"path":source.path.as_str(),"span":span(source.span)})
}

fn unresolved(link: &UnresolvedDependency) -> Value {
    let mut record = location(&link.source);
    record["reason"] = Value::from(match link.reason {
        UnresolvedReason::Missing => "missing",
        UnresolvedReason::Ambiguous => "ambiguous",
        UnresolvedReason::Unsupported => "unsupported",
    });
    record
}

pub(super) fn edge(e: &DependencyEdge) -> Value {
    let sites = e
        .sites
        .iter()
        .map(|site| json!({"span":span(site.span),"owner":site.owner.map(span)}))
        .collect::<Vec<_>>();
    json!({"from":e.from.as_str(),"to":e.to.as_str(),"sites":sites})
}
