use globset::{GlobBuilder, GlobSet, GlobSetBuilder};
use serde_core::de::{Deserializer, MapAccess, Visitor};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use symplex_analysis::{
    ArchitectureRule, ForbiddenImport, GateMode, Limits, LogicalPath, RuleId, RuleOptions,
    ScanPolicy, ScanRule, Severity,
};

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Format {
    Text,
    Json,
}

pub(crate) enum Source {
    Git(String),
    Snapshot(LogicalPath),
    Write(LogicalPath),
}

pub(crate) struct Settings {
    pub source: Option<Source>,
    pub ci: bool,
    pub mode: Option<GateMode>,
    pub policy: ScanPolicy,
    pub format: Format,
    pub max_bytes: u64,
    pub include: Vec<String>,
    pub exclude: Vec<String>,
    includes: GlobSet,
    excludes: GlobSet,
}

impl Settings {
    pub(super) fn parse(config: Option<&[u8]>, args: &[&str]) -> Result<Self, String> {
        let mut settings = Self {
            source: None,
            ci: false,
            mode: None,
            policy: ScanPolicy::default(),
            format: Format::Text,
            max_bytes: 1024 * 1024,
            include: vec![],
            exclude: vec![],
            includes: GlobSet::empty(),
            excludes: GlobSet::empty(),
        };
        let mut flags = flags(args)?;
        let complexity_only = flags.remove("complexity-only").is_some();
        if complexity_only {
            // Seed before both layers so an explicit "off" survives.
            settings.policy.local.limits.cyclomatic = Some(10);
            settings.policy.local.limits.cognitive = Some(15);
        }
        if let Some(bytes) = config {
            repository(bytes)
                .and_then(|layer| settings.apply(layer))
                .map_err(|e| format!("symplex.json: {e}. Correct symplex.json and retry."))?;
        }
        settings.ci = match flags.remove("context") {
            Some(v) => v[0] == "--ci",
            None => std::env::var("CI").is_ok_and(|s| s == "1" || s.eq_ignore_ascii_case("true")),
        };
        settings.apply(flags)?;
        if complexity_only {
            retain_complexity(&mut settings.policy);
        }
        if settings.ci
            && settings.source.is_none()
            && let Ok(branch) = std::env::var("GITHUB_BASE_REF")
            && !branch.is_empty()
        {
            settings.source = Some(git_source(&format!("refs/remotes/origin/{branch}"))?);
        }
        Ok(settings)
    }

    pub(crate) fn effective_mode(&self) -> GateMode {
        self.mode.unwrap_or(if self.ci {
            GateMode::Ratcheting
        } else {
            GateMode::Advisory
        })
    }

    pub(super) fn excluded(&self, path: &str) -> bool {
        self.excludes.is_match(path)
    }
    pub(super) fn included(&self, path: &str) -> bool {
        self.includes.is_empty() || self.includes.is_match(path)
    }

    fn apply(&mut self, layer: Layer) -> Result<(), String> {
        if ["baseline", "write_baseline", "git"]
            .iter()
            .filter(|k| layer.contains_key(**k))
            .count()
            > 1
        {
            return Err("conflicting baseline sources".into());
        }
        for (key, values) in layer {
            match key.as_str() {
                "mode" => self.mode = Some(mode(&values[0])?),
                "git" => self.source = Some(git_source(&values[0])?),
                "baseline" => self.source = Some(Source::Snapshot(snapshot_path(&values[0])?)),
                "write_baseline" => self.source = Some(Source::Write(snapshot_path(&values[0])?)),
                "format" => {
                    self.format = match values[0].as_str() {
                        "text" => Format::Text,
                        "json" => Format::Json,
                        _ => return Err("format expects text or json".into()),
                    }
                }
                "max_bytes" => {
                    self.max_bytes = values[0]
                        .parse()
                        .ok()
                        .filter(|v| (1..=16_777_216).contains(v))
                        .ok_or("max_bytes expects 1 to 16777216 bytes")?
                }
                "include" => {
                    self.includes = patterns("include", &values)?;
                    self.include = values;
                }
                "exclude" => {
                    self.excludes = patterns("exclude", &values)?;
                    self.exclude = values;
                }
                "forbid" => {
                    self.policy.architecture.forbidden = values
                        .iter()
                        .map(|pair| boundary(pair))
                        .collect::<Result<_, _>>()?
                }
                "rules" | "severity" => apply_rules(&mut self.policy, &key, values)?,
                _ => return Err(format!("unknown setting {key:?}")),
            }
        }
        Ok(())
    }
}

fn retain_complexity(policy: &mut ScanPolicy) {
    policy.local = RuleOptions {
        limits: Limits {
            cyclomatic: policy.local.limits.cyclomatic,
            cognitive: policy.local.limits.cognitive,
            ..Limits::default()
        },
        unwrap: false,
        explicit_any: false,
        conditional_state: false,
        placeholder: false,
    };
    policy.architecture = Default::default();
    policy.severity.retain(|rule, _| {
        matches!(
            rule,
            ScanRule::Local(RuleId::Cyclomatic | RuleId::Cognitive)
        )
    });
}

fn patterns(key: &str, values: &[String]) -> Result<GlobSet, String> {
    let mut builder = GlobSetBuilder::new();
    for value in values {
        let error = || format!("{key} expects a valid repository-relative glob");
        LogicalPath::new(value).map_err(|_| error())?;
        builder.add(
            GlobBuilder::new(value)
                .literal_separator(true)
                .build()
                .map_err(|_| error())?,
        );
    }
    builder
        .build()
        .map_err(|_| format!("{key} glob set is too complex"))
}

fn boundary(pair: &str) -> Result<ForbiddenImport, String> {
    let error = "forbid expects repository-relative FROM=TO paths";
    let (from, to) = pair.split_once('=').ok_or(error)?;
    Ok(ForbiddenImport {
        from: LogicalPath::new(from).map_err(|_| error)?,
        to: LogicalPath::new(to).map_err(|_| error)?,
    })
}

pub(crate) const RULES: [ScanRule; 12] = {
    use RuleId::*;
    use ScanRule::{Architecture, Local};
    [
        Local(Cognitive),
        Local(Cyclomatic),
        Local(LogicalOperators),
        Local(Nesting),
        Local(Parameters),
        Local(PhysicalLines),
        Local(ConditionalState),
        Local(Placeholder),
        Local(Unwrap),
        Local(ExplicitAny),
        Architecture(ArchitectureRule::Cycle),
        Architecture(ArchitectureRule::ForbiddenImport),
    ]
};

fn apply_rules(policy: &mut ScanPolicy, key: &str, values: Vec<String>) -> Result<(), String> {
    let mut seen = BTreeSet::new();
    for value in &values {
        let (name, setting) = value
            .split_once('=')
            .ok_or_else(|| format!("{key} expects ID=VALUE"))?;
        let rule = RULES
            .into_iter()
            .find(|r| r.as_str() == name)
            .ok_or_else(|| format!("{key}: unknown rule {name:?}"))?;
        if !seen.insert(rule) {
            return Err(format!("{key}: conflicting settings for {name}"));
        }
        if key == "severity" {
            let severity = match setting {
                "info" => Severity::Info,
                "warning" => Severity::Warning,
                _ => return Err(format!("severity for {name} expects info or warning")),
            };
            policy.severity.insert(rule, severity);
        } else {
            set_rule(policy, rule, setting)?;
        }
    }
    Ok(())
}

fn set_rule(policy: &mut ScanPolicy, rule: ScanRule, value: &str) -> Result<(), String> {
    use RuleId::*;
    use ScanRule::{Architecture, Local};
    let toggle = || match value {
        "on" => Ok(true),
        "off" => Ok(false),
        _ => Err(format!("{} expects on or off", rule.as_str())),
    };
    let limit = || match value {
        "off" => Ok(None),
        _ => value.parse::<u64>().map(Some).map_err(|_| {
            format!(
                "{} expects an unsigned integer maximum or off",
                rule.as_str()
            )
        }),
    };
    let local = &mut policy.local;
    match rule {
        Local(Cognitive) => local.limits.cognitive = limit()?,
        Local(Cyclomatic) => local.limits.cyclomatic = limit()?,
        Local(LogicalOperators) => local.limits.logical_operators = limit()?,
        Local(Nesting) => local.limits.nesting = limit()?,
        Local(Parameters) => local.limits.parameters = limit()?,
        Local(PhysicalLines) => local.limits.physical_lines = limit()?,
        Local(ConditionalState) => local.conditional_state = toggle()?,
        Local(Placeholder) => local.placeholder = toggle()?,
        Local(Unwrap) => local.unwrap = toggle()?,
        Local(ExplicitAny) => local.explicit_any = toggle()?,
        Architecture(ArchitectureRule::Cycle) => policy.architecture.cycles = toggle()?,
        Architecture(ArchitectureRule::ForbiddenImport) => {
            return Err("architecture.forbidden-import uses forbid pairs".into());
        }
    }
    Ok(())
}

type Layer = BTreeMap<String, Vec<String>>;

fn flags(args: &[&str]) -> Result<Layer, String> {
    let mut layer = Layer::new();
    let mut args = args.iter().copied();
    while let Some(flag) = args.next() {
        if flag == "--complexity-only" {
            if layer.insert("complexity-only".into(), vec![]).is_some() {
                return Err("duplicate --complexity-only".into());
            }
            continue;
        }
        if matches!(flag, "--ci" | "--local") {
            if layer.insert("context".into(), vec![flag.into()]).is_some() {
                return Err("choose one of --ci or --local".into());
            }
            continue;
        }
        let key = value_key(flag)?;
        let value = args
            .next()
            .filter(|v| !v.starts_with("--"))
            .ok_or_else(|| format!("{flag} requires a value"))?;
        let values = layer.entry(key.into()).or_default();
        if matches!(
            key,
            "format" | "mode" | "max_bytes" | "git" | "baseline" | "write_baseline"
        ) && !values.is_empty()
        {
            return Err(format!("conflicting {flag} settings"));
        }
        values.push(value.into());
    }
    Ok(layer)
}

fn value_key(flag: &str) -> Result<&str, String> {
    match flag.strip_prefix("--") {
        Some("rule") => Ok("rules"),
        Some("max-bytes") => Ok("max_bytes"),
        Some("write-baseline") => Ok("write_baseline"),
        Some(
            key @ ("mode" | "git" | "baseline" | "severity" | "include" | "exclude" | "format"
            | "forbid"),
        ) => Ok(key),
        _ => Err(format!("unknown scan option {flag:?}")),
    }
}

// Read entries before collecting them so duplicate keys cannot overwrite a policy.
struct Entries;
impl<'de> Visitor<'de> for Entries {
    type Value = Vec<(String, Value)>;
    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("a settings object")
    }
    fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Self::Value, M::Error> {
        let mut entries = Vec::new();
        while let Some(entry) = map.next_entry()? {
            entries.push(entry);
        }
        Ok(entries)
    }
}

fn repository(bytes: &[u8]) -> Result<Layer, String> {
    let mut json = serde_json::Deserializer::from_slice(bytes);
    let invalid = |e: serde_json::Error| {
        format!(
            "expected one JSON object at line {}, column {}",
            e.line(),
            e.column()
        )
    };
    let entries = json.deserialize_map(Entries).map_err(invalid)?;
    json.end().map_err(invalid)?;
    let mut seen = BTreeSet::new();
    let mut layer = Layer::new();
    for (key, value) in entries {
        if !seen.insert(key.clone()) {
            return Err(format!("duplicate key {key:?}"));
        }
        let values = match key.as_str() {
            "schema_version" if value.as_u64() == Some(1) => continue,
            "schema_version" => return Err("schema_version must be 1".into()),
            "max_bytes" => vec![
                value
                    .as_u64()
                    .ok_or("max_bytes expects an unsigned integer")?
                    .to_string(),
            ],
            "mode" => vec![
                value
                    .as_str()
                    .ok_or("mode expects an enforcement name")?
                    .into(),
            ],
            "git" => vec![value.as_str().ok_or("git expects a revision")?.into()],
            "baseline" => vec![value.as_str().ok_or("baseline expects a JSON path")?.into()],
            "format" => vec![value.as_str().ok_or("format expects text or json")?.into()],
            "rules" | "severity" | "include" | "exclude" | "forbid" => {
                let error = || format!("{key} expects an array of strings");
                value
                    .as_array()
                    .ok_or_else(error)?
                    .iter()
                    .map(|v| v.as_str().map(str::to_owned).ok_or_else(error))
                    .collect::<Result<_, _>>()?
            }
            _ => return Err(format!("unknown setting {key:?}")),
        };
        layer.insert(key, values);
    }
    Ok(layer)
}

fn snapshot_path(path: &str) -> Result<LogicalPath, String> {
    let invalid =
        "baseline expects a repository-relative .json file outside VCS data and symplex.json";
    if !path.ends_with(".json")
        || path.eq_ignore_ascii_case(super::CONFIG)
        || path
            .split('/')
            .any(|part| matches!(part.to_ascii_lowercase().as_str(), ".git" | ".hg" | ".svn"))
    {
        return Err(invalid.into());
    }
    LogicalPath::new(path).map_err(|_| invalid.into())
}

fn git_source(target: &str) -> Result<Source, String> {
    if target.is_empty()
        || target.starts_with('-')
        || target.contains([':', '\0'])
        || target.chars().any(char::is_whitespace)
    {
        return Err("git expects one commit revision, not an option or a path".into());
    }
    Ok(Source::Git(target.into()))
}

fn mode(value: &str) -> Result<GateMode, String> {
    match value {
        "advisory" => Ok(GateMode::Advisory),
        "strict" => Ok(GateMode::Strict),
        "regression" | "regression-based" => Ok(GateMode::Regression),
        "ratcheting" => Ok(GateMode::Ratcheting),
        _ => Err("mode expects advisory, strict, regression or ratcheting".into()),
    }
}
