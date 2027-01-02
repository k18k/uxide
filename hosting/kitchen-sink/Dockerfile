# The app of examples/kitchen-sink for browsers, and its server. compose.yaml starts both of this one image.
# .github/workflows/kitchen-sink.yml makes it, with the built app in `site` and the server beside it.
FROM caddy:2.11.9-alpine
# A copy without the right to open port 80, which a container without rights could not start.
RUN cp /usr/bin/caddy /usr/local/bin/serve
COPY Caddyfile /etc/caddy/Caddyfile
COPY site /srv
COPY kitchen-sink /usr/local/bin/kitchen-sink
USER nobody
EXPOSE 8080 8793 8794
CMD ["serve", "run", "--config", "/etc/caddy/Caddyfile"]
