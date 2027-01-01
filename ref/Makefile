# Reference harness makefile (SUPERVISION.md 5.3).
#   make -C ref            build the harness (-O2 release build)
#   make -C ref golden     (re)generate verify/golden/cases from the legacy kernel
#   make -C ref extract-check  verify the kernel extract is byte-for-byte from RGBDelay.cpp
#   make -C ref check       golden regeneration is byte-identical to the committed files

CXX ?= g++
# -ffp-contract=off is PINNED: the reference contract is non-contracted FP
# arithmetic (GCC's default differs per platform; cross-platform bit-identity
# of float paths is NOT guaranteed as a property of the legacy implementation
# - see docs/spec/render-core-contract.md 7). RGBDelay's kernel is integer
# only (8/16bpc), so this flag does not change its golden values; it is fixed
# anyway so the harness stays comparable across products and platforms.
CXXFLAGS ?= -O2 -ffp-contract=off -std=c++17 -Wall -Wextra -Iae_stub
HARNESS := build/harness
GOLDEN_DIR := ../verify/golden/cases

.PHONY: all golden extract-check check clean

all: $(HARNESS)

$(HARNESS): harness/harness.cpp ae_stub/ae_stub.h kernel/rgbdelay_kernel.inc
	@mkdir -p build
	$(CXX) $(CXXFLAGS) -o $@ harness/harness.cpp

golden: $(HARNESS)
	$(HARNESS) --golden $(GOLDEN_DIR)

extract-check:
	./check-extract.sh

# Regenerates the golden set in place; compare with `git diff --exit-code -- verify/golden`
# afterwards (used by CI) to prove reproducibility of the committed fixtures.
check: extract-check golden
	@echo "golden regenerated; run: git diff --exit-code -- verify/golden"

clean:
	rm -rf build
