use globset::{GlobBuilder, GlobSet, GlobSetBuilder};
use serde_core::de::{Deserializer, MapAccess, Visitor};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use symplex_analysis::{
    ForbiddenImport, GateMode, LogicalPath, RuleId, RuleSettingMut, ScanPolicy, ScanRule, Severity,
    builtin_rule, builtin_rules,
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
    let selected = |rule| {
        matches!(
            rule,
            ScanRule::Local(RuleId::Cyclomatic | RuleId::Cognitive)
        )
    };
    for rule in builtin_rules().filter(|r| !selected(r.id())) {
        match rule.setting_mut(policy) {
            RuleSettingMut::Toggle(on) => *on = false,
            RuleSettingMut::Maximum(max) => *max = None,
            RuleSettingMut::Minimum(min, _) => *min = None,
            RuleSettingMut::Class(pair) => *pair = None,
            RuleSettingMut::Forbidden(pairs) => pairs.clear(),
        }
    }
    policy.severity.retain(|id, _| selected(*id));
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

fn apply_rules(policy: &mut ScanPolicy, key: &str, values: Vec<String>) -> Result<(), String> {
    let mut seen = BTreeSet::new();
    for value in &values {
        let (name, setting) = value
            .split_once('=')
            .ok_or_else(|| format!("{key} expects ID=VALUE"))?;
        let rule = builtin_rule(name).ok_or_else(|| format!("{key}: unknown rule {name:?}"))?;
        if !seen.insert(rule.id()) {
            return Err(format!("{key}: conflicting settings for {name}"));
        }
        if key == "severity" {
            let severity = match setting {
                "info" => Severity::Info,
                "warning" => Severity::Warning,
                _ => return Err(format!("severity for {name} expects info or warning")),
            };
            policy.severity.insert(rule.id(), severity);
        } else {
            set_rule(
                rule.setting_mut(policy),
                name,
                setting,
                rule.default_maximum(),
            )?;
        }
    }
    Ok(())
}

fn set_rule(
    setting: RuleSettingMut<'_>,
    name: &str,
    value: &str,
    default_max: Option<u64>,
) -> Result<(), String> {
    match setting {
        RuleSettingMut::Toggle(enabled) => {
            *enabled = match value {
                "on" => true,
                "off" => false,
                _ => return Err(format!("{name} expects on or off")),
            }
        }
        RuleSettingMut::Maximum(limit) => {
            *limit = parse_maximum(name, value, default_max)?;
        }
        RuleSettingMut::Minimum(min, default) => {
            *min = optional(value, default, |n| {
                n.parse()
                    .map_err(|_| format!("{name} expects a positive minimum, on or off"))
            })?;
        }
        RuleSettingMut::Class(pair) => {
            *pair = optional(value, symplex_analysis::ClassLimits::default(), |v| {
                let invalid = || format!("{name} expects METHODS,COMPLEXITY, on or off");
                let (methods, complexity) = v.split_once(',').ok_or_else(invalid)?;
                Ok(symplex_analysis::ClassLimits {
                    methods: methods.parse().map_err(|_| invalid())?,
                    complexity: complexity.parse().map_err(|_| invalid())?,
                })
            })?;
        }
        RuleSettingMut::Forbidden(_) => return Err(format!("{name} uses forbid pairs")),
    }
    Ok(())
}

fn parse_maximum(name: &str, value: &str, default: Option<u64>) -> Result<Option<u64>, String> {
    match default {
        Some(max) => optional(value, max, |v| {
            v.parse()
                .map_err(|_| format!("{name} expects an unsigned integer maximum, on or off"))
        }),
        None if value == "off" => Ok(None),
        None => value
            .parse()
            .map(Some)
            .map_err(|_| format!("{name} expects an unsigned integer maximum or off")),
    }
}

fn optional<T>(
    value: &str,
    default: T,
    parse: impl FnOnce(&str) -> Result<T, String>,
) -> Result<Option<T>, String> {
    match value {
        "off" => Ok(None),
        "on" => Ok(Some(default)),
        _ => parse(value).map(Some),
    }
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
