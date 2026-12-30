export LEAN_PATH := build
export PATH := $(CURDIR)/build/lean/bin:$(PATH)
LEAN := lean -DwarningAsError=true

.PHONY: generate verify test
generate: verify build/generate
	@rm -rf staging
	@mkdir staging
	@build/generate
	@set -e; for file in staging/*.lean; do \
	  name=$$(basename "$$file" .lean); \
	  $(LEAN) -Dlinter.unusedVariables=false --root=staging -o "staging/$$name.olean" "$$file"; \
	done
	@rm -rf generated
	@mv -f staging generated

verify: build/Language.olean
	@$(LEAN) -o build/Intent.olean Intent.lean
	@$(LEAN) -o build/Safety.olean Safety.lean

build/Language.olean: Verified.lean Language.lean lean-toolchain Makefile
	@mkdir -p build
	@$(LEAN) -o build/Verified.olean -c build/Verified.c Verified.lean
	@$(LEAN) -o $@ -c build/Language.c Language.lean

build/generate: build/Language.olean LeanTarget.lean Generate.lean
	@set -e; for name in LeanTarget Generate; do \
	  $(LEAN) -o "build/$$name.olean" -c "build/$$name.c" "$$name.lean"; \
	done
	@leanc -O2 -o $@ build/Verified.c build/Language.c build/LeanTarget.c build/Generate.c

test:
	@sh test.sh
