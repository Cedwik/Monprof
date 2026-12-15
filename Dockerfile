# MonProf : serveur du site. Construit par GitHub Actions, publié sur ghcr.io/cedwik/monprof.
FROM rust:1.88-slim-bookworm AS build
WORKDIR /src
COPY coeur ./coeur
COPY serveur/Cargo.toml serveur/Cargo.lock ./serveur/
COPY serveur/src ./serveur/src
COPY serveur/vendor ./serveur/vendor
RUN cd serveur && cargo build --release --locked

# Image finale minimale : pas de shell, pas de gestionnaire de paquets.
FROM gcr.io/distroless/cc-debian12
ARG MP_BUILD=0
ARG MP_DATE=""
ENV MP_BUILD=$MP_BUILD MP_DATE=$MP_DATE MONPROF_DATA=/data MONPROF_WEB=/app/web MONPROF_PORT=8490
COPY --from=build /src/serveur/target/release/monprof-serveur /app/monprof-serveur
COPY web /app/web
VOLUME /data
EXPOSE 8490
ENTRYPOINT ["/app/monprof-serveur"]
