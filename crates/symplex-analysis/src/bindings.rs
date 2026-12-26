use std::{cmp::Reverse, collections::BTreeMap, sync::Arc};

use symplex_core::{ByteSpan, Declaration, DeclarationKind, SpanError, Target};
use symplex_parser::SyntaxFacts;

/// Each name maps byte offsets to changes of the visible binding. Repeated
/// references share candidate lists, including for ambiguous imports.
#[derive(Default)]
pub(super) struct Bindings<'a> {
    locals: BTreeMap<&'a str, BTreeMap<usize, Target>>,
    methods: BTreeMap<&'a str, Arc<[ByteSpan]>>,
}

pub(super) fn resolve<'a>(
    facts: &mut SyntaxFacts,
    source: &'a str,
) -> Result<Bindings<'a>, SpanError> {
    let mut index = Bindings::default();
    index.index_locals(&facts.bindings, source)?;
    let mut methods = BTreeMap::<_, Vec<_>>::new();
    for d in &facts.declarations {
        if d.kind == DeclarationKind::Method {
            methods
                .entry(d.name.slice(source)?)
                .or_default()
                .push(d.name);
        }
    }
    index.methods = methods
        .into_iter()
        .map(|(key, items)| (key, items.into()))
        .collect();
    for usage in facts
        .references
        .iter_mut()
        .chain(facts.calls.iter_mut().map(|c| &mut c.callee))
    {
        usage.target = if usage.receiver.is_some() {
            index
                .methods
                .get(usage.name.slice(source)?)
                .cloned()
                .map(Target::Candidates)
                .unwrap_or_default()
        } else {
            index.local(usage.name, source)?
        };
    }
    Ok(index)
}

impl<'a> Bindings<'a> {
    fn index_locals(
        &mut self,
        bindings: &[(ByteSpan, ByteSpan)],
        source: &'a str,
    ) -> Result<(), SpanError> {
        // Lexical extents are nested or disjoint. Process outer scopes first,
        // grouping declarations in the same extent instead of picking a winner.
        let mut groups = BTreeMap::<_, Vec<_>>::new();
        for &(name, scope) in bindings {
            let key = (name.slice(source)?, scope.start(), Reverse(scope.end()));
            groups.entry(key).or_default().push(name);
        }
        for ((key, start, Reverse(end)), names) in groups {
            if start == end {
                continue;
            }
            let target = match names.as_slice() {
                [name] => Target::Binding(*name),
                _ => Target::Candidates(names.into()),
            };
            let changes = self.locals.entry(key).or_default();
            let previous = visible(changes, start);
            changes.insert(start, target);
            // Nested Rust let bindings can share the end of their block.
            changes.entry(end).or_insert(previous);
        }
        Ok(())
    }

    pub(super) fn local(&self, name: ByteSpan, source: &str) -> Result<Target, SpanError> {
        Ok(self
            .locals
            .get(name.slice(source)?)
            .map(|changes| visible(changes, name.start()))
            .unwrap_or_default())
    }
}

fn visible(changes: &BTreeMap<usize, Target>, offset: usize) -> Target {
    changes
        .range(..=offset)
        .next_back()
        .map(|(_, target)| target.clone())
        .unwrap_or_default()
}

/// Walk nested declaration spans once. Supply byte positions in source order.
pub(super) fn enclosing(
    declarations: &[Declaration],
) -> impl FnMut(usize) -> Option<ByteSpan> + '_ {
    let mut starts = declarations.iter().map(|d| d.span).peekable();
    let mut enclosing = Vec::new();
    move |position| {
        while let Some(span) = starts.next_if(|span| span.start() <= position) {
            enclosing.push(span);
        }
        while enclosing.last().is_some_and(|span| span.end() <= position) {
            enclosing.pop();
        }
        enclosing.last().copied()
    }
}
