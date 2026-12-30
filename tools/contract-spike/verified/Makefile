export LEAN_PATH := build
export PATH := $(CURDIR)/build/lean/bin:$(PATH)
LEAN := lean -DwarningAsError=true

.PHONY: generate verify test dogfood explore compare check-domain experiment lifecycle generate-lifecycle lifecycle-overlap
generate: verify build/generate
	@rm -rf staging
	@mkdir staging
	@build/generate
	@set -e; for file in staging/*.rs; do \
	  test -f "$$file" || continue; \
	  rustc --edition 2021 --crate-name checker --crate-type lib --emit metadata --out-dir build "$$file"; \
	done
	@set -e; for file in staging/*.lean; do \
	  test -f "$$file" || continue; \
	  name=$$(basename "$$file" .lean); \
	  $(LEAN) -Dlinter.unusedVariables=false --root=staging -o "staging/$$name.olean" "$$file"; \
	done
	@rm -rf generated
	@mv -f staging generated

verify: build/Intent.olean build/Safety.olean

build/Intent.olean build/Safety.olean: build/%.olean: %.lean build/Language.olean
	@$(LEAN) -o $@ $<

build/Language.olean: Verified.lean Language.lean lean-toolchain Makefile
	@mkdir -p build
	@$(LEAN) -o build/Verified.olean -c build/Verified.c Verified.lean
	@$(LEAN) -o $@ -c build/Language.c Language.lean

build/generate: build/Language.olean LeanTarget.lean SetModel.lean RustTarget.lean Generate.lean
	@set -e; for name in LeanTarget SetModel RustTarget Generate; do \
	  $(LEAN) -o "build/$$name.olean" -c "build/$$name.c" "$$name.lean"; \
	done
	@leanc -O2 -o $@ build/Verified.c build/Language.c build/LeanTarget.c \
	  build/SetModel.c build/RustTarget.c build/Generate.c

test:
	@sh test.sh

dogfood: generate
	@PROVENANCE_CI_LOCAL=1 cargo run --quiet --manifest-path coverage/Cargo.toml --target-dir build/target

explore compare check-domain experiment:
	@PROVENANCE_CI_LOCAL=1 TRACE_MODE=$@ cargo run --quiet --manifest-path coverage/Cargo.toml --target-dir build/target --bin traceability

generate-lifecycle:
	@PROVENANCE_CI_LOCAL=1 cargo run --quiet --manifest-path coverage/Cargo.toml --target-dir build/target --bin lifecycle

lifecycle: generate-lifecycle
	@PROVENANCE_CI_LOCAL=1 cargo test --manifest-path build/lifecycle/Cargo.toml --target-dir build/target --test lifecycle -- --test-threads=4

.PHONY: generate-interactions interactions pairs mixed triples
generate-interactions:
	@PROVENANCE_CI_LOCAL=1 ARCHIVE_INTERACTIONS=yes cargo run --quiet --manifest-path coverage/Cargo.toml --target-dir build/target --bin lifecycle

interactions pairs mixed triples: generate-interactions
	@PROVENANCE_CI_LOCAL=1 cargo test --manifest-path build/interactions/Cargo.toml --target-dir build/target --test interactions -- $(filter-out interactions,$@) --test-threads=4

lifecycle-overlap:
	@PROVENANCE_CI_LOCAL=1 cargo run --quiet --manifest-path coverage/Cargo.toml --target-dir build/target --bin overlap
