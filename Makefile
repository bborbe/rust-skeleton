include Makefile.variables
include example.env
include tools.env
include Makefile.precommit
include Makefile.docker

.DEFAULT_GOAL := all

.PHONY: all
all: precommit

.PHONY: install
# Fetch the locked dependencies and install the audit tool. `cargo install` puts
# cargo-audit into ~/.cargo/bin, which cargo searches without a PATH entry.
install:
	cargo fetch --locked
	@if [ "$$(cargo audit --version 2>/dev/null | awk '{print $$NF}')" != "$(CARGO_AUDIT_VERSION)" ]; then \
		cargo install --locked --version $(CARGO_AUDIT_VERSION) cargo-audit; \
	fi

.PHONY: run
# Run the application with the values of example.env
run:
	cargo run --locked

.PHONY: clean-local
# Clean build artifacts (local)
clean-local:
	cargo clean
