# Project Analyzer

The purpose of this project is to analyze open source projects, score them and get feedback if they are worth contributing to or not.

The scoring is based on how recently the repo was pushed to (40 points), whether it has a
license (15), whether issues are enabled (15), and a log-scaled popularity signal from stars,
forks, and subscribers (30), with archived repos capped at 10 regardless of the rest. On top
of that deterministic score, an LLM reads the repo's README and CONTRIBUTING guide to write a
short narrative verdict on how approachable it actually is to a new contributor.

| Analyze | Feed |
| --- | --- |
| ![Analyze a repository](screenshot.png) | ![Feed of analyzed repositories](screenshot2.png) |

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
