import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

// strictPort: the Rust server only allows the UI origin on port 5173
export default defineConfig({
  plugins: [react()],
  server: { port: 5173, strictPort: true },
});
