FROM postgres:17.12-alpine@sha256:69bacad2d537e24ac7f3e54cf875c3f0c2e8a985a40db3f63d27ab777748cd67
RUN apk add --no-cache rclone
COPY backup.sh restore-drill.sh /usr/local/bin/
USER postgres
ENTRYPOINT ["backup.sh"]
