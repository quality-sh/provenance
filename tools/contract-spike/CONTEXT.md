# Contract spike

## Behavioural contract

A named description of the permitted inputs and the expected result for each
input. A contract can exist before a link to a Rule or an implementation.

## Target

The language and verification framework that receive a check for a contract.

## Subject

The function or model that a check compares with the contract.

## Postcondition

A condition on the inputs and the returned result. A result is permitted
if it is in range and satisfies all the postconditions for those inputs.
Several results can be permitted for the same inputs.

## Verification plan

The method and the inputs selected to check a subject within a budget.
A plan describes intended coverage. A run records what happened.

## Difference witness

An input and result that one contract permits and the other excludes
on their common input domain.
