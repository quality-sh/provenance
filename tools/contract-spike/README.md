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

## Specify more than one permitted result

[withdrawal.contract](withdrawal.contract) permits a partial payment.
The subject receives the balance and the request, in that order. It returns
the balance after payment. For a balance of 4 and a request of 3, the
permitted results are 1, 2 and 3. A balance of 0 permits only 0.

```sh
node contract.mjs plan withdrawal.contract
node contract.mjs compile withdrawal.contract --target node-test --bind bank:withdraw > withdrawal.test.mjs
node --test withdrawal.test.mjs
```

Repeat the last two commands with `bank:partial` and then `bank:empty`.
The first two functions pass all 20 input combinations. One pays as much
as possible. The other pays one unit if funds are available. The third
function fails at `balance=2, request=1`. It pays more than requested.

To compare policies, prohibit a zero balance after payment when the initial
balance is 4 and the request is 4:

```sh
sed '/^}/i\  ensure remaining != 0 || balance != 4' withdrawal.contract > next.contract
node contract.mjs diff withdrawal.contract next.contract
```

```text
withdrawal: balance=4, request=4: remaining 0..=3 -> 1..=3
```

Only one input pair loses a permitted result. If a pair has no permitted
result, the compiler reports it before it writes a test or a query.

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
exit code for errors before you read the verdict. The query does not establish
that a production function implements the model.

## Contract scope

Each `input` declares an inclusive range of signed 32-bit integers.
The order of declaration is the order of the function arguments.
Use `expect` for a Boolean result, as in [overtime.contract](overtime.contract).
Use `result` with a range and one or more `ensure` clauses for an integer.
The result must be in range and satisfy every clause. Use `i32` for
integers in Rust and Blood, `number` in Node, and `Int` in Z3.

Compare terms with `<`, `<=`, `==`, `!=`, `>=` or `>`. A term is an
input or integer constant, or the sum or difference of two such values.
The check uses wider arithmetic for sums and differences. An integer
result can occur alone on the left of a comparison. Join comparisons
with `&&` or `||`. `&&` takes precedence.

The compiler checks up to 10,000 input combinations. For each combination
it divides the result range at the comparison thresholds. It can thus
find gaps without trying every possible result. A Boolean contract that
compares one input directly with constants has no input limit because
the compiler can divide the input range at those thresholds instead.
The generated tests still call the subject for each input.

The contract name identifies the behaviour. Links to Rules, Requirements
and Sources belong in the graph. The experiment does not write graph records.

Run `node --test contract.test.mjs` with `rustc`, `blood` and `z3` on
`PATH` to exercise all four targets against correct and incorrect subjects.
