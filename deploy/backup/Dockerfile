FROM postgres:17-alpine
RUN apk add --no-cache rclone
COPY backup.sh restore-drill.sh /usr/local/bin/
USER postgres
ENTRYPOINT ["backup.sh"]
