use super::*;

#[derive(Default)]
pub struct SearchEvidence {
    pub applicable: usize,
    pub witness: Option<Snapshot>,
}

type Witnesses = BTreeMap<String, SearchEvidence>;

struct Search<'a> {
    model: &'a Model,
    witnesses: Witnesses,
    remaining: usize,
}

impl Model {
    /// Search for one witness by iteration from empty outputs. Only the planner
    /// uses this method. Observations must supply every field to `evaluate`.
    pub fn complete(&self, mut graph: Snapshot) -> Result<Snapshot> {
        let mut equations = Vec::new();
        for name in self
            .inputs
            .keys()
            .filter(|n| !graph.relations.contains_key(*n))
        {
            let mut matches = self.laws.iter().filter(|law| {
                law.left.name == *name
                    && !law.left.reverse
                    && matches!(law.test, Test::Equal(_) | Test::Empty)
            });
            let law = matches
                .next()
                .with_context(|| format!("no equation for {name}"))?;
            ensure!(matches.next().is_none(), "multiple equations for {name}");
            equations.push((name, &law.test));
        }
        for (name, _) in &equations {
            graph.relations.insert((*name).clone(), Pairs::new());
        }
        for _ in 0..64 {
            let relations = self.derive(&graph)?;
            let mut changed = false;
            for (name, test) in &equations {
                if let Test::Equal(rhs) = test {
                    let value = rhs.read(&relations);
                    if graph.relations[*name] != *value {
                        graph.relations.insert((*name).clone(), value.into_owned());
                        changed = true;
                    }
                }
            }
            if !changed {
                let failures = self.evaluate(&graph)?.violations;
                ensure!(failures.is_empty(), "invalid witness: {failures:?}");
                return Ok(graph);
            }
        }
        bail!("no fixed point in 64 steps")
    }

    pub fn explore(&self, limit: usize) -> Result<Witnesses> {
        ensure!(
            limit <= 5 && self.kinds.len() <= 6,
            "search exceeds the population budget"
        );
        let mut search = Search {
            model: self,
            witnesses: self
                .conjectures
                .iter()
                .map(|c| (c.name.clone(), SearchEvidence::default()))
                .collect(),
            remaining: 200_000,
        };
        let kinds: Vec<_> = self.kinds.iter().collect();
        for size in 0..=limit {
            search.populate(&mut Snapshot::default(), &kinds, size)?;
        }
        Ok(search.witnesses)
    }
}

impl Search<'_> {
    fn populate(&mut self, graph: &mut Snapshot, kinds: &[&String], left: usize) -> Result<()> {
        if left > kinds.len() * 2 {
            return Ok(());
        }
        let Some((kind, rest)) = kinds.split_first() else {
            return self.connect(graph);
        };
        for n in 0..=left.min(2) {
            graph.entities.insert(
                kind.to_string(),
                (1..=n).map(|i| format!("{kind}{i}")).collect(),
            );
            self.populate(graph, rest, left - n)?;
        }
        Ok(())
    }

    fn connect(&mut self, graph: &mut Snapshot) -> Result<()> {
        let mut possible = Vec::new();
        for (name, (from, to)) in &self.model.inputs {
            for a in &graph.entities[from] {
                for b in &graph.entities[to] {
                    if a == b || !self.model.sets.contains(name) {
                        possible.push((name, (a, b)));
                    }
                }
            }
        }
        let count = 1_usize
            .checked_shl(possible.len() as u32)
            .context("too many possible edges")?;
        self.remaining = self
            .remaining
            .checked_sub(count)
            .context("search exceeds 200000 graphs")?;
        for mask in 0..count {
            for name in self.model.inputs.keys() {
                graph.relations.entry(name.clone()).or_default().clear();
            }
            for (i, (name, (a, b))) in possible.iter().enumerate() {
                if mask & (1 << i) != 0 {
                    graph
                        .relations
                        .get_mut(*name)
                        .unwrap()
                        .insert((a.to_string(), b.to_string()));
                }
            }
            for (name, answer) in self.model.evaluate(graph)?.answers {
                let evidence = self.witnesses.get_mut(&name).unwrap();
                if answer.checked > 0 {
                    evidence.applicable += 1;
                }
                if answer.failures > 0 {
                    evidence.witness.get_or_insert_with(|| graph.clone());
                }
            }
        }
        Ok(())
    }
}
