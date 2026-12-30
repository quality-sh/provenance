# Contract spike

## Behavioural contract

A named description of the permitted inputs and the expected result for each
input. A contract can exist before a link to a Rule or an implementation.

## Domain type

A named set of values with a representation, bounds and an optional
unit. A refinement can narrow the bounds. It keeps the representation
and the unit of its parent.

## Unit

The measure of a value, for example cents or seconds. Two values can
have the same representation and different units.

## Domain law

A constraint on the states or changes that a domain permits. A conservation
law requires a quantity to stay constant across each change.

## Conjecture

A proposition about behaviour that a person or an agent can test.
A conjecture does not restrict the states that the model permits.
A counterexample satisfies all the domain laws and contradicts the
conjecture.

## Experiment

A test of a conjecture against the domain laws or observations of a
system. Its evidence can support a decision to adopt or dismiss the
conjecture. The result does not make that decision.

## Relationship path

One or more relationships in sequence. For example, a Rule can reach a
Requirement through a Resolution. This path does not imply that the Rule
refines that Requirement directly.

## Entity identity

A name that distinguishes one entity from another of the same kind.
Two accounts with the same balance can have different identities.

## Entity key

The field that distinguishes each entity of one kind in an observation.
Two Rules in one scope cannot have the same key.

## Identity reference

An identity that a relationship names. A reference can name an entity
that is absent. For example, a binding can cite an unknown Rule.

## Fixed fact

A fact that applies to a whole history. For example, the intended
recipient of a payment stays the same while account balances change.

## Outcome ambiguity

Two different next states that the laws permit for the same fixed facts
and the same starting state. The choice can be intentional.

## Projection

The mapping from an implementation's state to the facts in a domain.
For example, an account table and a journal can both give current balances.

## Target

The language and verification framework that receive a check for a contract.

## Subject

The function or model that a check compares with the contract.

## Observation

A fact about one call, such as its result, the entries it added to a
ledger, or its duration. An empty list is an observation. If the observer
could not read the list, its contents are unknown.

## Observer

An instrument that measures a call independently of its return value.

## Call record

The inputs, result, observations and check outcomes for one invocation.
The run and call number identify it even when another call has the same
inputs and result.

## Postcondition

A condition on the inputs and the returned result. A result is permitted
if it is in range and satisfies all the postconditions for those inputs.
Several results can be permitted for the same inputs.

## Verification plan

The method and the inputs selected to check a subject within a budget.
A plan describes intended coverage. A run records what happened.

## Scenario

A named input, the results the contract permits for that input, and
the reason to check it. One input can serve several purposes.

## Command sequence

An initial state and an ordered list of calls. Each call receives the
previous result as its state. The other inputs form the command.

## Trace

A command sequence with a result for each call. The same sequence can
have several permitted traces. A possible trace describes what can occur.
An observed trace describes what the subject did.

## Independent violation

An input and result that violate one condition and satisfy all the others.
The result illustrates what that condition excludes.

## Difference witness

An input and result that one contract permits and the other excludes
on their common input domain.
