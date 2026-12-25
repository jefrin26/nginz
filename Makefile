.PHONY: bindings web check test fmt images dev up down logs

# Regenerate TypeScript bindings from the Rust DTOs.
bindings:
	TS_RS_EXPORT_DIR="$(CURDIR)/web/src/bindings" cargo test -p nginz-api

# Type-check and build the admin console (depends on fresh bindings).
web: bindings
	cd web && npm install && npm run build

check:
	cargo check --workspace
	cd web && npx tsc --noEmit

test:
	cargo test --workspace

fmt:
	cargo fmt --all

# Build both container images.
images:
	podman build --build-arg NGINZ_CERTBOT_DNS_PLUGIN="$(NGINZ_CERTBOT_DNS_PLUGIN)" \
		-t localhost/nginz-nginx:latest -f nginx/Dockerfile nginx
	podman build -t localhost/nginz-control:latest -f control/Dockerfile .

# Control plane with the static fixture source (no Podman needed).
dev:
	NGINZ_SOURCE=static NGINZ_CONFIG_DIR=/tmp/nginz-config cargo run -p nginz-app

# Compose deployment. The web-build service in compose.yml is recreated on
# every up, so frontend changes need no image rebuild.
up:
	NGINZ_CERTBOT_DNS_PLUGIN="$(NGINZ_CERTBOT_DNS_PLUGIN)" podman compose up -d --build

down:
	podman compose down

logs:
	podman compose logs -f
