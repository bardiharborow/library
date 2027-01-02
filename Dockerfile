# Two images from one build: `server`, which is the default, and `processor`, which checks untrusted
# files and so also has Java and EPUBCheck. Base images are pinned. Update the digests regularly, such
# as with `docker buildx imagetools inspect rust:1-slim-trixie`.
FROM rust:1-slim-trixie@sha256:80ef3a39857119e38e07dec5b547e64e0834a0454a94786fd3b4addf82d18f97 AS build
WORKDIR /src
COPY . .
RUN cargo build --release --locked

FROM rust:1-slim-trixie@sha256:80ef3a39857119e38e07dec5b547e64e0834a0454a94786fd3b4addf82d18f97 AS epubcheck
ADD --checksum=sha256:33350c61038e71dfb3d45a76aed04bf5481e6d5500cb780f6e98db8bbd15a28c \
    https://github.com/w3c/epubcheck/releases/download/v5.4.0/epubcheck-5.4.0.zip /epubcheck.zip
RUN apt-get update && apt-get install -y --no-install-recommends unzip \
    && unzip -q /epubcheck.zip -d / && mv /epubcheck-5.4.0 /epubcheck

FROM gcr.io/distroless/java21-debian13:nonroot@sha256:249e69f52732caa6fe4d316fbad209a624ca9652f9c3f61a0dfc91105bdee0e3 AS processor
COPY --from=epubcheck /epubcheck /epubcheck
COPY --from=build /src/target/release/server /server
ENV PROCESSOR_ADDR=0.0.0.0:3001 EPUBCHECK="/usr/bin/java -Xmx768m -jar /epubcheck/epubcheck.jar"
EXPOSE 3001
ENTRYPOINT ["/server"]
CMD ["processor"]

FROM gcr.io/distroless/cc-debian13:nonroot@sha256:147226966a55b5d45e282d5c504872f2b0abcc2ef2a3a7eba44f8e175f872bdd AS server
COPY --from=build /src/target/release/server /server
ENV HOST=0.0.0.0 LOG_FORMAT=json
EXPOSE 3000
ENTRYPOINT ["/server"]
