# Simulator image: one static-ish Rust binary on distroless. CPU only, no CUDA:
# the GPU belongs to Ollama, never to this container.

FROM rust:1-slim-bookworm AS build
WORKDIR /src
# Build dependencies first so they cache across source changes.
COPY Cargo.toml Cargo.lock ./
RUN mkdir src && echo "fn main() {}" > src/main.rs && touch src/lib.rs \
    && cargo build --release --locked && rm -rf src
COPY src ./src
COPY static ./static
RUN touch src/main.rs src/lib.rs && cargo build --release --locked

# distroless/cc: glibc + libgcc only, no shell, runs as UID 65532.
FROM gcr.io/distroless/cc-debian12:nonroot
COPY --from=build /src/target/release/ub-transit-sim /usr/local/bin/ub-transit-sim
USER 65532:65532
EXPOSE 8080
ENTRYPOINT ["/usr/local/bin/ub-transit-sim"]
