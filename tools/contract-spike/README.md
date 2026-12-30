# Compile a behavioural contract

To generate Rust tests from Requirement lifecycle laws and run them
against the Provenance CLI, use `make -C tools/contract-spike/verified lifecycle`.
See the [lifecycle experiment](verified/README.md#generate-requirement-lifecycle-tests).
Run `make -C tools/contract-spike/verified generate-interactions` to compare
[pairwise and three-way archive plans](verified/README.md#compare-archive-test-plans).

To explore Provenance relationships without code generation, run
`make -C tools/contract-spike/verified explore`. Run the `experiment`
target to test the conjectures against both the model and a checkout.
See the
[traceability example](verified/README.md#explore-relationships).

To compare a domain model with the actual Provenance scanner, run
`make -C tools/contract-spike/verified dogfood`. See the
[binding coverage example](verified/README.md#check-provenance-with-its-own-graph).

To generate files with a machine-checked proof, start with the
[Lean experiment](verified/README.md). It uses a small language for
quantities and changes. Run `make -C tools/contract-spike/verified`
from the repository root.

## JavaScript experiment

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

## Start with a domain law

[closed_bank.domain](closed_bank.domain) describes a closed system. Funds
can move between accounts or be in transit. No funds enter or leave.

```text
import "money.types"

domain closed_bank {
  state balances: Money[]
  state in_transit: Money[]

  conserve balances.sum + in_transit.sum
}
```

`plan` shows the comparison that follows from the law. `compile` binds
it to a function that supplies a history of observed states.

```sh
node contract.mjs plan closed_bank.domain
node contract.mjs compile closed_bank.domain --target node-test \
  --bind transfers:journal > closed_bank.test.mjs
node --test closed_bank.test.mjs
```

Try all three bindings in [transfers.mjs](transfers.mjs):

| Binding | Observed changes | Result |
| --- | --- | --- |
| `transfers:direct` | Both balances change in one commit. | 10 cents before and after. |
| `transfers:journal` | Dispatch moves 4 cents into transit. Settlement credits the recipient. | 10 cents in all three states. |
| `transfers:lost` | The journal omits the funds in transit. The recipient still gets 4 cents later. | The first change fails: 10 to 6 cents. |

The projection determines which implementation facts represent balances
and funds in transit. It must supply a complete state at each relevant
commit. The checker cannot detect a change between omitted observations.
An absent field or fewer than two states gives an inconclusive result.

Any language can supply the same observations. Save this array as
`history.json` and run `node contract.mjs check closed_bank.domain history.json`:

```json
[
  {"balances": [7, 3], "in_transit": []},
  {"balances": [3, 3], "in_transit": [4]},
  {"balances": [3, 7], "in_transit": []}
]
```

Use `conserve` with a scalar, a list's `sum` or `count`, or a sum of
terms with matching units. Each clause applies to each consecutive pair
of states. Conservation alone permits no change and a payment to the
wrong recipient. Completion and destination need separate obligations.

## Find choices that the laws leave open

Can a bank debit the sender and conserve every cent but pay the wrong
account? [settlement.domain](settlement.domain) describes one completed
payment. The intended recipient is a fixed fact. The actual credit is a
change in a balance.

```text
entity Account { ada bea cy }
fact sender: Account
fact recipient: Account
fact amount: PositiveMoney
state balance: Money[Account]

conserve balance.sum
law distinct: sender != recipient
law debit: before.balance[sender] - after.balance[sender] == amount
law destination: after.balance[recipient] - before.balance[recipient] == amount
```

Put `z3` on `PATH`. First omit the destination law for one search. Then
use all the laws. Neither search needs a bank implementation.

```sh
node contract.mjs explore settlement.domain --without destination
node contract.mjs explore settlement.domain
```

`explore` searches for two different next states with the same facts
and the same starting state. It can find a choice even if the model
has no law about that choice. For example, Ada pays Bea one cent:

| State | Ada | Bea | Cy |
| --- | ---: | ---: | ---: |
| Start | 1 | 0 | 0 |
| First possible outcome | 0 | 1 | 0 |
| Second possible outcome | 0 | 0 | 1 |

Both outcomes satisfy the debit and conservation laws. Only the first
satisfies the destination law. With all three accounts and all laws,
the report says `at most one`. It includes a permitted history to show
that settlement is possible. If no transition is possible, the command
fails. It does not check that every starting state permits a payment.

`--without NAME` also searches for a transition that violates only the
named law. The `counterexample` can differ from the examples in
`histories`. A `null` counterexample means that the other laws and type
constraints imply the omitted law. To replay a violation, use `jq`:

```sh
node contract.mjs explore settlement.domain --without destination \
  | jq .counterexample > history.json
node contract.mjs check settlement.domain history.json
```

The check fails with `transition 1: destination failed`. To check an
implementation, supply the same `{ "facts": ..., "states": [...] }`
shape from a projection. Get the intended recipient from the payment
instruction, independently of the credit. Supply a balance for each
declared account. Each pair of states represents one settlement with
the given facts. Use `closed_bank.domain` to check intermediate steps.

### Add a fourth account

Add `dee` to the entity set and run `explore` again. Even with the
destination law, two other accounts can exchange funds during a payment.
To exclude that change, add this law inside the domain:

```text
law isolation: preserve balance except sender recipient
```

Run `explore settlement.domain --without destination` again. The
counterexample is now `null`. Only the sender and recipient can change
balances. The debit and conservation laws therefore determine the credit.

These results apply to one transition, the declared identities and the
declared numeric bounds. A choice can be intentional. The search says
nothing about which outcome an implementation produces. It supports
scalars and finite maps. Use `check` or generated Node tests for lists
of unknown length.

## Share domain types

[money.types](money.types) defines `Money` as a nonnegative integer in
cents. `PositiveMoney` inherits that unit and raises the minimum to 1.
[affordable.contract](affordable.contract) uses both types:

```text
import "money.types"

contract affordable {
  input balance: Money
  input price: PositiveMoney
  expect affordable = price <= balance
}
```

Run `node contract.mjs plan affordable.contract` to see the inherited
bounds. With Z3 on `PATH`, add `--mode scenarios`. The compiler selects
a price of 1 cent and balances of 0 and 1 cent.

[withdrawal.contract](withdrawal.contract) uses the same types. It adds
local limits for the small example:

```text
type Balance extends Money { maximum 4 }
type Request extends PositiveMoney { maximum 4 }
```

Declare types before use. Put imports first. An import names a `.types`
file in the contract directory. The file can contain only type declarations.
Each base type needs `representation integer`. The optional `minimum` and
`maximum` default to the signed 32-bit limits. A refinement can only narrow
the bounds. It keeps its parent's unit.

Addition, subtraction and comparisons require matching units. A literal
takes its unit from the other operand. An input with a plain range has no
unit. The compiler rejects a sum of cents and seconds, and a `diff` between
prices in cents and dollars. It does not convert units.

The bounds apply to inputs and results. For example, `balance - request`
can be negative even though a returned `Balance` cannot. The native tests
use ordinary integers and check the returned value. They cannot detect a
subject that interprets an integer in another unit.

## Check what a call does to a ledger

[payout.contract](payout.contract) specifies a payment in full if the
balance is sufficient. Otherwise the balance stays the same. The contract
also specifies the ledger entries for each call:

```text
observe ledger: PositiveMoney[] {
  ensure ledger.count <= 1
  ensure ledger.sum == balance - remaining
}
```

The sum of an empty list is zero. Each entry must be positive. Thus a
payment requires one entry, and a refused payment requires none.

```sh
node contract.mjs compile payout.contract --target node-test \
  --bind payout:pay --observer ledger:watch > payout.test.mjs
CONTRACT_EVIDENCE=calls.jsonl node --test payout.test.mjs
```

Repeat with `payout:duplicate`. Both functions return 0 when the balance
and request are 1. The second function writes two entries. Its call record
includes these fields:

```json
{
  "inputs": { "balance": 1, "request": 1 },
  "result": 0,
  "observations": { "ledger": [1, 1] },
  "checks": { "remaining": "pass", "ledger": "fail" },
  "verdict": "fail"
}
```

The generated test calls [watch](ledger.mjs) before each synchronous
call. It calls the returned reader immediately afterwards. The reader
returns an object with one field per observation. In this example it
reads only the entries added since `watch` ran. The example assumes
that no other writer uses the ledger during the call.

An `observe` block can check an integer or a list of integers. A list has
a unitless `count` and a `sum` in the unit of its entries. Each block can
refer to its own observation, the inputs and the actual result.

A missing field, a null value or an unavailable reader makes that check
`inconclusive`. A known failure takes precedence. Both `fail` and
`inconclusive` stop the test with an error. Set `CONTRACT_EVIDENCE` to
append a JSON record per call, including the run identifier, call number,
and sequence step where applicable.

This experiment supports observations with integer results on `node-test`.
The planner selects inputs from the return conditions. Its analysis does
not establish that the observation clauses can be satisfied. `diff` and
the other targets refuse contracts with runtime observations.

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

## Generate a sequence of withdrawals

Use `--start` to select the input that receives the previous result.
Give its initial value and the number of steps. Use an integer contract
and put `z3` on `PATH`.

```sh
node contract.mjs plan withdrawal.contract --start balance=2 --steps 3 --mode scenarios
```

```text
balance: Balance (0..=4 cents)
request: Request (1..=4 cents)
remaining: Balance (0..=4 cents)

withdrawal: start balance=2, 3 steps, remaining becomes balance
Native checks: scenarios, 2 of 64 command sequences, 6 calls
Selection: explicit mode; case limit 256
Z3: reachable state bounds under the contract:
  step 1: balance min=0, max=1
  step 2: balance=0 for every permitted trace
  step 3: balance=0 for every permitted trace
Commands for the native tests (each step uses the actual result):
  withdrawal_sequence_1: request=2 -> request=1 -> request=1
  withdrawal_sequence_2: request=1 -> request=1 -> request=1
```

For the first sequence, `withdraw` gives balances `0, 0, 0`. The function
`partial` gives `1, 0, 0`. Each test checks the actual result against
the contract before it uses that result as the next balance.

```sh
node contract.mjs compile withdrawal.contract --start balance=2 --steps 3 \
  --mode scenarios --target node-test --bind bank:partial > withdrawal.test.mjs
node --test withdrawal.test.mjs
```

For a subject that keeps its own state, use `--factory` in Node or Rust.
The test calls the factory once per sequence with the initial state.
The returned function takes the other inputs in declaration order and
returns the new state. In Rust it can be an `FnMut`.

```sh
node contract.mjs compile withdrawal.contract --start balance=2 --steps 3 \
  --mode scenarios --target node-test --bind bank:open --factory > withdrawal.test.mjs
node --test withdrawal.test.mjs
```

Repeat with `bank:stale`. The first withdrawal is correct. The second
uses the opening balance again. The test reports the step, the inputs,
the result and the condition that failed.

### What the plan covers

The compiler checks that each permitted result can be the next state.
It uses Z3 to find the lowest and highest reachable states after each
step. Some values between those bounds can be unreachable.

* `scenarios` takes a command sequence to each bound. It completes shorter
  sequences with the lowest input values and removes duplicates. A subject
  can choose another permitted path for those same commands.
* `exhaustion` runs every command sequence from the specified start.
  Four requests at each of three steps give 64 sequences and 192 calls.
  This covers the command sequences, not every possible choice of results.
* `auto` selects exhaustion if the calls fit the budget and the generation
  limit of 10,000 calls. Otherwise it selects scenarios. If the selected
  sequences exceed the budget, generation fails.

Use 1 to 16 steps. A sequence repeats one operation with one integer state.
`diff` compares individual calls.

### Check a model over the same number of steps

For a model in `bank.smt2`, use `--target z3` with the same start and
step count. For example, this model pays one unit when funds are available
but adds a unit to an empty account:

```smt2
(define-fun pay ((balance Int) (request Int)) Int
  (ite (> balance 0) (- balance 1) 1))
```

```sh
node contract.mjs compile withdrawal.contract --start balance=2 --steps 3 \
  --target z3 --bind bank:pay | z3 -in -model
```

For two steps, Z3 returns `unsat`: no command sequence violates the
contract. For three steps it returns `sat`: the third call starts at 0
and returns 1. This check covers the supplied model from the specified
start through the specified step. It does not run the native code.

## Try a trillion input pairs

Put `z3` on `PATH` for this example. The compiler uses Z3 to check the
contract before it generates a native test. This does not require a model
of the function.

```sh
sed 's/maximum 4/maximum 1000000/g' withdrawal.contract > next.contract
node contract.mjs plan next.contract
node contract.mjs diff withdrawal.contract next.contract
node contract.mjs compile next.contract --target node-test --bind bank:withdraw > withdrawal.test.mjs
node --test withdrawal.test.mjs
```

The result separates a fact about the contract from a plan for the code:

```text
withdrawal: 1000001000000 input combinations
Z3: at least one permitted remaining for every input combination

balance: Balance (0..=1000000 cents)
request: Request (1..=1000000 cents)
remaining: Balance (0..=1000000 cents)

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
Use `result` with a range or type and one or more `ensure` clauses for an integer.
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

Run `node --test contract.test.mjs observations.test.mjs laws.test.mjs explore.test.mjs` with `rustc`, `blood` and `z3` on
`PATH` to exercise all four targets against correct and incorrect subjects.
