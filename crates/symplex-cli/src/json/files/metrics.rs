use super::*;

pub(super) struct Measurements<'a>(pub &'a Metrics);

impl Serialize for Measurements<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let metrics = self.0;
        let file = match &metrics.file {
            Ok(f) => scores(f.cyclomatic, f.maintainability_index, &f.lines, &f.halstead),
            Err(reason) => unavailable(*reason),
        };
        let mut map = serializer.serialize_map(None)?;
        map.serialize_entry("version", &metrics.version)?;
        map.serialize_entry("file", &file)?;
        map.serialize_entry("callables", &Rows(&metrics.callables, callable))?;
        map.end()
    }
}

fn callable(c: &CallableMetrics) -> Value {
    let mut record = scores(c.cyclomatic, c.maintainability_index, &c.lines, &c.halstead);
    record["span"] = span(c.span);
    record["physical_lines"] = c.physical_lines.into();
    record["parameters"] = c.parameters.into();
    record["max_nesting"] = c.max_nesting.into();
    record["cognitive"] = c.cognitive.into();
    record["max_logical_operators"] = c.max_logical_operators.into();
    record
}

fn scores(cyclomatic: usize, index: Measurement, lines: &LineCounts, h: &Halstead) -> Value {
    json!({
        "cyclomatic":cyclomatic,"maintainability_index":measurement(index),
        "lines":{"code":lines.code,"comment_only":lines.comment_only,"code_to_comment":measurement(lines.code_to_comment)},
        "halstead":{"distinct_operators":h.distinct_operators,"distinct_operands":h.distinct_operands,
            "operators":h.operators,"operands":h.operands,"volume":measurement(h.volume),
            "difficulty":measurement(h.difficulty),"effort":measurement(h.effort)}
    })
}

fn measurement(value: Measurement) -> Value {
    value.map_or_else(unavailable, Value::from)
}

fn unavailable(reason: Unavailable) -> Value {
    use Unavailable::*;
    let code = match reason {
        EmptyVocabulary => "empty_vocabulary",
        NoOperands => "no_operands",
        NoCommentLines => "no_comment_lines",
        NoCodeLines => "no_code_lines",
        ZeroVolume => "zero_volume",
        IncompleteInput => "incomplete_input",
    };
    json!({"unavailable":code})
}
