# Build context: repository root (docker build -f deploy/web/Dockerfile .)
FROM node:24-slim AS build
WORKDIR /app
RUN npm install -g corepack@latest && corepack enable
COPY app/package.json app/pnpm-lock.yaml app/pnpm-workspace.yaml ./
RUN pnpm install --frozen-lockfile
COPY app/ .
ARG EXPO_PUBLIC_API_URL
RUN test -n "$EXPO_PUBLIC_API_URL" && pnpm exec expo export --platform web --output-dir dist

FROM caddy:2
COPY deploy/Caddyfile /etc/caddy/Caddyfile
COPY --from=build /app/dist /srv
