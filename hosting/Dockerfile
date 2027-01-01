# The documentation with a small web server. The built book is in `site` here:
# .github/workflows/docs.yml makes this image for every change on main.
#
#     cp -r docs/book hosting/site && docker build -t uxide-docs hosting
FROM caddy:2.11.9-alpine
# A copy without the right to open port 80, which a container without rights could not start.
RUN cp /usr/bin/caddy /usr/local/bin/serve
COPY Caddyfile /etc/caddy/Caddyfile
COPY site /srv
USER nobody
EXPOSE 8080 8081
CMD ["serve", "run", "--config", "/etc/caddy/Caddyfile"]
