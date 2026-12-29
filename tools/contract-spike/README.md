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

## Plan the verification

`plan` selects the native checks before you bind a function. `compile`
uses the same selection. Supply the same options to both commands.

```sh
node contract.mjs plan overtime.contract
node contract.mjs plan overtime.contract --time-ms 10 --case-us 100
node contract.mjs compile overtime.contract --target node-test --bind payroll:qualifies \
  --time-ms 10 --case-us 100 > overtime.test.mjs
```

The default limit is 256 calls. The first plan selects all 169 inputs.
At 100 microseconds per call, the second plan allows only 100 calls.
The time estimate limits the number of calls. It does not stop a running test.

| Option | Effect |
| --- | --- |
| `--budget N` | Limit the number of calls to the subject. If you also give a time estimate, the lower limit applies. |
| `--mode auto` | Select `exhaustion` if all inputs fit. Otherwise select `property`. |
| `--mode exhaustion` | Require all inputs. Refuse to generate a smaller test if they exceed the budget. |
| `--mode examples` | Select distinct boundary cases up to the limit. |
| `--mode scenarios` | Use Z3 to find inputs that show the effect of each condition. Generate a separate test for each distinct input. |
| `--mode property` | Start with boundary cases. Add distinct generated inputs to check the same predicate. |
| `--seed N` | Select a repeatable sample. Use a positive 32-bit integer. The default is 1. |

Boundary cases include endpoints and neighbours of comparison thresholds.
For sums and differences the planner varies one input at a time with
the others at their endpoints. It also tries equal and adjacent values
in overlapping input ranges. These examples need not cover every branch.

Node, Rust and Blood use the same inputs. The compiler
puts the sample in the generated test. Change the seed and compile again
for a different sample. There is no runtime shrinking. Sample plans have
a limit of 10,000 stored cases. The plan reports the actual number selected.
Only a test run can tell you how many calls completed.

## Generate scenarios from the contract

Put `z3` on `PATH` to plan or compile scenarios. The generated tests need
only the native test runner and the subject.

```sh
node contract.mjs plan withdrawal.contract --mode scenarios
node contract.mjs compile withdrawal.contract --mode scenarios \
  --target node-test --bind bank:empty > withdrawal.test.mjs
node --test withdrawal.test.mjs
```

For each `ensure` clause and the result range, the compiler asks:
Which input and result violate only this condition? For example:

```text
balance=2, request=1 -> remaining=1
  ensure_2: (remaining >= (balance - request)) rejects remaining=0
```

`withdrawal_ensure_2` calls `empty(2, 1)`. The function returns 0 and
the test fails. The other conditions permit 0 for this input. If no
signed 32-bit result can violate a condition alone, the plan reports
`no independent violation`. This conclusion applies to the contract.

The compiler also looks for inputs with two permitted results.
For `balance=2, request=2`, `withdraw` returns 0 and `partial` returns 1.
Both pass. Each test checks the full contract against the actual result.

For a Boolean expression, the compiler looks for a pair of inputs for
each comparison. The decision changes and all the other comparisons
keep their truth values. For overtime, 38 and 39 hours form a pair.
If no pair exists for any comparison, the compiler gives an example
of each reachable outcome.

One test can serve several purposes. The compiler combines their names
and lists the reasons above the test. It refuses a budget that cannot
fit all the distinct inputs. The scenarios exercise individual calls.
They do not establish that the subject is correct for all inputs.

## Try a trillion input pairs

Put `z3` on `PATH` for this example. The compiler uses Z3 to check the
contract before it generates a native test. This does not require a model
of the function.

```sh
sed 's/\.\.=4/..=1000000/g' withdrawal.contract > next.contract
node contract.mjs plan next.contract
node contract.mjs diff withdrawal.contract next.contract
node contract.mjs compile next.contract --target node-test --bind bank:withdraw > withdrawal.test.mjs
node --test withdrawal.test.mjs
```

The result separates a fact about the contract from a plan for the code:

```text
withdrawal: 1000001000000 input combinations
Z3: at least one permitted remaining for every input combination

Native checks: property, 256 of 1000001000000 inputs
Selection: above budget (case limit 256)
14 boundary cases, 242 generated cases (seed 1)
Partial coverage. Untested inputs remain.
```

`diff` reports the larger input ranges and the loss of full input coverage.
For a symbolic comparison, it looks for one removed outcome and one added
outcome on the common input domain. Each witness includes the inputs and
the result. A witness is an example, not a list of all changes.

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

The first three targets run the planned checks. In scenario mode the
runner reports each test separately.
The separate `z3` target takes no native test options.
The Z3 query asks for an input where the model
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

For up to 10,000 input combinations the compiler can divide the result
range at the comparison thresholds for each combination. For larger
integer relations it asks Z3 if an input exists with no permitted result.
Boolean expressions always give a result. For direct comparisons of one
input with constants, the compiler can compare ranges at any size.
Other large comparisons use Z3. If Z3 is missing, times out or returns
`unknown`, the operation that needs it fails. A native test budget does
not limit these contract checks.

The contract name identifies the behaviour. Links to Rules, Requirements
and Sources belong in the graph. The experiment does not write graph records.

Run `node --test contract.test.mjs` with `rustc`, `blood` and `z3` on
`PATH` to exercise all four targets against correct and incorrect subjects.
