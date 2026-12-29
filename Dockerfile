FROM rust:1-slim-trixie AS build
WORKDIR /src
COPY . .
RUN cargo build --release --locked

FROM gcr.io/distroless/cc-debian13:nonroot
COPY --from=build /src/target/release/server /server
ENV HOST=0.0.0.0 LOG_FORMAT=json
EXPOSE 3000
ENTRYPOINT ["/server"]
