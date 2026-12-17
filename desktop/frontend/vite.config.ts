import react from "@vitejs/plugin-react"
import tailwindcss from "@tailwindcss/vite"
import { defineConfig } from "vitest/config"

export default defineConfig({
  plugins: [react(), tailwindcss()],
  build: {
    rolldownOptions: {
      output: {
        // Keep the chart library out of the main bundle: it is only needed
        // by the lazily loaded dashboard and Usage screens.
        manualChunks(id: string) {
          return id.includes("node_modules/recharts") || id.includes("node_modules\\recharts")
            ? "recharts"
            : undefined
        },
      },
    },
  },
  resolve: {
    alias: {
      "@": import.meta.dirname + "/src",
      // Single React copy for the storefront dev/preview server: without an
      // explicit alias the optimizer can split react-dom's react from the
      // app graph and every hook then fails with "Invalid hook call".
      react: import.meta.dirname + "/node_modules/react",
      "react-dom": import.meta.dirname + "/node_modules/react-dom",
    },
    dedupe: ["react", "react-dom"],
  },
  test: {
    environment: "jsdom",
    setupFiles: ["./src/test/setup.ts"],
    css: false,
    restoreMocks: true,
    testTimeout: 10_000,
  },
})
