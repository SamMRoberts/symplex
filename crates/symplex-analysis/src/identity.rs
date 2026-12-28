//! Stable, source-free identities for comparing findings across revisions.
use crate::{Analysis, ByteSpan, DeclarationKind, Evidence, Finding, ScanFinding, bindings};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

pub(crate) fn local(analysis: &Analysis, source: &str, findings: Vec<Finding>) -> Vec<ScanFinding> {
    if findings.is_empty() {
        return Vec::new();
    }
    let scopes = scopes(analysis, source);
    let mut enclosing = bindings::enclosing(&analysis.declarations);
    findings
        .into_iter()
        .map(|f| {
            let mut hash = Sha256::new();
            if let Some(scope) = enclosing(f.primary.span.start()).and_then(|s| scopes.get(&s)) {
                hash.update(scope);
            }
            // A nested closure can share the nearest named declaration with
            // its parent. Keep the binding/callee anchor, never the score or body.
            if let Some(owner) = f.owner
                && !scopes.contains_key(&owner)
            {
                let prefix = source[..owner.start()]
                    .trim_end_matches(|c: char| c.is_whitespace() || matches!(c, '=' | '('));
                hash.update(b"anonymous\0");
                hash.update(Sha256::digest(identifier(prefix)));
            }
            hash.update(evidence(source, &f));
            ScanFinding {
                fingerprint: Some(hash.finalize().into()),
                ..f.into()
            }
        })
        .collect()
}

// The parser already checked all spans against this exact revision.
fn evidence<'a>(source: &'a str, f: &Finding) -> &'a str {
    let range = match f.evidence {
        // A changed score or body must not change the measured symbol's identity.
        Evidence::Class { .. } | Evidence::Measured { .. } | Evidence::EmptyHandler => return "",
        Evidence::Pattern
        | Evidence::Repeated { .. }
        | Evidence::MutableBinding
        | Evidence::Unreferenced
        | Evidence::Unreachable { .. } => f.primary.span,
        Evidence::Placeholder { name } => name,
        Evidence::Method { receiver } => receiver,
        Evidence::Hook { .. } => f.primary.span,
        Evidence::Annotation { span } => {
            let prefix =
                source[..span.start()].trim_end_matches(|c: char| c.is_whitespace() || c == '?');
            return identifier(prefix);
        }
    };
    &source[range.start()..range.end()]
}

fn identifier(prefix: &str) -> &str {
    prefix
        .rsplit(|c: char| !c.is_alphanumeric() && c != '_' && c != '$')
        .next()
        .unwrap_or("")
}

pub(crate) fn edge(target: &str) -> [u8; 32] {
    Sha256::digest(target).into()
}

pub(crate) fn scopes(analysis: &Analysis, source: &str) -> BTreeMap<ByteSpan, [u8; 32]> {
    let mut scopes = BTreeMap::<ByteSpan, [u8; 32]>::new();
    for d in &analysis.declarations {
        let mut hash = Sha256::new();
        if let Some(parent) = d.scope.and_then(|s| scopes.get(&s)) {
            hash.update(parent);
        }
        // Distinguish different trait implementations of the same type.
        let name = if d.kind == DeclarationKind::Implementation {
            d.signature.unwrap_or(d.name)
        } else {
            d.name
        };
        hash.update(&source[name.start()..name.end()]);
        if analysis.language == crate::Language::CSharp
            && matches!(d.kind, DeclarationKind::Method | DeclarationKind::Function)
            && let Some(sig) = d.signature
        {
            hash.update(csharp_signature(&source[sig.start()..sig.end()]));
        }
        scopes.insert(d.span, hash.finalize().into());
    }
    scopes
}

// Keep word boundaries ("Foo a" and "Fo oa") while ignoring spacing around punctuation.
fn csharp_signature(header: &str) -> String {
    let mut result = String::with_capacity(header.len());
    let mut space = false;
    let word = |c: char| c.is_alphanumeric() || c == '_';
    for c in header.chars() {
        if c.is_whitespace() {
            space = true;
            continue;
        }
        if space && word(c) && result.ends_with(word) {
            result.push(' ');
        }
        result.push(c);
        space = false;
    }
    result
}
