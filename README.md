# Project Analyzer

## Run it

1. Start Postgres:

   ```sh
   docker compose up -d postgres
   ```

2. Copy the env files and fill in an LLM API key:

   ```sh
   cp .env.example .env
   cp web/.env.example web/.env
   ```

3. Run migrations:

   ```sh
   DATABASE_URL=postgres://analyzer:analyzer@localhost:5432/analyzer sqlx migrate run --source server/migrations
   ```

4. Start the backend (from the repo root, so it picks up `.env`):

   ```sh
   cargo run -p server
   ```

   Serves on `http://localhost:3000`.

5. Start the frontend:

   ```sh
   cd web
   npm install
   npm run dev
   ```

   Serves on `http://localhost:3000` by default — if the backend is already
   using that port, run `npm run dev -- -p 3001` instead and set
   `NEXT_PUBLIC_API_BASE_URL` in `web/.env` accordingly.
