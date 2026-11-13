# --- Build ---
FROM node:24-slim AS builder
WORKDIR /app
COPY package.json package-lock.json* ./
RUN npm ci --no-audit --no-fund
COPY . .
# Base URL vide : l'API est servie par le même Nginx sous /api/*
ENV VITE_API_BASE_URL=""
RUN npm run build

# --- Runtime : fichiers statiques servis par Nginx ---
FROM nginx:alpine
COPY --from=builder /app/build /usr/share/nginx/html
COPY nginx-spa.conf /etc/nginx/conf.d/default.conf
EXPOSE 80
