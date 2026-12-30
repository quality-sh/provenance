use super::*;

type Names = BTreeMap<String, Endpoints>;

fn identifier(name: &str, upper: bool) -> Result<()> {
    let first = name.as_bytes().first().context("empty name")?;
    ensure!(
        first.is_ascii_alphabetic()
            && first.is_ascii_uppercase() == upper
            && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_'),
        "invalid name: {name}"
    );
    Ok(())
}

fn path(names: &Names, word: &str) -> Result<Path> {
    let name = word.strip_prefix('~').unwrap_or(word);
    let reverse = name != word;
    let mut ends = names
        .get(name)
        .with_context(|| format!("unknown path: {name}"))?
        .clone();
    if reverse {
        std::mem::swap(&mut ends.0, &mut ends.1);
    }
    Ok(Path {
        name: name.into(),
        reverse,
        ends,
    })
}

fn self_path(names: &Names, word: &str) -> Result<Path> {
    let p = path(names, word)?;
    ensure!(p.ends.0 == p.ends.1, "different endpoint types: {word}");
    Ok(p)
}

fn expression(names: &Names, words: &[&str]) -> Result<(Endpoints, Expression)> {
    match words {
        ["sources", p] => {
            let p = path(names, p)?;
            Ok(((p.ends.0.clone(), p.ends.0.clone()), Expression::Sources(p)))
        }
        ["closure", p] => {
            let p = self_path(names, p)?;
            Ok((p.ends.clone(), Expression::Closure(p)))
        }
        [a, op, b] => {
            let (a, b) = (path(names, a)?, path(names, b)?);
            match *op {
                "|" if a.ends == b.ends => Ok((a.ends.clone(), Expression::Union(a, b))),
                "-" if a.ends == b.ends => Ok((a.ends.clone(), Expression::Difference(a, b))),
                "/" if a.ends.1 == b.ends.0 => {
                    Ok(((a.ends.0.clone(), b.ends.1.clone()), Expression::Join(a, b)))
                }
                _ => bail!("invalid path expression: {}", words.join(" ")),
            }
        }
        _ => bail!("expected a path expression"),
    }
}

fn predicate(names: &Names, words: &[&str]) -> Result<(Path, Test)> {
    match words {
        ["irreflexive", p] => Ok((self_path(names, p)?, Test::Irreflexive)),
        ["empty", p] => Ok((path(names, p)?, Test::Empty)),
        ["one", p] => Ok((path(names, p)?, Test::One)),
        ["atMostOne", p] => Ok((path(names, p)?, Test::AtMostOne)),
        ["total", p] => Ok((path(names, p)?, Test::Total)),
        [a, op, b] => {
            let (a, b) = (path(names, a)?, path(names, b)?);
            ensure!(a.ends.0 == b.ends.0, "different source types");
            if *op == "requires" {
                return Ok((a, Test::Requires(b)));
            }
            ensure!(a.ends == b.ends, "different target types");
            match *op {
                "subset" => Ok((a, Test::Subset(b))),
                "=" => Ok((a, Test::Equal(b))),
                "disjoint" => Ok((a, Test::Disjoint(b))),
                _ => bail!("unknown predicate: {op}"),
            }
        }
        _ => bail!("expected a predicate"),
    }
}

fn block<'a>(text: &'a str, keyword: &str) -> Result<(&'a str, Vec<Vec<&'a str>>)> {
    let mut lines = text
        .lines()
        .map(|l| l.split_whitespace().collect::<Vec<_>>())
        .filter(|line| !line.is_empty());
    let header = lines.next().context("empty declaration")?;
    let [kind, name, "{"] = header.as_slice() else {
        bail!("expected {keyword} Name {{")
    };
    ensure!(*kind == keyword, "expected {keyword}");
    identifier(name, true)?;
    ensure!(
        lines.next_back().context("incomplete declaration")? == ["}"],
        "expected closing brace"
    );
    Ok((name, lines.collect()))
}

impl Model {
    pub fn parse(text: &str) -> Result<Self> {
        let (name, body) = block(text, "domain")?;
        let mut m = Self {
            name: name.into(),
            ..Self::default()
        };
        for line in body {
            match line.as_slice() {
                ["entity", name] => {
                    identifier(name, true)?;
                    ensure!(m.kinds.insert(name.to_string()), "duplicate entity: {name}");
                }
                ["set", name, ":", kind] => {
                    identifier(name, false)?;
                    ensure!(m.kinds.contains(*kind), "unknown kind of {name}");
                    let ends = (kind.to_string(), kind.to_string());
                    ensure!(
                        m.paths.insert(name.to_string(), ends.clone()).is_none(),
                        "duplicate path: {name}"
                    );
                    m.inputs.insert(name.to_string(), ends);
                    m.sets.insert(name.to_string());
                }
                ["relation", name, ":", from, "->", to] => {
                    identifier(name, false)?;
                    ensure!(
                        m.kinds.contains(*from) && m.kinds.contains(*to),
                        "unknown endpoint of {name}"
                    );
                    let ends = (from.to_string(), to.to_string());
                    ensure!(
                        m.paths.insert(name.to_string(), ends.clone()).is_none(),
                        "duplicate path: {name}"
                    );
                    m.inputs.insert(name.to_string(), ends);
                }
                ["let", name, "=", words @ ..] => m.define(name, words)?,
                ["law", name, ":", words @ ..] => m.laws.push(m.clause(name, words)?),
                _ => bail!("invalid declaration: {}", line.join(" ")),
            }
        }
        ensure!(!m.kinds.is_empty(), "expected a domain entity");
        Ok(m)
    }

    pub fn with_conjectures(mut self, text: &str) -> Result<Self> {
        let (name, body) = block(text, "conjectures")?;
        ensure!(self.name == name, "expected conjectures for {}", self.name);
        for line in body {
            match line.as_slice() {
                ["let", name, "=", words @ ..] => self.define(name, words)?,
                ["conjecture", name, ":", words @ ..] => {
                    self.conjectures.push(self.clause(name, words)?)
                }
                _ => bail!("invalid conjecture declaration: {}", line.join(" ")),
            }
        }
        Ok(self)
    }

    fn define(&mut self, name: &str, words: &[&str]) -> Result<()> {
        identifier(name, false)?;
        let (ends, term) = expression(&self.paths, words)?;
        ensure!(
            self.paths.insert(name.into(), ends).is_none(),
            "duplicate path: {name}"
        );
        self.definitions.push((name.into(), term));
        Ok(())
    }

    fn clause(&self, name: &str, words: &[&str]) -> Result<Clause> {
        identifier(name, false)?;
        ensure!(
            !self
                .laws
                .iter()
                .chain(&self.conjectures)
                .any(|c| c.name == name),
            "duplicate clause: {name}"
        );
        let (left, test) = predicate(&self.paths, words)?;
        Ok(Clause {
            name: name.into(),
            left,
            test,
        })
    }
}
