FROM alpine:3
RUN apk add --no-cache git && adduser -D -u 10001 -h /home/agent agent
COPY claude /usr/local/bin/claude
RUN chmod 755 /usr/local/bin/claude
USER 10001:10001
WORKDIR /workspace
ENTRYPOINT ["claude"]
