import { defineConfig } from "vitest/config";
import react from "@vitejs/plugin-react";

export default defineConfig({
  plugins: [react()],
  test: {
    environment: "jsdom",
    // Um jsdom por worker em vez de um por arquivo; o isolamento entre arquivos continua.
    pool: "vmThreads",
    globals: true,
    include: ["src/__tests__/**/*.test.{ts,tsx}"],
  },
});
