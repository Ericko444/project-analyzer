import type { NextConfig } from "next";

// Client-side fetches hit this Next.js server at a relative /api/* path and
// get proxied here server-side, so the browser never makes a cross-origin
// request to the backend and no CORS setup is needed on the Rust side.
const apiBaseUrl = process.env.API_BASE_URL ?? "http://localhost:3000";

const nextConfig: NextConfig = {
  output: "standalone",
  async rewrites() {
    return [
      {
        source: "/api/:path*",
        destination: `${apiBaseUrl}/api/:path*`,
      },
    ];
  },
};

export default nextConfig;
