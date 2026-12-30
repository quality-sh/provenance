# Explore a domain or generate a checker

## Generate Requirement lifecycle tests

Run these commands in this directory with Rust, Cargo and Git:

```sh
make generate-lifecycle
make lifecycle
make lifecycle-overlap
```

The first command writes Rust tests to `build/lifecycle/tests.rs`.
The second generates the tests and runs them against the Provenance CLI.
Each test creates a separate temporary Git repository. It uses `init`,
creates Requirements, and accepts their initial submissions with a fixture
reviewer. To use a local Issue 9 dictionary PDF for `init`, set `STE_PDF`
to its absolute path. Set `PROVENANCE` to select the CLI as for `make dogfood`.

[Lifecycle.domain](relations/Lifecycle.domain) describes an observation
before and after a change. For example, `parents / remaining` selects
links to parents that stay live. Affected children with no such link
enter the archive. An archived child keeps its parent links. A child
that stays live loses only the links to archived parents.

[Lifecycle.conjectures](relations/Lifecycle.conjectures) supplies search
goals. For example, a counterexample to `empty survivors` exercises a
child that stays live. Each goal selects the first witness in order of
population size, then link count. The search tries two to five initially
active Requirements. Each record after the root refines a nonempty subset
of earlier records. In the generated tests, bit `i` in a parent mask
selects record `i`. For example, `[0, 1, 2, 2, 12]` gives two children of
record 1 and a shared child of records 2 and 3.

The planner selects record 1 for archive. For supersession, record 2 is
its sibling and record 3 is the selected child. The planner starts with
empty outputs and applies the law equations until the outputs stop changing.
Generation fails if the planner cannot find a valid witness in 64 steps
or a goal has no witness within the search bounds.

The test reads the actual records, including archived records. It checks
the laws after the request and after acceptance or rejection. It also
checks a supersession declaration separately from a selected parent move.
The checker requires observations for every input. It never fills missing
observations from the equations. Content covers statements and descriptions.
The tests supply both a commit and a time. They check the result of a move,
not the order of its internal writes.

`make lifecycle-overlap` uses [Lifecycle.links](relations/Lifecycle.links)
to compare the laws with the existing Rule bindings in `PROVENANCE_REPO`.
Each row names a related Rule followed by one or more laws. The command
checks the names and counts implementation and verification sites.
A link can cover part of a Rule. Counts do not show that two tests cover
the same cases. The links do not bind the experiment to product Rules.

### Compare archive test plans

Run `make generate-interactions` to print the plans and write Rust tests
to `build/interactions/tests.rs`. To run a plan, set `STE_PDF` to the
absolute path of the Issue 9 dictionary PDF, or use an available test
dictionary cache. Use `PROVENANCE` to select the CLI.

- `make pairs` covers each feasible pair of factor values.
- `make mixed` also covers two groups of three factors. The groups are
  history, survivors and decision; and route, order and decision.
- `make triples` covers each feasible triple of factor values.
- `make interactions` runs the union once. Each test name lists the
  plans that use it. A failed law fails the test in each such plan.

The generator also lists the original archive goals that each plan
misses. It checks the goals against the predicted results of cases
that start with all records live. The original goals assume this initial
state. For example, a link to a previously archived parent does not
show that the archive followed two branches of a diamond. Run
`make lifecycle` for the original cases.

The planner tries graphs of three to five Requirements. It selects
record 1 for archive. The last child must have a parent that would
enter the archive on approval. The planner uses the same child and
parent classification for all three review decisions.

The printed row has six values, in this order:

| Factor | Values |
| --- | --- |
| Parents of the last child | 1, 2, 3 or more (3) |
| Parents that would stay live on approval | 0, 1, 2 or more (2) |
| Route from the selected record to the child | Direct (1), through another newly archived parent (2), both (3) |
| History | All live (0), earlier archive on a merged branch (1) |
| Identity order | Child sorts after the parents (0), before the selected record and its descendants (1) |
| Decision | Accept (0), reject (1), withdraw (2) |

For a merge, one branch archives record 2. The other branch adds the
child under record 2 and at least one other parent. Git uses the CLI
merge driver. The test checks the initial links and statuses after
the merge. It then requests the archive of record 1.

If a child stays live, the placement law removes all its archived
parent links. A CLI that removes only the links to parents in the
current cascade fails this check after a merge. Compare each case
with the unchanged CLI before you count a mutation as detected.

The domain supplies the predicted archive membership. The experiment
selects the factors and the two groups for mixed coverage. The planner
uses the smallest graph for each feasible row, then selects the row
that covers the most remaining interactions. The first row in numeric
order wins a tie. A plan fails generation if it needs more than 64 cases.
This search does not establish a minimum suite size. Coverage applies
only to the selected factors, graph bounds and histories.

## Explore relationships

Run `make explore` here with Rust and Cargo. The Rust interpreter reads
[the domain](relations/Traceability.domain) and
[the conjectures](relations/Traceability.conjectures). The search needs
no generated files, Lean toolchain, Provenance binary or graph.

The domain defines the relationships and the laws. For example:

```text
relation refines    : Rule -> Requirement
relation producedBy : Rule -> Resolution
relation addresses  : Resolution -> Requirement

law ruleAnchor : total refines
law decisionAnchor : total addresses
```

The two laws require each Rule and each Resolution to name at least one
Requirement. Test a further claim in the separate conjecture file:

```text
conjectures Traceability {
  let sharedRequirement = refines / ~addresses
  conjecture sharesAnchor : producedBy subset sharedRequirement
}
```

The conjecture states that a Rule and its producing Resolution name a
Requirement in common. The interpreter finds a Rule that refines one
Requirement and a Resolution that addresses another. Both laws hold.
The conjecture file can add paths for the experiment. It cannot change
a domain path or add a law.

The search tries all populations with up to five identities in total and
two of each kind. For each population it tries every subset of the possible
typed links. It shows a counterexample with the fewest identities for each
conjecture it can disprove. Absence of a counterexample applies only to these
bounds. The search stops with an error if a model needs more than 200,000
graphs or declares more than six kinds.

### Run an experiment

Use a stable checkout and the `PROVENANCE` and `PROVENANCE_REPO` settings
described below for `make dogfood`.

- `make check-domain` checks only the laws. It does not read conjectures.
- `make compare` also checks each conjecture against the snapshot.
  A failed law stops the check. A counterexample to a conjecture does not.
- `make experiment` runs the bounded search and the snapshot comparison.
  Each completed run saves a copy of both input files and `evidence.txt`
  in a separate local directory under `build/experiments/`. The evidence
  includes the scan commit when available, model counterexamples and
  snapshot counts. It does not contain a copy of the checkout.

The comparison includes all lifecycle states. It counts exceptions and
distinct starting identities with exceptions. Both the search and the
comparison identify conjectures for which no case applied.

To adopt a conjecture in the model, move its expression into the domain
as a `law`. Move any paths it needs, too. To dismiss a conjecture, remove
it and any unused paths. Record the reason in the commit. Git keeps the
prior text. Neither action changes the Provenance graph.

The projection gives each binding site that names a known Rule a separate
identity for this scan. It reports unresolved sites separately. One site
has one owner and one role by construction. This comparison does not test
site discovery or the success of a test run.

### Read a relationship declaration

An `entity` names a kind of identity. A `relation` is a set of ordered
pairs. A `let` names a path. The interpreter checks the types at each end.

- `~a` reverses a path. `a / b` follows `a` then `b`. `a | b` takes the union.
- `set` declares a subset of one kind of entity. Each member links to
  itself. Thus `s / a` restricts the sources of `a` to `s`, and `a / s`
  restricts its targets. `sources a` gives the set of starting identities.
- `a - b` removes the pairs in `b` from `a`. `a = b` requires the same
  pairs on both sides. `empty a` requires zero pairs.
- `closure a` follows one or more links of `a`. `irreflexive` excludes
  paths that return to the starting identity.
- `total a` requires at least one target for each starting identity.
  `one a` requires exactly one. `atMostOne a` permits zero or one.
- `a subset b` tests each pair of `a` for membership in `b`.
  `a disjoint b` tests that no pair occurs in both.
- `a requires b` tests only starting identities. Each identity with a
  target in `a` must also have a target in `b`. The targets can differ.

This relationship interpreter and the generator below use separate
experimental grammars. The proofs for quantities do not cover either
relationship search or the comparison with a checkout.

## Generate a checker

Run `make` in this directory with Lean 4.22.0 and `leanc` on `PATH`.
Elan reads `lean-toolchain`. The build can also use a local toolchain
in `build/lean/`. The generator uses only the Lean distribution.

The build reads `models/Name.domain` and writes files to `generated/`.
Quantity models produce Lean modules with proofs. Set models produce
experimental Rust modules. The build uses `rustc` to check each module.
The proofs do not cover sets or the Rust target.
Use the output only after a successful build.

## Check Provenance with its own graph

Run `make dogfood` with Cargo and the current Provenance CLI.
The build uses `build/provenance` if present, then `provenance` on `PATH`.
To test a separate checkout, use absolute paths:

```sh
PROVENANCE=/path/to/provenance PROVENANCE_REPO=/path/to/checkout make dogfood
```

[BindingCoverage.domain](models/BindingCoverage.domain) defines the parts
of a Rule and a binding that affect coverage in one scope.

```text
entity Rule {
  key id
  status : draft | review | active | deprecated | archived
}

relation Binding {
  rule : Rule.id
  role : implementation | verification
}

set unverified : Rule.id

let active = Rule.id where status = active
let verified = Binding.rule where role = verification

law verification : unverified = active - verified
```

The key identifies one Rule in the scope. A repeated key is an error.
Many bindings can cite the same key. A binding can also cite a key that
has no Rule. The checker keeps that reference so the identity law can
compare it with the reported unknown references.

Each `set` contains observed identities. A `let` names a set that the
checker derives. A `where` clause selects rows by one or more values,
for example `where status = deprecated | archived`. A law compares two
sets of the same identity type. Use `|` for union, `&` for intersection
and `-` for difference. Name an intermediate result to use it again.

This experiment supports one key or reference and one categorical field
per declaration. It checks one snapshot. It does not specify which
status changes are permitted.

[The Rust projection](coverage/src/main.rs) reads all pages of Rule search,
including terminal records. It runs a full `check --bindings` and reads
the evidence sites and the reported findings separately. The generated
Rust module defines the identity types and the permitted field values.
It selects the identities and lists missing and unexpected members.
To try a different policy, change `where status = active` to
`where status = active | review` in the model and run `make dogfood`.
The differences show where the scanner disagrees with that policy.

This checks how the scanner derives findings from observed sites. It
does not check site discovery, counts of repeated markers, severity or
test execution. Verification here means that a binding exists. The scan
report omits typed implementations, so the projection refuses a scope
with a typed implementation file. Use a stable checkout for both reads.

## Run a quantity checker

Edit [models/Settlement.domain](models/Settlement.domain) and run `make`
again. The build checks the proofs before it replaces the previous output.

```lean
import Settlement

#eval Settlement.check
  { amount := 4 }
  { senderBalance := 7, recipientBalance := 3 }
  { senderBalance := 3, recipientBalance := 7 }
```

Save this example as `Example.lean` and run
`LEAN_PATH=build:generated lean Example.lean`. The result is `true`.
The checker uses the supplied facts and states. It does not parse the
model when it runs.

## Write a quantity declaration

Use one declaration per line. Separate tokens with spaces. Start domain
names and units with an upper-case letter. Start other names with a
lower-case letter. Declare each field before you use it.

- A `fact` has one value for the transition. A `state` has a value
  `.before` and a value `.after`. Both values are natural numbers.
- Use `.increase` for the final value minus the initial value.
  Use `.decrease` for the reverse. Both differences are signed.
- A named `law` compares quantities with `=` or `>`. Units must match.
  The literal `0` can have any unit. `conserve` compares the totals
  before and after the transition. It takes a sum of state names.

The settlement example covers two distinct account balances. The
projection must select the intended accounts. This experiment has no
entity maps, lists or model search. The JavaScript experiment has
different syntax and a wider set of operations.

## What Lean checks

Run `make verify` to check the language and compiler proofs. This step
needs no user declarations or generated checkers. The default build
requires these proofs before it runs the generator.

[Safety.lean](Safety.lean) proves two properties of the system:

- `parse_safe`: For every input text that the parser accepts, field
  names are unique across facts and states. Law names are unique. Each
  reference in the resulting model has a declaration of the correct
  kind. The quantities in each law have a common unit.
- `declared_inputs_only`: If two assignments agree on the declared facts
  and the initial and final states, the compiled checks give the same
  result. An undeclared quantity cannot change that result.

These proofs cover successful parses. They do not establish that the
parser accepts every valid declaration or preserves every source token.

[Verified.lean](Verified.lean) defines the meaning of the laws separately
from the code that checks them. `compile_correct` proves both directions
for every model and every assignment of natural numbers. The compiled
check accepts exactly when all of the model's laws hold. For example,
`net_correct` proves that the sum of signed changes equals the difference
between the two totals for a list of any length.

[Intent.lean](Intent.lean) gives an independent mathematical account of
the laws. For example, a decrease of `x` means that the final value plus
`x` equals the initial value. `model_exact` proves that the compiled
check accepts exactly the assignments that meet these relationships.
The test reverses the subtraction for a decrease in both the compiler
and the definition of meaning. They still agree, but `make verify`
rejects the change.

## What each generated Lean file checks

[Language.lean](Language.lean) defines the interpretation of source text.
[LeanTarget.lean](LeanTarget.lean) emits a specialized function and a
theorem for each file. Lean reads the original text with `include_str`.
It checks that the emitted function agrees with the compiler on that
text for all assignments. A new target can consume the same intermediate
terms and tests. Each target needs its own evidence of agreement.

The parser defines the grammar here. No independent proof relates it
to an external grammar or to a person's intent. The proof also does not
establish that observations are accurate, that a model has a solution,
or that native machine code preserves Lean semantics.

Run `make test` to check the examples and inspect the proof axioms.
[Test.lean](Test.lean) proves that the recipient gets the specified
amount for every accepted settlement. The test also changes the emitted
comparison and the original declaration separately. Both changes must
invalidate the proof.
