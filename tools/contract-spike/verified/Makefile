export LEAN_PATH := build
export PATH := $(CURDIR)/build/lean/bin:$(PATH)
LEAN := lean -DwarningAsError=true

.PHONY: generate test
generate: build/generate
	@rm -rf staging
	@mkdir staging
	@build/generate
	@set -e; for file in staging/*.lean; do \
	  name=$$(basename "$$file" .lean); \
	  $(LEAN) -Dlinter.unusedVariables=false --root=staging -o "staging/$$name.olean" "$$file"; \
	done
	@rm -rf generated
	@mv -f staging generated

build/generate: Verified.lean Language.lean LeanTarget.lean Generate.lean lean-toolchain Makefile
	@mkdir -p build
	@set -e; for name in Verified Language LeanTarget Generate; do \
	  $(LEAN) -o "build/$$name.olean" -c "build/$$name.c" "$$name.lean"; \
	done
	@leanc -O2 -o $@ build/Verified.c build/Language.c build/LeanTarget.c build/Generate.c

test:
	@sh test.sh
