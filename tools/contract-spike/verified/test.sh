#!/bin/sh
# Exercise the complete build in a separate directory. A bad declaration
# or a change to the generated checker must fail the build or the proof.
set -eu
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cp -f *.lean Makefile lean-toolchain "$work/"
mkdir "$work/coverage"
cp -rf coverage/Cargo.toml coverage/src "$work/coverage/"
cp -rf models "$work/"
# The domain and interpreter tests need no open conjectures.
mkdir "$work/relations"
cp -f relations/*.domain relations/*.links "$work/relations/"
cd "$work"
cat > models/Inventory.domain <<'END'
domain Inventory {
  state stock : Items
  law restock : stock.increase > 0
}
END
make
PROVENANCE_CI_LOCAL=1 cargo test --manifest-path coverage/Cargo.toml --target-dir build/target
export LEAN_PATH=build:generated
lean Test.lean > axioms || { cat axioms; exit 1; }
cat axioms
if grep -E 'sorryAx|ofReduceBool' axioms; then exit 1; fi

disagree() {
  if lean generated/Settlement.lean > errors 2>&1; then
    echo 'The proof accepted a different checker.' >&2
    exit 1
  fi
  grep -q 'rfl' errors || { cat errors; exit 1; }
}
sed -i 's/ > / >= /' generated/Settlement.lean
disagree
sed -i 's/ >= / > /' generated/Settlement.lean
sed -i 's/amount > 0/amount = 0/' models/Settlement.domain
disagree
sed -i 's/amount = 0/amount > 0/' models/Settlement.domain

reject() {
  sed "$1" models/Settlement.domain > models/Broken.domain
  sed -i 's/domain Settlement/domain Broken/' models/Broken.domain
  if make > errors 2>&1; then
    echo 'The build accepted an invalid declaration.' >&2
    exit 1
  fi
  grep -Fq "$2" errors || { cat errors; exit 1; }
  test ! -f generated/Broken.lean
}
reject 's/amount : Cents/amount : Seconds/' 'incompatible units'
reject 's/senderBalance.decrease/unknown.decrease/' 'unknown state'
reject 's/recipientBalance : Cents/senderBalance : Cents/' 'duplicate field'
reject 's/law debit/law funds/' 'duplicate law'
reject 's/amount > 0/amount > 0 nonsense/' 'invalid expression'
reject 's/amount : Cents/amount : Cents\n  fact conserve : Cents/' 'reserved name'
rm -f models/Broken.domain

reject_coverage() {
  sed "$1" models/BindingCoverage.domain > models/Broken.domain
  sed -i 's/domain BindingCoverage/domain Broken/' models/Broken.domain
  if make > errors 2>&1; then
    echo "The build accepted a defective coverage model: $1" >&2
    exit 1
  fi
  grep -Fq "$2" errors || { cat errors; exit 1; }
  test ! -f generated/Broken.rs
}
reject_coverage 's/: Rule.id/: Missing.id/' 'unknown identity: Missing.id'
reject_coverage 's/where status = active/where status = actve/' 'unknown value: actve'
reject_coverage 's/where role = verification/where status = active/' 'unknown field: Binding.status'
reject_coverage 's/draft | review/draft | draft/' 'duplicate value: draft'
reject_coverage '/relation Binding/i\  entity Person {\n    key id\n    status : active | retired\n  }
s/set unverified  *: Rule.id/set unverified : Person.id/' 'incompatible sets'
rm -f models/Broken.domain

# Run the system proofs with no user declarations or generated modules.
mv -f models saved-models
mv -f generated saved-output
make verify
cp -f Language.lean original-language
reject_parser_change() {
  sed "$1" original-language > Language.lean
  if make verify > errors 2>&1; then
    echo "The proofs accepted a parser defect: $1" >&2
    exit 1
  fi
  grep -q 'Safety.lean:.*error:' errors || { cat errors; exit 1; }
}
reject_parser_change 's/fieldUnit m.facts "fact"/fieldUnit m.states "fact"/'
reject_parser_change 's/u != v then/u != v \&\& false then/'
reject_parser_change 's/some u == units.head?/some u == some u/'
cp -f original-language Language.lean
# Reverse the same operation in the meaning and in the compiler. Their
# agreement still holds. The independent law must fail.
cp -f Verified.lean original
sed -i '/^  | .decrease n =>/s/\.before n/.swap n/g
        /^  | .decrease n =>/s/\.after n/.before n/g
        /^  | .decrease n =>/s/\.swap n/.after n/g' Verified.lean
if make verify > errors 2>&1; then
  echo 'The build accepted a reversed decrease.' >&2
  exit 1
fi
grep -q 'Intent.lean:.*error:' errors || { cat errors; exit 1; }
cp -f original Verified.lean
mv -f saved-models models
mv -f saved-output generated

sed -i 's/"  rfl"/"  sorry"/' LeanTarget.lean
if make > errors 2>&1; then
  echo 'The build accepted an unfinished proof.' >&2
  exit 1
fi
grep -q 'sorry' errors || { cat errors; exit 1; }
