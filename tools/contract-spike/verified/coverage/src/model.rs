use std::collections::{BTreeMap, BTreeSet};

use anyhow::{bail, ensure, Context, Result};

mod explore;
mod parse;

type Pairs = BTreeSet<(String, String)>;
type Relations = BTreeMap<String, Pairs>;
type Endpoints = (String, String);

#[derive(Default)]
pub struct Model {
    name: String,
    kinds: BTreeSet<String>,
    inputs: BTreeMap<String, Endpoints>,
    sets: BTreeSet<String>,
    paths: BTreeMap<String, Endpoints>,
    definitions: Vec<(String, Expression)>,
    laws: Vec<Clause>,
    conjectures: Vec<Clause>,
}

struct Path {
    name: String,
    reverse: bool,
    ends: Endpoints,
}

enum Expression {
    Sources(Path),
    Difference(Path, Path),
    Union(Path, Path),
    Join(Path, Path),
    Closure(Path),
}

struct Clause {
    name: String,
    left: Path,
    test: Test,
}

enum Test {
    Empty,
    Equal(Path),
    Total,
    One,
    AtMostOne,
    Irreflexive,
    Subset(Path),
    Disjoint(Path),
    Requires(Path),
}

#[derive(Default, Debug, Clone)]
pub struct Snapshot {
    entities: BTreeMap<String, BTreeSet<String>>,
    relations: Relations,
}

impl Snapshot {
    pub fn contains(&self, name: &str, id: &str) -> Result<bool> {
        Ok(self
            .relations
            .get(name)
            .with_context(|| format!("missing set: {name}"))?
            .contains(&(id.into(), id.into())))
    }

    // A set is the identity relation restricted to its members.
    pub fn set<'a>(&mut self, name: &str, members: impl IntoIterator<Item = &'a str>) {
        self.edges(name, members.into_iter().map(|x| (x, x)));
    }

    pub fn entities<'a>(&mut self, kind: &str, ids: impl IntoIterator<Item = &'a str>) {
        self.entities
            .insert(kind.into(), ids.into_iter().map(String::from).collect());
    }

    pub fn edges<'a>(&mut self, name: &str, pairs: impl IntoIterator<Item = (&'a str, &'a str)>) {
        self.relations.insert(
            name.into(),
            pairs
                .into_iter()
                .map(|(a, b)| (a.into(), b.into()))
                .collect(),
        );
    }

    pub fn size(&self) -> usize {
        self.entities.values().map(BTreeSet::len).sum()
    }

    pub fn describe(&self) -> String {
        let mut parts: Vec<_> = self.entities.values().flatten().cloned().collect();
        for (name, pairs) in &self.relations {
            parts.extend(pairs.iter().map(|(a, b)| format!("{a} {name} {b}")));
        }
        parts.join(", ")
    }
}

#[derive(Default)]
pub struct Report {
    pub violations: Vec<String>,
    pub answers: BTreeMap<String, Answer>,
}

pub struct Answer {
    pub checked: usize,
    pub failures: usize,
    pub sources: usize,
}

impl Path {
    fn read<'a>(&self, relations: &'a Relations) -> std::borrow::Cow<'a, Pairs> {
        let pairs = &relations[&self.name];
        if self.reverse {
            std::borrow::Cow::Owned(pairs.iter().map(|(a, b)| (b.clone(), a.clone())).collect())
        } else {
            std::borrow::Cow::Borrowed(pairs)
        }
    }
}

fn index(pairs: &Pairs) -> BTreeMap<&String, Vec<&String>> {
    let mut outgoing = BTreeMap::<_, Vec<_>>::new();
    for (start, end) in pairs {
        outgoing.entry(start).or_default().push(end);
    }
    outgoing
}

fn closure(pairs: &Pairs) -> Pairs {
    let outgoing = index(pairs);
    let mut reachable = Pairs::new();
    for (&start, next) in &outgoing {
        let mut pending = next.clone();
        let mut seen = BTreeSet::new();
        while let Some(end) = pending.pop() {
            if seen.insert(end) {
                reachable.insert((start.clone(), end.clone()));
                if let Some(more) = outgoing.get(end) {
                    pending.extend(more);
                }
            }
        }
    }
    reachable
}

impl Expression {
    fn evaluate(&self, relations: &Relations) -> Pairs {
        match self {
            Self::Closure(path) => closure(&path.read(relations)),
            Self::Sources(path) => path
                .read(relations)
                .iter()
                .map(|(x, _)| (x.clone(), x.clone()))
                .collect(),
            Self::Difference(a, b) => a
                .read(relations)
                .difference(&b.read(relations))
                .cloned()
                .collect(),
            Self::Union(a, b) => a
                .read(relations)
                .union(&b.read(relations))
                .cloned()
                .collect(),
            Self::Join(a, b) => {
                let right = b.read(relations);
                let index = index(&right);
                let mut pairs = Pairs::new();
                for (start, middle) in a.read(relations).iter() {
                    if let Some(targets) = index.get(middle) {
                        pairs.extend(targets.iter().map(|end| (start.clone(), (*end).clone())));
                    }
                }
                pairs
            }
        }
    }
}

impl Clause {
    fn evaluate(&self, graph: &Snapshot, relations: &Relations) -> Answer {
        let pairs = self.left.read(relations);
        let mut checked = pairs.len();
        let mut failed = Vec::new();
        match &self.test {
            Test::Empty => failed.extend(pairs.iter().map(|(x, _)| x.clone())),
            Test::Equal(other) => {
                let right = other.read(relations);
                checked = pairs.union(&right).count();
                failed.extend(pairs.symmetric_difference(&right).map(|(x, _)| x.clone()));
            }
            Test::Irreflexive => {
                failed.extend(pairs.iter().filter(|(a, b)| a == b).map(|(a, _)| a.clone()));
            }
            Test::Total | Test::One | Test::AtMostOne => {
                let sources = &graph.entities[&self.left.ends.0];
                checked = sources.len();
                let mut counts = BTreeMap::new();
                for (a, _) in pairs.iter() {
                    *counts.entry(a).or_insert(0) += 1;
                }
                for source in sources {
                    let n = counts.get(source).copied().unwrap_or(0);
                    if (n == 0 && !matches!(self.test, Test::AtMostOne))
                        || (n > 1 && !matches!(self.test, Test::Total))
                    {
                        failed.push(source.clone());
                    }
                }
            }
            Test::Requires(other) => {
                let right = other.read(relations);
                let present: BTreeSet<_> = right.iter().map(|(a, _)| a).collect();
                let sources: BTreeSet<_> = pairs.iter().map(|(a, _)| a).collect();
                checked = sources.len();
                failed.extend(
                    sources
                        .into_iter()
                        .filter(|source| !present.contains(source))
                        .cloned(),
                );
            }
            Test::Subset(other) => {
                let right = other.read(relations);
                failed.extend(
                    pairs
                        .iter()
                        .filter(|p| !right.contains(*p))
                        .map(|(a, _)| a.clone()),
                );
            }
            Test::Disjoint(other) => {
                let right = other.read(relations);
                failed.extend(
                    pairs
                        .iter()
                        .filter(|p| right.contains(*p))
                        .map(|(a, _)| a.clone()),
                );
            }
        }
        Answer {
            checked,
            failures: failed.len(),
            sources: failed.into_iter().collect::<BTreeSet<_>>().len(),
        }
    }
}

impl Model {
    pub fn law_names(&self) -> impl Iterator<Item = &str> {
        self.laws.iter().map(|law| law.name.as_str())
    }

    fn derive(&self, graph: &Snapshot) -> Result<Relations> {
        for kind in &self.kinds {
            ensure!(
                graph.entities.contains_key(kind),
                "missing population: {kind}"
            );
        }
        for (name, (from, to)) in &self.inputs {
            let pairs = graph
                .relations
                .get(name)
                .with_context(|| format!("missing relation: {name}"))?;
            for (a, b) in pairs {
                ensure!(
                    a == b || !self.sets.contains(name),
                    "non-identity pair in set {name}"
                );
                if !graph.entities[from].contains(a) || !graph.entities[to].contains(b) {
                    bail!("unknown endpoint: {a} {name} {b}");
                }
            }
        }
        let mut relations = graph.relations.clone();
        for (name, expression) in &self.definitions {
            relations.insert(name.clone(), expression.evaluate(&relations));
        }
        Ok(relations)
    }

    pub fn evaluate(&self, graph: &Snapshot) -> Result<Report> {
        let relations = self.derive(graph)?;
        let mut report = Report::default();
        for law in &self.laws {
            if law.evaluate(graph, &relations).failures > 0 {
                report.violations.push(law.name.clone());
            }
        }
        if report.violations.is_empty() {
            for conjecture in &self.conjectures {
                report.answers.insert(
                    conjecture.name.clone(),
                    conjecture.evaluate(graph, &relations),
                );
            }
        }
        Ok(report)
    }
}
