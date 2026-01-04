# Builder stage
FROM rust:latest as builder

WORKDIR /app
COPY . .
# Build release binary
RUN cargo build --release

# Runtime stage
FROM debian:bookworm-slim

WORKDIR /app

# Install runtime dependencies (OpenSSL, SQLite, ca-certificates)
RUN apt-get update && apt-get install -y \
    openssl \
    libssl3 \
    ca-certificates \
    sqlite3 \
    && rm -rf /var/lib/apt/lists/*

# Copy binary
COPY --from=builder /app/target/release/standup2_db /app/standup2_db
# Copy public assets
COPY --from=builder /app/public /app/public
# Copy migrations (if needed at runtime, though sqlx embeds them? No, sqlx migrate! macro embeds them if configured, but here we run them in main.rs)
# Actually sqlx::migrate! embeds them if the path is compile-time correct. 
# But just in case, let's copy them if we need simple startup scripts.
COPY --from=builder /app/migrations /app/migrations

ENV PORT=8080

# Expose port (Cloud Run defaults to 8080)
EXPOSE 8080

# Run the binary
CMD ["/app/standup2_db"]
