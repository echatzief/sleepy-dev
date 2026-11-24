# jobless-developer per-run egress proxy (allowlist filter is uploaded per container).
FROM alpine:3.22
RUN apk add --no-cache tinyproxy \
 && touch /etc/tinyproxy/filter
COPY tinyproxy.conf /etc/tinyproxy/tinyproxy.conf
EXPOSE 8888
CMD ["tinyproxy", "-d", "-c", "/etc/tinyproxy/tinyproxy.conf"]
