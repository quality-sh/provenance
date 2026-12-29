# Compile a behavioural contract

Use Node 22 or later. Run these commands in `tools/contract-spike`.
The compiler needs no packages and no Provenance database.

```sh
node contract.mjs plan overtime.contract
node contract.mjs compile overtime.contract --target node-test --bind payroll:qualifies > overtime.test.mjs
node --test overtime.test.mjs
```

The test calls `qualifies` for all 169 whole hours from 0 through 168.
Select the second function in the same module to see a failure:

```sh
node contract.mjs compile overtime.contract --target node-test --bind payroll:inclusive > overtime.test.mjs
node --test overtime.test.mjs
```

The first difference is `hours=38: expected eligible=false, got true`.
The compiler reads only the contract. The test runner loads the subject.

## Compare two contracts

```sh
sed 's/> 38/> 40/' overtime.contract > next.contract
node contract.mjs diff overtime.contract next.contract
```

```text
overtime: hours 39..=40: eligible true -> false
```

Try `>= 39` instead of `> 40`. The result is `no change`. A change to
the input range gives `outside` for values that one contract does not cover.

## Select a target

`compile` writes source text to standard output. Put the generated check
beside the subject. Use `--bind module:function` with simple lower-case
names that are valid in the target language.

| `--target` | Subject for `--bind payroll:qualifies` | Run the check |
| --- | --- | --- |
| `node-test` | `payroll.mjs` exports a synchronous function from number to boolean | `node --test overtime.test.mjs` |
| `rust-test` | `payroll.rs` exports `pub fn qualifies(h: i32) -> bool` | `rustc --test check.rs -o check`, then `./check` |
| `blood-test` | A Blood package has `fn qualifies(h: i32) -> bool` in `namespace payroll` | Save as `contract_tests.blood`. Run `blood test --engine vm`. |
| `z3` | `payroll.smt2` defines `qualifies` from `Int` to `Bool` | `z3 -model check.smt2` |

The first three targets try every input until a check fails. Use a small
range for these tests. The Z3 query asks for an input where the model
and the contract disagree. Supply a function definition without other
assertions, for example `(define-fun qualifies ((h Int)) Bool (>= h 39))`.
`sat` gives a counterexample. `unsat` excludes a counterexample for that
model in the specified range. `unknown` gives no conclusion. Check the
verdict, not only the process exit code. The query does not establish
that a production function implements the model.

## Contract scope

See [overtime.contract](overtime.contract). A contract has one signed
32-bit integer input, an inclusive range, and one Boolean result.
Compare the input with integer constants using `<`, `<=`, `==`, `!=`,
`>=` or `>`. Join comparisons with `&&` or `||`. `&&` takes precedence.
The compiler divides the range into intervals with a constant result.
All targets and the comparison use the same intervals.

The contract name identifies the behaviour. Links to Rules, Requirements
and Sources belong in the graph. The experiment does not write graph records.

Run `node --test contract.test.mjs` with `rustc`, `blood` and `z3` on
`PATH` to exercise all four targets against correct and incorrect subjects.
