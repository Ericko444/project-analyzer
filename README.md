# Project Analyzer

## Run it

1. Copy the root env file and fill in an LLM API key:

   ```sh
   cp .env.example .env
   ```

2. Bring up the whole stack — Postgres, backend, frontend:

   ```sh
   docker compose up -d --build
   ```

   Frontend: `http://localhost:3000`. Backend: `http://localhost:8080`.
   Migrations run automatically on backend startup — no manual step.

## Local development without Docker

For faster iteration than a full container rebuild:

1. Start Postgres:

   ```sh
   docker compose up -d postgres
   ```

2. Copy the env files and fill in an LLM API key:

   ```sh
   cp .env.example .env
   cp web/.env.example web/.env
   ```

3. Start the backend (from the repo root, so it picks up `.env`):

   ```sh
   cargo run -p server
   ```

   Serves on `http://localhost:3000` and runs its own migrations on
   startup.

4. Start the frontend:

   ```sh
   cd web
   npm install
   npm run dev
   ```

   Serves on `http://localhost:3000` by default — if the backend is already
   using that port, run `npm run dev -- -p 3001` instead and set
   `API_BASE_URL` in `web/.env` accordingly.
