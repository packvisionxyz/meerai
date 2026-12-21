import tailwindcss from "@tailwindcss/vite"
import react from "@vitejs/plugin-react"
import { fileURLToPath } from "node:url"
import { defineConfig, type Plugin } from "vite"

import {
  decideOrigin,
  devOrigins,
  normalizeOriginHeader,
  parseBackendUrl,
} from "./dev/origin-guard.ts"

const DEV_PORT = 5173
const backend = parseBackendUrl(
  process.env.MEERAI_WEB_URL ?? "http://127.0.0.1:28860",
)
const allowedOrigins = devOrigins(DEV_PORT)

function meeraiOriginGuard(): Plugin {
  return {
    name: "meerai-origin-guard",
    configureServer(server) {
      server.middlewares.use("/api", (req, res, next) => {
        const decision = decideOrigin(
          normalizeOriginHeader(req.headers.origin),
          allowedOrigins,
          backend.origin,
        )
        if (decision.kind === "reject") {
          res.statusCode = 403
          res.setHeader("content-type", "application/json")
          res.end('{"error":"disallowed Origin"}')
          return
        }
        next()
      })
    },
  }
}

export default defineConfig({
  plugins: [meeraiOriginGuard(), react(), tailwindcss()],
  publicDir: fileURLToPath(new URL("../assets", import.meta.url)),
  resolve: {
    alias: { "@": fileURLToPath(new URL("./src", import.meta.url)) },
  },
  server: {
    host: "127.0.0.1",
    port: DEV_PORT,
    strictPort: true,
    proxy: {
      "/api": {
        target: backend.origin,
        changeOrigin: true,
        ws: false,
        configure(proxy) {
          proxy.on("proxyReq", (proxyReq, req) => {
            const decision = decideOrigin(
              normalizeOriginHeader(req.headers.origin),
              allowedOrigins,
              backend.origin,
            )
            if (decision.kind === "rewrite") {
              proxyReq.setHeader("origin", decision.origin)
            }
          })
        },
      },
    },
  },
  preview: { host: "127.0.0.1" },
})
