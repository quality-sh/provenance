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
        ["closure", p] => {
            let p = self_path(names, p)?;
            Ok((p.ends.clone(), Expression::Closure(p)))
        }
        [a, op, b] => {
            let (a, b) = (path(names, a)?, path(names, b)?);
            match *op {
                "|" if a.ends == b.ends => Ok((a.ends.clone(), Expression::Union(a, b))),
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
        ["one", p] => Ok((path(names, p)?, Test::One)),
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
                "disjoint" => Ok((a, Test::Disjoint(b))),
                _ => bail!("unknown predicate: {op}"),
            }
        }
        _ => bail!("expected a predicate"),
    }
}

impl Model {
    pub fn parse(text: &str) -> Result<Self> {
        let lines: Vec<_> = text
            .lines()
            .map(|l| l.split_whitespace().collect::<Vec<_>>())
            .filter(|l| !l.is_empty())
            .collect();
        let Some((header, rest)) = lines.split_first() else {
            bail!("empty domain")
        };
        let ["domain", name, "{"] = header.as_slice() else {
            bail!("expected domain Name {{")
        };
        identifier(name, true)?;
        let Some((end, body)) = rest.split_last() else {
            bail!("incomplete domain")
        };
        ensure!(end == &["}"], "expected closing brace");
        let mut m = Self::default();
        let mut names = Names::new();
        for line in body {
            match line.as_slice() {
                ["entity", name] => {
                    identifier(name, true)?;
                    ensure!(m.kinds.insert(name.to_string()), "duplicate entity: {name}");
                }
                ["relation", name, ":", from, "->", to] => {
                    identifier(name, false)?;
                    ensure!(
                        m.kinds.contains(*from) && m.kinds.contains(*to),
                        "unknown endpoint of {name}"
                    );
                    let ends = (from.to_string(), to.to_string());
                    ensure!(
                        names.insert(name.to_string(), ends.clone()).is_none(),
                        "duplicate path: {name}"
                    );
                    m.inputs.insert(name.to_string(), ends);
                }
                ["let", name, "=", words @ ..] => {
                    identifier(name, false)?;
                    let (ends, term) = expression(&names, words)?;
                    ensure!(
                        names.insert(name.to_string(), ends).is_none(),
                        "duplicate path: {name}"
                    );
                    m.definitions.push((name.to_string(), term));
                }
                [kind @ ("law" | "ask"), name, ":", words @ ..] => {
                    identifier(name, false)?;
                    ensure!(
                        !m.clauses.iter().any(|c| c.name == *name),
                        "duplicate clause: {name}"
                    );
                    let (left, test) = predicate(&names, words)?;
                    m.clauses.push(Clause {
                        name: name.to_string(),
                        law: *kind == "law",
                        left,
                        test,
                    });
                }
                _ => bail!("invalid declaration: {}", line.join(" ")),
            }
        }
        ensure!(m.clauses.iter().any(|c| !c.law), "expected a question");
        Ok(m)
    }
}
